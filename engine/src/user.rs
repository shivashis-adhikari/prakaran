//! What the person using the app has made: research threads, matters, notes, checked drafts. One SQLite file of its own,
//! so replacing the library never touches it.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Params, Result, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::draft::{Counts, Report};
use crate::research::Answer;

const STEPS: [&str; 1] = ["
  CREATE TABLE matter (id INTEGER PRIMARY KEY, name TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created TEXT NOT NULL, closed TEXT);
  CREATE TABLE thread (id INTEGER PRIMARY KEY, title TEXT NOT NULL, matter INTEGER REFERENCES matter(id) ON DELETE SET NULL, created TEXT NOT NULL, updated TEXT NOT NULL);
  CREATE TABLE message (id INTEGER PRIMARY KEY, thread INTEGER NOT NULL REFERENCES thread(id) ON DELETE CASCADE, answer TEXT NOT NULL, created TEXT NOT NULL);
  CREATE TABLE draft (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT, matter INTEGER REFERENCES matter(id) ON DELETE SET NULL, report TEXT NOT NULL, created TEXT NOT NULL);
  CREATE TABLE saved (id INTEGER PRIMARY KEY, matter INTEGER REFERENCES matter(id) ON DELETE CASCADE, kind TEXT NOT NULL, ref INTEGER NOT NULL, place TEXT NOT NULL DEFAULT '',
    text TEXT NOT NULL DEFAULT '', note TEXT NOT NULL DEFAULT '', created TEXT NOT NULL);
  CREATE INDEX saved_ref ON saved(kind, ref);
  CREATE TABLE seen (kind TEXT NOT NULL, ref INTEGER NOT NULL, at TEXT NOT NULL, PRIMARY KEY (kind, ref));
  CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"];

#[derive(Debug, Serialize)]
pub struct Matter {
    pub id: i64,
    pub name: String,
    pub note: String,
    pub created: String,
    pub closed: Option<String>,
    pub items: i64,
}
#[derive(Debug, Serialize)]
pub struct Thread {
    pub id: i64,
    pub title: String,
    pub matter: Option<i64>,
    pub updated: String,
}
#[derive(Debug, Serialize)]
pub struct Message {
    pub id: i64,
    pub answer: Value,
}
#[derive(Clone, Debug, Serialize)]
pub struct Saved {
    pub id: i64,
    #[serde(flatten)]
    pub item: Keep,
    pub created: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keep {
    pub matter: Option<i64>,
    /// decision or section
    pub kind: String,
    #[serde(rename = "ref")]
    pub id: i64,
    /// प्रकरण or दफा
    pub place: String,
    pub text: String,
    pub note: String,
}
#[derive(Debug, Serialize)]
pub struct DraftInfo {
    pub id: i64,
    pub title: String,
    pub matter: Option<i64>,
    pub created: String,
    pub counts: Counts,
}
#[derive(Debug, Serialize)]
pub struct Draft {
    pub id: i64,
    pub title: String,
    pub path: Option<String>,
    pub matter: Option<i64>,
    pub created: String,
    pub report: Report,
}

fn now() -> String {
    time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc3339).unwrap_or_default()
}
fn read_json<T: serde::de::DeserializeOwned>(r: &Row, i: usize) -> Result<T> {
    serde_json::from_str(r.get_ref(i)?.as_str()?)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, e.into()))
}
fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("plain data")
}

pub struct UserData {
    db: Connection,
}

impl UserData {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let at: usize = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        for (i, step) in STEPS.iter().enumerate().skip(at) {
            db.execute_batch(&format!("BEGIN; {step} PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        Ok(Self { db })
    }
    fn all<T>(&self, sql: &str, args: impl Params, read: impl FnMut(&Row) -> Result<T>) -> Result<Vec<T>> {
        self.db.prepare_cached(sql)?.query_map(args, read)?.collect()
    }
    fn one<T>(&self, sql: &str, args: impl Params, read: impl FnOnce(&Row) -> Result<T>) -> Result<Option<T>> {
        self.db.prepare_cached(sql)?.query_row(args, read).optional()
    }
    fn run(&self, sql: &str, args: impl Params) -> Result<()> {
        self.db.prepare_cached(sql)?.execute(args).map(|_| ())
    }
    fn add(&self, sql: &str, args: impl Params) -> Result<i64> {
        self.run(sql, args)?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn threads(&self) -> Result<Vec<Thread>> {
        self.all("SELECT id, title, matter, updated FROM thread ORDER BY updated DESC", [], |r| {
            Ok(Thread { id: r.get(0)?, title: r.get(1)?, matter: r.get(2)?, updated: r.get(3)? })
        })
    }
    pub fn messages(&self, thread: i64) -> Result<Vec<Message>> {
        self.all("SELECT id, answer FROM message WHERE thread = ? ORDER BY id", [thread], |r| {
            Ok(Message { id: r.get(0)?, answer: read_json(r, 1)? })
        })
    }
    pub fn answer(&self, message: i64) -> Result<Option<Answer>> {
        self.one("SELECT answer FROM message WHERE id = ?", [message], |r| read_json(r, 0))
    }
    /// The questions asked in a thread, as they were searched.
    pub fn asked(&self, thread: i64) -> Result<Vec<String>> {
        self.all("SELECT json_extract(answer, '$.asked') FROM message WHERE thread = ? ORDER BY id", [thread], |r| {
            r.get(0)
        })
    }
    /// Starts a thread if there isn't one. Returns its id and the message's.
    pub fn add_answer(&self, thread: Option<i64>, matter: Option<i64>, answer: &Answer) -> Result<(i64, i64)> {
        let now = now();
        let existing = thread
            .filter(|&id| self.one("SELECT 1 FROM thread WHERE id = ?", [id], |_| Ok(())).ok().flatten().is_some());
        let id = match existing {
            Some(id) => id,
            None => self.add(
                "INSERT INTO thread (title, matter, created, updated) VALUES (?1, ?2, ?3, ?3)",
                params![crate::text::head(&answer.question, 90), matter, now],
            )?,
        };
        self.run("UPDATE thread SET updated = ? WHERE id = ?", params![now, id])?;
        Ok((
            id,
            self.add("INSERT INTO message (thread, answer, created) VALUES (?,?,?)", params![id, json(answer), now])?,
        ))
    }
    pub fn rename_thread(&self, id: i64, title: &str) -> Result<()> {
        self.run("UPDATE thread SET title = ? WHERE id = ?", params![title, id])
    }
    pub fn move_thread(&self, id: i64, matter: Option<i64>) -> Result<()> {
        self.run("UPDATE thread SET matter = ? WHERE id = ?", params![matter, id])
    }
    pub fn delete_thread(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM thread WHERE id = ?", [id])
    }

    pub fn matters(&self) -> Result<Vec<Matter>> {
        self.all("SELECT id, name, note, created, closed, (SELECT COUNT(*) FROM saved WHERE matter = m.id) FROM matter m ORDER BY closed IS NOT NULL, name", [], |r| {
            Ok(Matter { id: r.get(0)?, name: r.get(1)?, note: r.get(2)?, created: r.get(3)?, closed: r.get(4)?, items: r.get(5)? })
        })
    }
    pub fn add_matter(&self, name: &str) -> Result<i64> {
        self.add("INSERT INTO matter (name, created) VALUES (?,?)", params![name, now()])
    }
    pub fn edit_matter(&self, id: i64, name: &str, note: &str) -> Result<()> {
        self.run("UPDATE matter SET name = ?, note = ? WHERE id = ?", params![name, note, id])
    }
    pub fn close_matter(&self, id: i64, closed: bool) -> Result<()> {
        self.run("UPDATE matter SET closed = ? WHERE id = ?", params![closed.then(now), id])
    }
    pub fn delete_matter(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM matter WHERE id = ?", [id])
    }

    fn read_saved(r: &Row) -> Result<Saved> {
        Ok(Saved {
            id: r.get(0)?,
            item: Keep {
                matter: r.get(1)?,
                kind: r.get(2)?,
                id: r.get(3)?,
                place: r.get(4)?,
                text: r.get(5)?,
                note: r.get(6)?,
            },
            created: r.get(7)?,
        })
    }
    pub fn saved(&self, matter: i64) -> Result<Vec<Saved>> {
        self.all(
            "SELECT id, matter, kind, ref, place, text, note, created FROM saved WHERE matter = ? ORDER BY kind, id",
            [matter],
            Self::read_saved,
        )
    }
    pub fn saved_for(&self, kind: &str, id: i64) -> Result<Vec<Saved>> {
        self.all("SELECT id, matter, kind, ref, place, text, note, created FROM saved WHERE kind = ? AND ref = ? ORDER BY id", params![kind, id], Self::read_saved)
    }
    pub fn save(&self, s: &Keep) -> Result<i64> {
        let same = self.one(
            "SELECT id FROM saved WHERE matter IS ? AND kind = ? AND ref = ? AND place = ? AND text = ?",
            params![s.matter, s.kind, s.id, s.place, s.text],
            |r| r.get(0),
        )?;
        if let Some(id) = same {
            return Ok(id);
        }
        self.add(
            "INSERT INTO saved (matter, kind, ref, place, text, note, created) VALUES (?,?,?,?,?,?,?)",
            params![s.matter, s.kind, s.id, s.place, s.text, s.note, now()],
        )
    }
    pub fn annotate(&self, id: i64, note: &str) -> Result<()> {
        self.run("UPDATE saved SET note = ? WHERE id = ?", params![note, id])
    }
    pub fn unsave(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM saved WHERE id = ?", [id])
    }

    pub fn drafts(&self) -> Result<Vec<DraftInfo>> {
        self.all(
            "SELECT id, title, matter, created, json_extract(report, '$.counts') FROM draft ORDER BY id DESC",
            [],
            |r| {
                Ok(DraftInfo {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    matter: r.get(2)?,
                    created: r.get(3)?,
                    counts: read_json(r, 4)?,
                })
            },
        )
    }
    pub fn draft(&self, id: i64) -> Result<Option<Draft>> {
        self.one("SELECT id, title, path, matter, created, report FROM draft WHERE id = ?", [id], |r| {
            Ok(Draft {
                id: r.get(0)?,
                title: r.get(1)?,
                path: r.get(2)?,
                matter: r.get(3)?,
                created: r.get(4)?,
                report: read_json(r, 5)?,
            })
        })
    }
    pub fn add_draft(&self, title: &str, path: Option<&str>, matter: Option<i64>, report: &Report) -> Result<i64> {
        self.add(
            "INSERT INTO draft (title, path, matter, report, created) VALUES (?,?,?,?,?)",
            params![title, path, matter, json(report), now()],
        )
    }
    pub fn update_draft(&self, id: i64, report: &Report) -> Result<()> {
        self.run("UPDATE draft SET report = ? WHERE id = ?", params![json(report), id])
    }
    pub fn move_draft(&self, id: i64, matter: Option<i64>) -> Result<()> {
        self.run("UPDATE draft SET matter = ? WHERE id = ?", params![matter, id])
    }
    pub fn delete_draft(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM draft WHERE id = ?", [id])
    }

    pub fn look(&self, kind: &str, id: i64) -> Result<()> {
        self.run("INSERT INTO seen VALUES (?,?,?) ON CONFLICT DO UPDATE SET at = excluded.at", params![kind, id, now()])
    }
    pub fn recent(&self, kind: &str, limit: i64) -> Result<Vec<i64>> {
        self.all("SELECT ref FROM seen WHERE kind = ? ORDER BY at DESC LIMIT ?", params![kind, limit], |r| r.get(0))
    }

    pub fn settings(&self) -> Result<BTreeMap<String, String>> {
        Ok(self.all("SELECT key, value FROM setting", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
    }
    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.run(
            "INSERT INTO setting VALUES (?,?) ON CONFLICT DO UPDATE SET value = excluded.value",
            params![key, value],
        )
    }
}
