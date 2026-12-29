//! The library is one read-only SQLite file. Judgment text is stored compressed, one row per decision; the full-text
//! index holds stems only and points back to a paragraph through its rowid.

use serde::{Deserialize, Serialize};

pub const VERSION: i64 = 2;

pub const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID;
CREATE TABLE decision (
  id INTEGER PRIMARY KEY, number INTEGER, year INTEGER, volume INTEGER, month TEXT, issue TEXT, decided TEXT,
  bench TEXT, field TEXT, subject TEXT, petitioner TEXT, respondent TEXT, sides TEXT, case_no TEXT, judges TEXT,
  repaired INTEGER, cited INTEGER NOT NULL DEFAULT 0, trouble TEXT, lead TEXT, body BLOB NOT NULL);
CREATE INDEX decision_number ON decision(number);
CREATE TABLE cite (
  source INTEGER NOT NULL, para INTEGER NOT NULL, start INTEGER NOT NULL, stop INTEGER NOT NULL,
  target INTEGER, number INTEGER, year INTEGER, page INTEGER, pin INTEGER, treatment TEXT NOT NULL);
CREATE INDEX cite_target ON cite(target);
CREATE INDEX cite_source ON cite(source);
CREATE TABLE law (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, year INTEGER, kind TEXT, volume TEXT, page TEXT, pdf TEXT,
  certain REAL, amended TEXT, preamble TEXT, schedules TEXT, repealed_by INTEGER, repealed_in TEXT, cited INTEGER NOT NULL DEFAULT 0);
CREATE TABLE section (
  law INTEGER NOT NULL, seq INTEGER NOT NULL, no TEXT NOT NULL, title TEXT, chapter TEXT, text TEXT,
  PRIMARY KEY (law, seq)) WITHOUT ROWID;
CREATE TABLE law_ref (law INTEGER NOT NULL, section TEXT NOT NULL, decision INTEGER NOT NULL, para INTEGER NOT NULL, part TEXT NOT NULL,
  PRIMARY KEY (law, section, decision, para)) WITHOUT ROWID;
CREATE INDEX law_ref_decision ON law_ref(decision);
CREATE TABLE judge (key TEXT NOT NULL, name TEXT NOT NULL, decision INTEGER NOT NULL, PRIMARY KEY (key, decision)) WITHOUT ROWID;
CREATE TABLE word (stem TEXT PRIMARY KEY, skeleton TEXT NOT NULL, uses INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX word_skeleton ON word(skeleton);
CREATE VIRTUAL TABLE para_fts USING fts5(t, content='', tokenize=\"unicode61 remove_diacritics 0 categories 'L* N* Co Mn Mc'\");
CREATE VIRTUAL TABLE section_fts USING fts5(t, content='', tokenize=\"unicode61 remove_diacritics 0 categories 'L* N* Co Mn Mc'\");
CREATE VIRTUAL TABLE para_terms USING fts5vocab(para_fts, row);
";

/// The parts of a judgment. `Note` and `Head` are the reporter's headnotes and caption, the rest the court's own text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Note,
    Facts,
    Reasoning,
    Separate,
    Close,
    Head,
}

impl Part {
    const ALL: [Self; 6] = [Self::Note, Self::Facts, Self::Reasoning, Self::Separate, Self::Close, Self::Head];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Facts => "facts",
            Self::Reasoning => "reasoning",
            Self::Separate => "separate",
            Self::Close => "close",
            Self::Head => "head",
        }
    }
}

/// rowid of an indexed paragraph: decision, part, position
pub const fn rowid(decision: i64, part: Part, idx: usize) -> i64 {
    (decision * 8 + part as i64) * 4096 + idx as i64
}
pub fn from_rowid(row: i64) -> (i64, Part, usize) {
    (row / 32768, Part::ALL[(row / 4096 % 8) as usize], (row % 4096) as usize)
}
