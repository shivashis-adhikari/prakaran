//! Everything the app reads from the library.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use indexmap::IndexMap;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Params, Row, params};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::align::{Found, Match, locate};
use crate::cite::{LawRef, LawScanner, english_acts, leading_number, precedents};
use crate::dates::Bs;
use crate::laws::{LawIndex, is_constitution, still_named};
use crate::limits::Limit;
use crate::query::{self, Term};
use crate::schema::{Part, from_rowid};
use crate::text::{
    Mark, clean, fold, has_nepali, has_phrase, head, is_digit, len, nepali_digits, number, padded, re, romanize,
    skeleton, stem, tail, tokens, unit_marks, units, words,
};
use crate::treatment::{Treatment, sentence_at};
use crate::write::{Body, judge_key, law_rows};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    pub id: i64,
    pub number: Option<i64>,
    pub year: Option<i64>,
    pub issue: String,
    pub month: String,
    pub decided: Option<String>,
    pub bench: Option<String>,
    pub field: String,
    pub subject: String,
    pub petitioner: String,
    pub respondent: String,
    /// The same two, without addresses and parentage.
    pub sides: [String; 2],
    pub judges: Vec<String>,
    pub cited: i64,
    pub trouble: Option<Treatment>,
}
impl Card {
    const FIELDS: &str = "id, number, year, issue, month, decided, bench, field, subject, petitioner, respondent, sides, judges, cited, trouble";
    fn read(r: &Row) -> rusqlite::Result<Self> {
        let sides: String = r.get(11)?;
        let (a, b) = sides.split_once('\n').unwrap_or((&sides, ""));
        Ok(Self {
            id: r.get(0)?,
            number: r.get(1)?,
            year: r.get(2)?,
            issue: r.get(3)?,
            month: r.get(4)?,
            decided: r.get(5)?,
            bench: r.get(6)?,
            field: r.get(7)?,
            subject: r.get(8)?,
            petitioner: r.get(9)?,
            respondent: r.get(10)?,
            sides: [a.to_owned(), b.to_owned()],
            judges: r.get::<_, String>(12)?.lines().map(str::to_owned).collect(),
            cited: r.get(13)?,
            trouble: r.get(14)?,
        })
    }
    fn date(&self) -> Option<Bs> {
        Bs::parse(self.decided.as_deref()?)
    }
}

/// Marks count UTF-16 units, here and in everything else that is sent to the interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Passage {
    pub slot: Part,
    pub idx: usize,
    /// प्रकरण number
    pub n: Option<i64>,
    pub text: String,
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Hit {
    #[serde(flatten)]
    pub card: Card,
    pub passages: Vec<Passage>,
    pub score: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Relevance,
    Newest,
    Cited,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub bench: Vec<String>,
    pub field: Vec<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub judge: Option<String>,
    pub law: Option<i64>,
    pub section: Option<String>,
    pub sort: Sort,
}
#[derive(Debug, Serialize)]
pub struct Shown {
    pub label: String,
    pub also: Vec<String>,
}
#[derive(Debug, Default, Serialize)]
pub struct Facets {
    pub bench: BTreeMap<String, usize>,
    pub field: BTreeMap<String, usize>,
    pub years: BTreeMap<i64, usize>,
}
#[derive(Debug, Serialize)]
pub struct Results {
    pub total: usize,
    pub hits: Vec<Hit>,
    pub terms: Vec<Shown>,
    pub facets: Facets,
}

#[derive(Clone, Debug, Serialize)]
pub struct Link {
    pub start: usize,
    pub stop: usize,
    pub kind: &'static str,
    pub id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub treatment: Option<Treatment>,
}
#[derive(Debug, Serialize)]
pub struct Linked {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<i64>,
    pub text: String,
    pub links: Vec<Link>,
}
#[derive(Debug, Serialize)]
pub struct LinkedPara {
    pub n: Option<i64>,
    pub part: Part,
    pub text: String,
    pub links: Vec<Link>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FullDecision {
    #[serde(flatten)]
    pub card: Card,
    pub volume: Option<i64>,
    pub case_no: String,
    pub repaired: bool,
    pub headnotes: Vec<Linked>,
    pub relied: Vec<Linked>,
    pub laws: Vec<Linked>,
    pub lower: Vec<String>,
    pub paras: Vec<LinkedPara>,
    pub cites: Vec<Cited>,
    pub cited_by: Vec<Citing>,
    pub source: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct Cited {
    #[serde(flatten)]
    pub card: Card,
    pub treatment: Treatment,
    pub para: i64,
}
/// A later judgment, with the sentence in which it cites or applies something.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Citing {
    #[serde(flatten)]
    pub card: Card,
    pub treatment: Treatment,
    /// Below zero: the list of precedents at its head, counting down from -1.
    pub para: i64,
    pub n: Option<i64>,
    pub sentence: String,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Repealed {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub section: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LawCard {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub kind: Option<String>,
    pub volume: Option<String>,
    pub cited: i64,
    pub has_text: bool,
    pub repealed: Option<Repealed>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub no: String,
    pub title: String,
    pub chapter: String,
    pub text: String,
    pub uses: i64,
}
#[derive(Debug, Serialize)]
pub struct FullLaw {
    #[serde(flatten)]
    pub card: LawCard,
    pub page: Option<String>,
    pub certain: f64,
    pub amended: Option<String>,
    pub preamble: String,
    pub schedules: String,
    pub sections: Vec<Section>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SectionHit {
    pub law: LawCard,
    pub no: String,
    pub title: String,
    pub text: String,
    pub marks: Vec<Mark>,
    pub score: f64,
    /// How much of the query it has, 0 to 1.
    #[serde(skip)]
    pub share: f64,
}
#[derive(Debug, Serialize)]
pub struct Judge {
    pub key: String,
    pub name: String,
    pub n: i64,
}
/// Where quoted words were found.
#[derive(Clone, Debug, Serialize)]
pub struct Traced {
    pub card: Card,
    pub slot: Part,
    pub idx: usize,
    pub n: Option<i64>,
    pub text: String,
    pub found: Found,
}
#[derive(Debug, Serialize)]
pub struct Stats {
    pub decisions: usize,
    pub laws: i64,
    pub from: i64,
    pub to: i64,
    pub built: String,
    pub last: i64,
}

const fn weight(part: Part) -> f64 {
    match part {
        Part::Note => 1.7,
        Part::Head => 1.35,
        Part::Reasoning => 1.15,
        Part::Facts => 0.75,
        Part::Separate => 0.7,
        Part::Close => 0.25,
    }
}
fn bench_weight(bench: Option<&str>) -> f64 {
    match bench {
        Some("larger") => 1.3,
        Some("constitutional") => 1.25,
        Some("full") => 1.18,
        Some("special") => 1.12,
        _ => 1.0,
    }
}
fn descending(a: f64, b: f64) -> std::cmp::Ordering {
    b.total_cmp(&a)
}

struct Ranked {
    id: i64,
    score: f64,
    rows: Vec<(Part, usize, f64)>,
}

const LAW: &str = "SELECT l.id, l.title, l.year, l.kind, l.volume, l.cited, l.pdf IS NOT NULL, r.id, r.title, r.year, l.repealed_in, l.page, l.certain, l.amended, l.preamble, l.schedules FROM law l LEFT JOIN law r ON r.id = l.repealed_by";
fn law_card(r: &Row) -> rusqlite::Result<LawCard> {
    let repealed = match r.get(7)? {
        Some(id) => Some(Repealed { id, title: r.get(8)?, year: r.get(9)?, section: r.get(10)? }),
        None => None,
    };
    Ok(LawCard {
        id: r.get(0)?,
        title: r.get(1)?,
        year: r.get(2)?,
        kind: r.get(3)?,
        volume: r.get(4)?,
        cited: r.get(5)?,
        has_text: r.get(6)?,
        repealed,
    })
}

pub struct Library {
    db: Mutex<Connection>,
    pub path: PathBuf,
    cards: IndexMap<i64, Card, FxBuildHasher>,
    by_number: FxHashMap<i64, Vec<i64>>,
    pub last_number: i64,
    pub last_year: i64,
    scanner: LawScanner,
    laws: LawIndex,
    uses: Mutex<HashMap<String, i64>>,
    names: OnceLock<HashMap<String, Vec<i64>>>,
    /// Parties of each judgment, every word with its spaces and variants of spelling gone.
    squeezed: OnceLock<Vec<(i64, String)>>,
    /// The last few read, newest at the end.
    bodies: Mutex<IndexMap<i64, Arc<Body>, FxBuildHasher>>,
    pub(crate) limits: OnceLock<Vec<Limit>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Library {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.execute_batch("PRAGMA cache_size = -8000; PRAGMA mmap_size = 1000000000;")?;
        let cards: IndexMap<i64, Card, FxBuildHasher> = db
            .prepare(&format!("SELECT {} FROM decision ORDER BY id", Card::FIELDS))?
            .query_map([], |r| Card::read(r).map(|c| (c.id, c)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut by_number: FxHashMap<i64, Vec<i64>> = FxHashMap::default();
        for c in cards.values() {
            if let Some(n) = c.number {
                by_number.entry(n).or_default().push(c.id);
            }
        }
        let last_number = by_number.keys().copied().max().unwrap_or(0);
        let last_year = by_number.get(&last_number).and_then(|ids| cards[&ids[0]].year).unwrap_or(0);
        let laws = law_rows(&db)?;
        Ok(Self {
            db: Mutex::new(db),
            path: path.to_owned(),
            cards,
            by_number,
            last_number,
            last_year,
            scanner: LawScanner::new(laws.iter().map(|l| l.title.as_str()).filter(|t| !t.contains("मुलुकी ऐन,"))),
            laws: LawIndex::new(laws),
            uses: Mutex::default(),
            names: OnceLock::new(),
            squeezed: OnceLock::new(),
            bodies: Mutex::default(),
            limits: OnceLock::new(),
        })
    }

    /// The library ships with the app and is only read, so a query that fails is a bug, not something to recover from.
    pub(crate) fn rows<T>(
        &self,
        sql: &str,
        args: impl Params,
        read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        lock(&self.db).prepare_cached(sql).and_then(|mut q| q.query_map(args, read)?.collect()).expect("library query")
    }
    fn row<T>(&self, sql: &str, args: impl Params, read: impl FnOnce(&Row) -> rusqlite::Result<T>) -> Option<T> {
        lock(&self.db).prepare_cached(sql).and_then(|mut q| q.query_row(args, read).optional()).expect("library query")
    }

    pub fn meta(&self, key: &str) -> Option<String> {
        self.row("SELECT value FROM meta WHERE key = ?", [key], |r| r.get(0))
    }
    pub fn len(&self) -> usize {
        self.cards.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn stats(&self) -> Stats {
        let years = || self.cards.values().filter_map(|c| c.year);
        Stats {
            decisions: self.cards.len(),
            laws: self.row("SELECT COUNT(*) FROM law WHERE pdf IS NOT NULL", [], |r| r.get(0)).unwrap_or(0),
            from: years().min().unwrap_or(0),
            to: years().max().unwrap_or(0),
            built: self.meta("built").unwrap_or_default(),
            last: self.last_id(),
        }
    }
    pub fn last_id(&self) -> i64 {
        self.meta("last").and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    pub fn card(&self, id: i64) -> Option<&Card> {
        self.cards.get(&id)
    }

    pub fn body(&self, id: i64) -> Option<Arc<Body>> {
        if let Some(b) = lock(&self.bodies).get(&id) {
            return Some(b.clone());
        }
        let packed: Vec<u8> = self.row("SELECT body FROM decision WHERE id = ?", [id], |r| r.get(0))?;
        let body: Arc<Body> = Arc::new(serde_json::from_slice(&zstd::decode_all(&packed[..]).ok()?).ok()?);
        let mut kept = lock(&self.bodies);
        if kept.len() >= 48 {
            kept.shift_remove_index(0);
        }
        kept.insert(id, body.clone());
        Some(body)
    }

    /// A paragraph or headnote, with its प्रकरण number.
    pub fn passage(&self, id: i64, slot: Part, idx: usize) -> Option<(Option<i64>, String)> {
        let b = self.body(id)?;
        match slot {
            Part::Note => b.headnotes.get(idx).map(|h| (h.pin, h.text.clone())),
            Part::Head => Some((None, self.card(id)?.subject.clone())),
            _ => b.paras.get(idx).map(|p| (Self::para_number(&b, idx), p.2.clone())),
        }
    }

    /// Unnumbered paragraphs belong to the last numbered one before them.
    pub fn para_number(b: &Body, idx: usize) -> Option<i64> {
        b.paras[..=idx].iter().rev().find_map(|p| p.0)
    }
    pub fn last_para(&self, id: i64) -> i64 {
        // the reporter sometimes counts paragraphs the page doesn't number
        self.body(id)
            .and_then(|b| b.paras.iter().filter_map(|p| p.0).chain(b.headnotes.iter().filter_map(|h| h.pin)).max())
            .unwrap_or(0)
    }
    pub fn last_section(&self, law: i64) -> i64 {
        self.rows("SELECT no FROM section WHERE law = ?", [law], |r| r.get::<_, String>(0))
            .iter()
            .filter_map(|no| leading_number(no))
            .max()
            .unwrap_or(0)
    }

    /// Decision numbers run on from year to year, so the neighbours of a number say which year it belongs to.
    pub fn year_near(&self, number: i64) -> Option<i64> {
        let mut years = Vec::new();
        for d in 1..40 {
            if years.len() >= 6 {
                break;
            }
            for n in [number - d, number + d] {
                years.extend(self.by_number.get(&n).into_iter().flatten().filter_map(|id| self.cards[id].year));
            }
        }
        years.sort_unstable();
        years.get(years.len() / 2).copied()
    }

    /// How many paragraphs a stem is in.
    fn uses(&self, term: &str) -> i64 {
        if let Some(n) = lock(&self.uses).get(term) {
            return *n;
        }
        let n = self.row("SELECT doc FROM para_terms WHERE term = ?", [term], |r| r.get(0)).unwrap_or(0);
        lock(&self.uses).insert(term.to_owned(), n);
        n
    }
    /// Judgments with this word among the parties' names.
    pub fn with_party(&self, word: &str) -> &[i64] {
        let names = self.names.get_or_init(|| {
            let mut n: HashMap<String, Vec<i64>> = HashMap::new();
            for c in self.cards.values() {
                for w in c.sides.iter().flat_map(|s| words(s)).map(stem) {
                    let ids = n.entry(w).or_default();
                    if ids.last() != Some(&c.id) {
                        ids.push(c.id);
                    }
                }
            }
            n
        });
        names.get(word).map_or(&[], Vec::as_slice)
    }
    /// How many judgments have a party called this. None for a word that is seldom a name: "यस सम्बन्धमा" before a name isn't part of it.
    pub fn named(&self, word: &str) -> Option<i64> {
        let n = self.with_party(word).len() as i64;
        (n * 40 >= self.uses(word)).then_some(n)
    }
    /// 0 for a word in every judgment, about 12 for one in a handful.
    pub fn rarity(&self, term: &str) -> f64 {
        (300_000.0 / (1.0 + self.uses(term) as f64)).ln_1p()
    }
    /// A phrase is as rare as its commonest word, and a term as rare as its rarest phrase.
    pub fn term_rarity(&self, t: &Term) -> f64 {
        t.forms
            .iter()
            .map(|f| f.iter().map(|w| self.rarity(w)).fold(f64::INFINITY, f64::min))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn query(&self, q: &str) -> Vec<Term> {
        query::parse(q, |key| {
            self.rows("SELECT stem FROM word WHERE skeleton = ? ORDER BY uses DESC LIMIT 40", [key], |r| r.get(0))
        })
    }

    // --- search ---

    pub fn search(&self, q: &str, f: &Filters, offset: usize, limit: usize) -> Results {
        let allow = self.allowed(f);
        let query = self.query(q);
        let mut ranked = if query.is_empty() {
            self.cards
                .values()
                .rev()
                .filter(|c| allow(c))
                .map(|c| Ranked { id: c.id, score: 0.0, rows: vec![] })
                .collect()
        } else {
            self.rank(&query, &allow)
        };
        let direct: Vec<Ranked> = self
            .direct(q)
            .into_iter()
            .filter(|id| allow(&self.cards[id]))
            .map(|id| Ranked { id, score: 1.0, rows: vec![] })
            .collect();
        if !direct.is_empty() {
            ranked = direct;
        } else {
            // मोहन बहादुर is as often printed मोहनबहादुर, and neither finds the other word by word
            let named = self.with_name(q);
            if !named.is_empty() {
                let top = ranked.first().map_or(1.0, |r| r.score);
                for r in &mut ranked {
                    if named.contains(&r.id) {
                        r.score += top;
                    }
                }
                let seen: HashSet<i64> = ranked.iter().map(|r| r.id).collect();
                ranked.extend(
                    named
                        .iter()
                        .filter(|id| !seen.contains(id))
                        .filter(|id| allow(&self.cards[*id]))
                        .map(|id| Ranked { id: *id, score: top, rows: vec![] }),
                );
                ranked.sort_by(|a, b| descending(a.score, b.score));
            }
        }

        let card = |r: &Ranked| &self.cards[&r.id];
        match f.sort {
            Sort::Relevance => {}
            Sort::Newest => {
                let date =
                    |r: &Ranked| card(r).decided.clone().unwrap_or_else(|| card(r).year.unwrap_or(0).to_string());
                ranked.sort_by_cached_key(|r| std::cmp::Reverse(date(r)));
            }
            Sort::Cited => ranked.sort_by(|a, b| card(b).cited.cmp(&card(a).cited).then(descending(a.score, b.score))),
        }
        let mut facets = Facets::default();
        for c in ranked.iter().map(card) {
            if let Some(b) = &c.bench {
                *facets.bench.entry(b.clone()).or_default() += 1;
            }
            *facets.field.entry(c.field.clone()).or_default() += 1;
            *facets.years.entry(c.year.unwrap_or(0)).or_default() += 1;
        }
        let hits = ranked
            .iter()
            .skip(offset)
            .take(limit)
            .map(|r| Hit { card: card(r).clone(), score: r.score, passages: self.passages(r.id, &r.rows, &query) })
            .collect();
        Results {
            total: ranked.len(),
            hits,
            terms: query.into_iter().map(|t| Shown { label: t.label, also: t.also }).collect(),
            facets,
        }
    }

    /// Judgments with a party called this, spaces aside. Two words at least: one alone is searched for as it is.
    fn with_name(&self, q: &str) -> HashSet<i64> {
        let q = re!(r"(?i)\s(?:वि\.?|विरुद्ध|vs?\.?)\s.*$").replace(q.trim(), "").into_owned();
        let (whole, latin) = (squeezed(&q), q.is_ascii());
        let two = q.split_whitespace().nth(1).is_some() || len(&q) > 7;
        let key = if latin { skeleton(&whole) } else { whole };
        if !two || q.contains(is_digit) || len(&key) < if latin { 7 } else { 8 } {
            return HashSet::new();
        }
        // the letters a name can begin with, so that few have to be spelled out in Latin
        let first: HashSet<char> = ('अ'..='ह')
            .filter(|c| latin && skeleton(&romanize(&c.to_string())).chars().next() == key.chars().next())
            .collect();
        self.squeezed
            .get_or_init(|| {
                self.cards
                    .values()
                    .map(|c| {
                        let words =
                            |s: &str| s.split_whitespace().map(|w| format!("|{}", squeezed(w))).collect::<String>();
                        (c.id, format!("{}||{}", words(&c.petitioner), words(&c.respondent)))
                    })
                    .collect()
            })
            .iter()
            .filter(|(_, line)| {
                let words: Vec<&str> = line.split('|').collect();
                (0..words.len()).any(|i| {
                    // a name starts where a word does, so it isn't found in the middle of another
                    let run = || words[i..].iter().take_while(|w| !w.is_empty()).take(6).copied().collect::<String>();
                    if latin {
                        words[i].starts_with(|c| first.contains(&c)) && skeleton(&romanize(&run())).starts_with(&key)
                    } else {
                        !words[i].is_empty() && run().starts_with(&key)
                    }
                })
            })
            .map(|x| x.0)
            .collect()
    }

    fn allowed<'f>(&self, f: &'f Filters) -> impl Fn(&Card) -> bool + 'f {
        let judge: Option<FxHashSet<i64>> = f
            .judge
            .as_ref()
            .map(|j| self.rows("SELECT decision FROM judge WHERE key = ?", [j], |r| r.get(0)).into_iter().collect());
        let law: Option<FxHashSet<i64>> = f.law.map(|l| {
            self.rows(
                "SELECT DISTINCT decision FROM law_ref WHERE law = ?1 AND (?2 IS NULL OR section = ?2)",
                params![l, f.section],
                |r| r.get(0),
            )
            .into_iter()
            .collect()
        });
        move |c| {
            let year = c.year.unwrap_or(0);
            (f.bench.is_empty() || c.bench.as_ref().is_some_and(|b| f.bench.contains(b)))
                && (f.field.is_empty() || f.field.contains(&c.field))
                && f.from.is_none_or(|y| year >= y)
                && f.to.is_none_or(|y| year <= y)
                && judge.as_ref().is_none_or(|s| s.contains(&c.id))
                && law.as_ref().is_none_or(|s| s.contains(&c.id))
        }
    }

    fn rank(&self, query: &[Term], allow: &dyn Fn(&Card) -> bool) -> Vec<Ranked> {
        struct Group<'q> {
            term: &'q Term,
            bit: u64,
            weight: f64,
            uses: i64,
        }
        let mut groups: Vec<Group> = Vec::new();
        for t in query {
            let uses = t.forms.iter().map(|f| f.iter().map(|w| self.uses(w)).min().unwrap_or(0)).max().unwrap_or(0);
            if uses == 0 {
                if t.required {
                    return vec![];
                }
                continue;
            }
            // मुद्दा, अदालत and हक are in everything: finding one says little, and missing one says little
            let dull = if uses > 60_000 {
                0.3
            } else if uses > 25_000 {
                0.6
            } else {
                1.0
            };
            groups.push(Group { term: t, bit: 0, weight: t.weight * dull, uses });
        }
        // +word and "phrase" go first, so the limit never drops them
        groups.sort_by_key(|g| (!g.term.required, g.uses));
        let limit = groups.iter().take_while(|g| g.term.required).count().max(12).min(groups.len()).min(64);
        groups.truncate(limit);
        for (i, g) in groups.iter_mut().enumerate() {
            g.bit = 1u64 << i;
        }

        // rowid -> score and which groups it has; the same bits for the whole decision
        let mut found: IndexMap<i64, (f64, u64), FxBuildHasher> = IndexMap::default();
        let mut whole: FxHashMap<i64, u64> = FxHashMap::default();
        for (order, g) in groups.iter().enumerate() {
            // Words found nearly everywhere can add to a match but shouldn't make one.
            let only_known = order > 0 && !g.term.required && g.uses > 45_000 && !found.is_empty();
            self.rows("SELECT rowid, rank FROM para_fts WHERE para_fts MATCH ?", [g.term.expression()], |r| {
                let (row, rank): (i64, f64) = (r.get(0)?, r.get(1)?);
                if only_known && !found.contains_key(&row) {
                    return Ok(());
                }
                let e = found.entry(row).or_default();
                e.0 -= rank * g.weight;
                e.1 |= g.bit;
                *whole.entry(row / 32768).or_default() |= g.bit;
                Ok(())
            });
        }
        let need = groups.iter().filter(|g| g.term.required).fold(0u64, |m, g| m | g.bit);
        let total: f64 = groups.iter().map(|g| g.weight).sum();
        let covered = |bits: u64| {
            if total > 0.0 {
                groups.iter().filter(|g| bits & g.bit != 0).map(|g| g.weight).sum::<f64>() / total
            } else {
                0.0
            }
        };

        let mut by: IndexMap<i64, Vec<(Part, usize, f64)>, FxBuildHasher> = IndexMap::default();
        let every = groups.iter().fold(0u64, |m, g| m | g.bit);
        let mut full: FxHashSet<i64> = FxHashSet::default();
        for (&row, &(score, bits)) in &found {
            let (decision, slot, idx) = from_rowid(row);
            let all = whole[&decision];
            if all & need != need || (groups.len() > 2 && covered(all) < 0.45) {
                continue;
            }
            if !self.cards.get(&decision).is_some_and(allow) {
                continue;
            }
            if bits & every == every {
                full.insert(decision);
            }
            by.entry(decision).or_default().push((slot, idx, score * weight(slot) * covered(bits).powf(1.6)));
        }
        let mut ranked: Vec<Ranked> = by
            .into_iter()
            .map(|(id, mut rows)| {
                rows.sort_by(|a, b| descending(a.2, b.2));
                let nth = |i: usize| rows.get(i).map_or(0.0, |r| r.2);
                let c = &self.cards[&id];
                let authority = bench_weight(c.bench.as_deref())
                    * (1.0 + 0.07 * (1.0 + c.cited as f64).log2())
                    * if c.trouble == Some(Treatment::Overruled) { 0.75 } else { 1.0 };
                let score = (nth(0) + 0.25 * nth(1) + 0.1 * nth(2)) * covered(whole[&id]) * authority;
                rows.truncate(4);
                Ranked { id, score, rows }
            })
            .collect();
        ranked.sort_by(|a, b| descending(a.score, b.score));

        // Judgments on a point cite the case that settled it. Let the top results vote.
        if ranked.len() > 4 {
            let top: Vec<i64> = ranked.iter().take(60).map(|r| r.id).collect();
            let votes: FxHashMap<i64, i64> = self.cited_among(&top).into_iter().filter(|v| v.1 > 1).collect();
            for r in &mut ranked {
                r.score *= 1.0 + 0.14 * votes.get(&r.id).copied().unwrap_or(0) as f64;
            }
            ranked.sort_by(|a, b| descending(a.score, b.score));
        }
        // Thousands of judgments share two words of a three-word search. Past a point they aren't results, and sorting by date would put them first.
        // One with every word in a single paragraph always is.
        let floor = if groups.len() > 1 { ranked.first().map_or(0.0, |r| r.score) * 0.16 } else { 0.0 };
        ranked.retain(|r| r.score >= floor || full.contains(&r.id));
        ranked
    }

    /// "नि.नं. ८५२२", "8522", "ने.का.प. २०६७ अङ्क १२": the reader knows which one they want.
    pub fn direct(&self, q: &str) -> Vec<i64> {
        let trimmed = q.trim();
        // "NKP 2074 no 9870", "ni.na. 9870", "decision no. 8954"
        if let Some(c) = re!(r"(?i)^(?:n\.?\s?k\.?\s?p\.?|ने\.?\s?का\.?\s?प\.?)[\s,]*((?:20|२०)[०-९0-9]{2})[\s,]*(?:no|number|नं|नम्बर)?[\s.:]*([०-९0-9]{3,5})$").captures(trimmed) {
            return self.resolve(number(&c[2]), number(&c[1]), None);
        }
        // only when the citation is all there is, not part of a question
        let found = precedents(trimmed);
        if let [r] = found.as_slice()
            && trimmed[..r.start].trim_matches(|c: char| !c.is_alphanumeric()).is_empty()
            && trimmed[r.stop..].trim_matches(|c: char| !c.is_alphanumeric()).is_empty()
        {
            return self.resolve(r.number, r.year, r.page.as_deref());
        }
        let bare = re!(r"(?i)^(?:नि\.?\s*नं\.?|निर्णय\s*(?:नं|नम्बर)\.?|(?:decision\s*|dec\.?\s*)?(?:no|number)\.?|ni\.?\s*na\.?|decision)?\s*:?\s*([०-९0-9]{2,5})$").captures(trimmed);
        bare.and_then(|c| self.by_number.get(&number(&c[1])?).cloned()).unwrap_or_default()
    }

    pub fn resolve(&self, number: Option<i64>, year: Option<i64>, page: Option<&str>) -> Vec<i64> {
        if let Some(n) = number {
            let ids = self.by_number.get(&n).cloned().unwrap_or_default();
            let exact: Vec<i64> =
                ids.iter().copied().filter(|id| year.is_none() || self.cards[id].year == year).collect();
            return if exact.is_empty() { ids } else { exact };
        }
        if let (Some(y), Some(p)) = (year, page.and_then(leading_number)) {
            let at = self.rows(
                "SELECT DISTINCT target FROM cite WHERE year = ? AND page = ? AND target IS NOT NULL",
                [y, p],
                |r| r.get(0),
            );
            if at.len() == 1 {
                return at;
            }
        }
        vec![]
    }

    fn passages(&self, id: i64, rows: &[(Part, usize, f64)], query: &[Term]) -> Vec<Passage> {
        let Some(b) = self.body(id) else { return vec![] };
        let places = |note: bool| {
            rows.iter()
                .filter(move |r| !matches!(r.0, Part::Head | Part::Close) && (r.0 == Part::Note) == note)
                .map(|r| (r.0, r.1))
        };
        // the headnote is the court reporter's own summary: show it first when it matches at all
        let mut pick: Vec<(Part, usize)> = places(true).take(1).chain(places(false)).take(2).collect();
        if pick.is_empty() {
            pick.push(if b.headnotes.is_empty() {
                (Part::Reasoning, b.paras.iter().position(|p| p.1 == Part::Reasoning).unwrap_or(0))
            } else {
                (Part::Note, 0)
            });
        }
        pick.into_iter()
            .filter_map(|(slot, idx)| {
                let (n, text) = self.passage(id, slot, idx)?;
                let marks = marks_in(&text, query);
                let (text, marks) = clip(&text, &marks);
                Some(Passage { slot, idx, n, marks: unit_marks(&text, &marks), text })
            })
            .collect()
    }

    /// Judgments that these cite, with how many of them do.
    pub fn cited_among(&self, ids: &[i64]) -> Vec<(i64, i64)> {
        if ids.is_empty() {
            return vec![];
        }
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT target, COUNT(DISTINCT source) AS n FROM cite WHERE treatment != 'argued' AND target IS NOT NULL AND source != target AND source IN ({list}) GROUP BY target ORDER BY n DESC"
        );
        lock(&self.db)
            .prepare(&sql)
            .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .expect("library query")
    }

    /// Judgments that overruled one of these, or cite two of them and overruled another on the way, with the paragraph that does it.
    pub fn overruling(&self, ids: &[i64]) -> Vec<(i64, Part, usize)> {
        if ids.is_empty() {
            return vec![];
        }
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let sql = format!("SELECT o.source, MIN(o.para) FROM cite o JOIN cite c ON c.source = o.source AND c.target != c.source AND c.target IN ({list})
            WHERE o.treatment = 'overruled' AND o.para >= 0 GROUP BY o.source HAVING COUNT(DISTINCT c.target) > 1 OR SUM(o.target IN ({list})) > 0");
        let rows: Vec<(i64, i64)> = lock(&self.db)
            .prepare(&sql)
            .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .expect("library query");
        rows.into_iter()
            .filter_map(|(id, para)| {
                let para = usize::try_from(para).ok()?;
                Some((id, self.body(id)?.paras.get(para)?.1, para))
            })
            .filter(|r| r.1 != Part::Separate)
            .collect()
    }

    /// The part of one judgment that speaks to a question.
    pub fn closest(&self, id: i64, query: &[Term]) -> Option<(Part, usize)> {
        let b = self.body(id)?;
        let value = |text: &str| {
            let have = padded(words(text).map(stem));
            query.iter().filter(|t| t.forms.iter().any(|f| has_phrase(&have, f))).map(|t| t.weight).sum::<f64>()
        };
        let notes = b.headnotes.iter().enumerate().map(|(i, h)| (value(&h.text) * 1.3, Part::Note, i));
        let paras = b
            .paras
            .iter()
            .enumerate()
            .filter(|(_, p)| p.1 == Part::Reasoning)
            .map(|(i, p)| (value(&p.2), Part::Reasoning, i));
        let mut best = (0.0, None);
        for (v, slot, idx) in notes.chain(paras) {
            if v > best.0 {
                best = (v, Some((slot, idx)));
            }
        }
        best.1
    }

    // --- one decision ---

    pub fn decision(&self, id: i64) -> Option<FullDecision> {
        let card = self.card(id)?.clone();
        let b = self.body(id)?;
        let (volume, case_no, repaired) =
            self.row("SELECT volume, case_no, repaired FROM decision WHERE id = ?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        struct Cite {
            para: i64,
            start: usize,
            stop: usize,
            target: Option<i64>,
            treatment: Treatment,
        }
        let cites = self.rows(
            "SELECT para, start, stop, target, treatment FROM cite WHERE source = ? ORDER BY para, start",
            [id],
            |r| {
                Ok(Cite {
                    para: r.get(0)?,
                    start: r.get::<_, i64>(1)? as usize,
                    stop: r.get::<_, i64>(2)? as usize,
                    target: r.get(3)?,
                    treatment: r.get(4)?,
                })
            },
        );

        let when = card.date();
        let mut named = None; // the last constitution named in full
        let mut links = |text: &str, para: Option<i64>| {
            named = still_named(named, when);
            let mut out: Vec<Link> = cites
                .iter()
                .filter(|c| Some(c.para) == para)
                .map(|c| Link {
                    start: c.start,
                    stop: c.stop,
                    kind: "decision",
                    id: c.target,
                    section: None,
                    treatment: Some(c.treatment),
                })
                .collect();
            for r in self.scanner.scan(text) {
                let Some(law) = self.laws.find(&r, when, named) else { continue };
                if law.title.contains("संविधान") {
                    named = law.year;
                }
                if out.iter().any(|o| r.start < o.stop && o.start < r.stop) {
                    continue;
                }
                out.push(Link {
                    start: r.start,
                    stop: r.stop,
                    kind: "law",
                    id: Some(law.id),
                    section: r.sections.into_iter().next(),
                    treatment: None,
                });
            }
            out.sort_by_key(|l| l.start);
            for l in &mut out {
                (l.start, l.stop) = (units(text, l.start), units(text, l.stop));
            }
            out
        };
        let headnotes = b
            .headnotes
            .iter()
            .map(|h| Linked { pin: h.pin, text: h.text.clone(), links: links(&h.text, None) })
            .collect();
        let relied = b
            .relied
            .iter()
            .enumerate()
            .map(|(i, t)| Linked { pin: None, text: t.clone(), links: links(t, Some(-1 - i as i64)) })
            .collect();
        let laws = b.laws.iter().map(|t| Linked { pin: None, text: t.clone(), links: links(t, None) }).collect();
        let paras = b
            .paras
            .iter()
            .enumerate()
            .map(|(i, (n, part, t))| LinkedPara {
                n: *n,
                part: *part,
                text: t.clone(),
                links: links(t, Some(i as i64)),
            })
            .collect();

        let mut seen: IndexMap<i64, Cited> = IndexMap::new();
        for c in &cites {
            let Some(target) = c.target.filter(|t| *t != id) else { continue };
            seen.entry(target)
                .and_modify(|old| old.treatment = old.treatment.min(c.treatment))
                .or_insert_with(|| Cited { card: self.cards[&target].clone(), treatment: c.treatment, para: c.para });
        }
        Some(FullDecision {
            card,
            volume,
            case_no,
            repaired,
            headnotes,
            relied,
            laws,
            lower: b.lower.clone(),
            paras,
            cites: seen.into_values().collect(),
            cited_by: self.cited_by(id),
            source: format!("https://nkp.gov.np/full_detail/{id}"),
        })
    }

    /// One entry per later judgment, with the sentence that matters most.
    pub fn cited_by(&self, id: i64) -> Vec<Citing> {
        #[derive(Clone, Copy)]
        struct Place {
            source: i64,
            para: i64,
            start: usize,
            stop: usize,
            treatment: Treatment,
        }
        let rows = self.rows(
            "SELECT source, para, start, stop, treatment FROM cite WHERE target = ?1 AND source != ?1",
            [id],
            |r| {
                Ok(Place {
                    source: r.get(0)?,
                    para: r.get(1)?,
                    start: r.get::<_, i64>(2)? as usize,
                    stop: r.get::<_, i64>(3)? as usize,
                    treatment: r.get(4)?,
                })
            },
        );
        let mut best: IndexMap<i64, Place> = IndexMap::new();
        for r in rows {
            let Some(old) = best.get_mut(&r.source) else {
                best.insert(r.source, r);
                continue;
            };
            let treatment = old.treatment.min(r.treatment);
            if r.para >= 0 && (old.para < 0 || r.treatment < old.treatment) {
                *old = r;
            }
            old.treatment = treatment;
        }
        let mut out: Vec<Citing> = best
            .into_values()
            .filter_map(|r| {
                let b = self.body(r.source)?;
                let (text, n) = match usize::try_from(r.para) {
                    Ok(i) => (b.paras[i].2.as_str(), Self::para_number(&b, i)),
                    Err(_) => (b.relied.get((-1 - r.para) as usize).map_or("", String::as_str), None),
                };
                let (a, z) = if r.para < 0 { (0, text.len()) } else { sentence_at(text, r.start) };
                Some(Citing {
                    treatment: r.treatment,
                    para: r.para,
                    n,
                    ..self.citing(r.source, &text[a..z], &[(r.start - a, r.stop.min(z) - a)])?
                })
            })
            .collect();
        out.sort_by_key(|c| (c.treatment, std::cmp::Reverse(c.card.year.unwrap_or(0))));
        out
    }
    fn citing(&self, id: i64, sentence: &str, marks: &[Mark]) -> Option<Citing> {
        let lead = sentence.len() - sentence.trim_start().len();
        let marks: Vec<Mark> = marks
            .iter()
            .map(|&(a, z)| (a.saturating_sub(lead), z.saturating_sub(lead).min(sentence.trim().len())))
            .collect();
        let sentence = sentence.trim();
        Some(Citing {
            card: self.card(id)?.clone(),
            treatment: Treatment::Cited,
            para: 0,
            n: None,
            marks: unit_marks(sentence, &marks),
            sentence: sentence.to_owned(),
        })
    }

    // --- laws ---

    pub fn law_card(&self, id: i64) -> Option<LawCard> {
        self.row(&format!("{LAW} WHERE l.id = ?"), [id], law_card)
    }

    /// `all` includes laws that judgments mention but the library has no text of.
    pub fn law_list(&self, q: &str, all: bool) -> Vec<LawCard> {
        let mut cards = self.rows(
            &format!("{LAW} {} ORDER BY l.cited DESC", if all { "" } else { "WHERE l.pdf IS NOT NULL" }),
            [],
            law_card,
        );
        let q = clean(q);
        let q = re!(r"(?i)[\s,]*(?:को|का|मा)?\s*(?:(?:दफा|धारा|नियम|section|sec\.?|s\.|article|art\.?|rule)\s*)?(?:^|\s)[०-९0-9]{1,3}[क-ह]{0,2}$").replace(&q, "").into_owned(); // the section, if there's one
        let q = english_law(&q);
        let wanted: Vec<(bool, String)> = words(&q)
            .map(|w| if w.as_bytes()[0].is_ascii_alphabetic() { (true, skeleton(w)) } else { (false, stem(w)) })
            .collect();
        cards.retain(|c| {
            let name =
                format!("{} {}", c.title, c.year.map(|y| format!("{y} {}", nepali_digits(y))).unwrap_or_default());
            wanted.iter().all(|(latin, w)| {
                words(&name)
                    .any(|h| if *latin { skeleton(&romanize(h)).starts_with(w) } else { stem(h).starts_with(w) })
            })
        });
        if !wanted.is_empty() {
            cards.sort_by_key(|c| (c.repealed.is_some(), !c.has_text));
        } // what's in force first
        cards
    }

    /// "देवानी संहिता ४२२", "प्रमाण ऐन दफा ५४", "civil code 422", "section 54 evidence act"
    pub fn section_at(&self, q: &str) -> Vec<SectionHit> {
        const UNIT: &str = r"(?:दफा|धारा|नियम|section|sec\.?|s\.|article|art\.?|rule)";
        let q = clean(q);
        let after = re!(&format!(
            r"(?i)^(.{{3,}}?)[\s,]*(?:को|का|मा)?\s*(?:{UNIT}\s*)?\s([०-९0-9]{{1,3}}[क-ह]{{0,2}}[०-९0-9]{{0,2}})$"
        ))
        .captures(&q)
        .map(|c| (c[1].to_owned(), c[2].to_owned()));
        let before = || {
            re!(&format!(
                r"(?i)^{UNIT}\s*([०-९0-9]{{1,3}}[क-ह]{{0,2}}[०-९0-9]{{0,2}})(?:\s*,|\s+of(?:\s+the)?|\s)\s*(.{{3,}})$"
            ))
            .captures(&q)
            .map(|c| (c[2].to_owned(), c[1].to_owned()))
        };
        let Some((name, no)) = after.or_else(before) else { return vec![] };
        let no = crate::text::ascii_digits(&no);
        // the name typed can be part of several: the one it's most of comes first
        let mut laws: Vec<LawCard> = self.law_list(&name, false).into_iter().filter(|l| l.repealed.is_none()).collect();
        laws.sort_by_key(|l| {
            (words(&l.title).count().saturating_sub(words(&name).count()), std::cmp::Reverse(l.cited))
        });
        laws.into_iter()
            .take(3)
            .filter_map(|law| {
                let s = self.section(law.id, &no)?;
                Some(SectionHit {
                    law,
                    no: s.no,
                    title: s.title,
                    text: s.text,
                    marks: vec![],
                    score: f64::MAX,
                    share: 1.0,
                })
            })
            .collect()
    }

    pub fn law(&self, id: i64) -> Option<FullLaw> {
        let uses: IndexMap<String, i64> = self
            .rows("SELECT section, COUNT(DISTINCT decision) FROM law_ref WHERE law = ? GROUP BY section", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .into_iter()
            .collect();
        let mut sections = self.sections_of(id);
        for s in &mut sections {
            s.uses = uses.get(&s.no).copied().unwrap_or(0);
        }
        if sections.is_empty() {
            // no text, but judgments still apply it: list the sections they mention
            sections = uses
                .into_iter()
                .filter(|(no, _)| !no.is_empty())
                .map(|(no, uses)| Section {
                    no,
                    title: String::new(),
                    chapter: String::new(),
                    text: String::new(),
                    uses,
                })
                .collect();
            sections.sort_by_key(|s| leading_number(&s.no));
        }
        self.row(&format!("{LAW} WHERE l.id = ?"), [id], |r| {
            let page: Option<String> = r.get(11)?;
            Ok(FullLaw {
                card: law_card(r)?,
                page: page.filter(|p| !p.is_empty()).map(|p| format!("https://lawcommission.gov.np{p}")),
                certain: r.get::<_, Option<f64>>(12)?.unwrap_or(0.0),
                amended: r.get(13)?,
                preamble: r.get::<_, Option<String>>(14)?.unwrap_or_default(),
                schedules: r.get::<_, Option<String>>(15)?.unwrap_or_default(),
                sections,
            })
        })
    }
    pub fn sections_of(&self, law: i64) -> Vec<Section> {
        self.rows("SELECT no, title, chapter, text FROM section WHERE law = ? ORDER BY seq", [law], |r| {
            Ok(Section { no: r.get(0)?, title: r.get(1)?, chapter: r.get(2)?, text: r.get(3)?, uses: 0 })
        })
    }
    pub fn section(&self, law: i64, no: &str) -> Option<Section> {
        self.row("SELECT no, title, chapter, text FROM section WHERE law = ? AND no = ?", params![law, no], |r| {
            Ok(Section { no: r.get(0)?, title: r.get(1)?, chapter: r.get(2)?, text: r.get(3)?, uses: 0 })
        })
    }

    /// Judgments that apply a section, the ones that reason about it first.
    pub fn applying(&self, law: i64, section: &str) -> Vec<Citing> {
        let rows = self.rows(
            "SELECT decision, para, part FROM law_ref WHERE law = ? AND section = ?",
            params![law, section],
            |r| {
                let value = match r.get_ref(2)?.as_str()? {
                    "reasoning" => 3,
                    "separate" => 2,
                    "head" => 1,
                    _ => 0,
                };
                Ok((r.get::<_, i64>(0)?, (value, r.get::<_, i64>(1)? as usize)))
            },
        );
        let mut best: IndexMap<i64, (i32, usize)> = IndexMap::new();
        for (decision, place) in rows {
            let old = best.entry(decision).or_insert(place);
            if place.0 > old.0 {
                *old = place;
            }
        }
        let mut list: Vec<(&Card, i32, usize)> =
            best.into_iter().map(|(id, (value, para))| (&self.cards[&id], value, para)).collect();
        list.sort_by_key(|(c, value, _)| std::cmp::Reverse((*value, c.cited, c.year.unwrap_or(0))));
        list.into_iter()
            .take(60)
            .filter_map(|(c, _, para)| {
                let b = self.body(c.id)?;
                let place = b.paras.get(para);
                let text = place.map_or("", |p| p.2.as_str());
                let refs = self.scanner.scan(text);
                let about = |r: &&LawRef| {
                    if section.is_empty() {
                        self.laws.find(r, c.date(), None).is_some_and(|l| l.id == law)
                    } else {
                        r.sections.iter().any(|s| s == section)
                    }
                };
                let r = refs.iter().find(about);
                let mut out = match r {
                    Some(r) => {
                        let (a, z) = sentence_at(text, r.start);
                        self.citing(c.id, &text[a..z], &[(r.start - a, r.stop.min(z) - a)])?
                    }
                    None => self.citing(c.id, crate::text::head(text, 300), &[])?,
                };
                if out.sentence.is_empty() {
                    out.sentence = b.headnotes.first().map(|h| h.text.clone()).unwrap_or_default();
                }
                Some(Citing { para: para as i64, n: place.and_then(|_| Self::para_number(&b, para)), ..out })
            })
            .collect()
    }

    pub fn sections(&self, q: &str, limit: usize) -> Vec<SectionHit> {
        let query = self.query(q);
        let value: Vec<f64> = query.iter().map(|t| t.weight * self.term_rarity(t).min(7.0)).collect();
        let total: f64 = value.iter().sum();
        let mut found: IndexMap<i64, (f64, f64), FxBuildHasher> = IndexMap::default();
        for (t, v) in query.iter().zip(&value) {
            self.rows(
                "SELECT rowid, rank FROM section_fts WHERE section_fts MATCH ? LIMIT 4000",
                [t.expression()],
                |r| {
                    let e = found.entry(r.get(0)?).or_default();
                    e.0 -= r.get::<_, f64>(1)? * t.weight;
                    e.1 += v / total;
                    Ok(())
                },
            );
        }
        let least = if query.len() > 1 { 0.5 } else { 0.0 };
        let mut best: Vec<(i64, f64, f64)> = found
            .into_iter()
            .filter(|(_, (_, share))| *share > least)
            .map(|(row, (score, share))| (row, score * share.powf(1.5), share))
            .collect();
        best.sort_by(|a, b| descending(a.1, b.1));
        let mut out: Vec<SectionHit> = best
            .into_iter()
            .take(limit * 2)
            .filter_map(|(row, score, share)| {
                let (no, title, text): (String, String, String) = self.row(
                    "SELECT no, title, text FROM section WHERE law = ? AND seq = ?",
                    [row / 4096, row % 4096],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                let law = self.law_card(row / 4096)?;
                let score = score
                    * (1.0 + 0.05 * (1.0 + law.cited as f64).log2())
                    * if law.repealed.is_some() { 0.6 } else { 1.0 };
                Some(SectionHit {
                    law,
                    no,
                    title,
                    marks: unit_marks(&text, &marks_in(&text, &query)),
                    text,
                    score,
                    share,
                })
            })
            .collect();
        out.sort_by(|a, b| descending(a.score, b.score));
        let named = self.section_at(q);
        out.retain(|h| !named.iter().any(|n| n.law.id == h.law.id && n.no == h.no));
        out.splice(0..0, named);
        out.truncate(limit);
        out
    }

    /// The sections these judgments apply more often than the court does in general, with what that is worth.
    pub fn applied_by(&self, ids: &[i64]) -> Vec<(SectionHit, f64)> {
        if ids.is_empty() {
            return vec![];
        }
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT r.law, r.section, COUNT(DISTINCT r.decision) AS n, (SELECT COUNT(DISTINCT decision) FROM law_ref WHERE law = r.law AND section = r.section) \
            FROM law_ref r JOIN section s ON s.law = r.law AND s.no = r.section WHERE r.part != 'facts' AND r.decision IN ({list}) GROUP BY 1, 2 HAVING n > 1"
        );
        let rows: Vec<(i64, String, f64, f64)> = lock(&self.db)
            .prepare(&sql)
            .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect())
            .expect("library query");
        let mut out: Vec<_> = rows
            .into_iter()
            .filter_map(|(law, no, n, all)| {
                let worth = n * (n / ids.len() as f64 / (all / self.len() as f64)).ln();
                if worth < 6.0 {
                    return None;
                }
                let (law, s) = (self.law_card(law)?, self.section(law, &no)?);
                Some((
                    SectionHit { law, no, title: s.title, text: s.text, marks: vec![], score: 0.0, share: 0.0 },
                    worth,
                ))
            })
            .collect();
        out.sort_by(|a, b| descending(a.1, b.1));
        out.truncate(6);
        out
    }

    /// Every law and section a judgment applies outside its facts: paragraph, part, law, section.
    pub fn applies(&self, id: i64) -> Vec<(i64, String, LawCard, String)> {
        let rows = self.rows(
            "SELECT para, part, law, section FROM law_ref WHERE decision = ? AND part != 'facts'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)?, r.get(3)?)),
        );
        rows.into_iter().filter_map(|(para, part, law, no)| Some((para, part, self.law_card(law)?, no))).collect()
    }
    /// The laws a text names, as they stood when the judgment was given.
    pub fn laws_named(&self, text: &str, card: Option<&Card>) -> Vec<(LawCard, String)> {
        self.scanner
            .scan(text)
            .iter()
            .filter_map(|r| {
                Some((
                    self.law_card(self.laws.find(r, card.and_then(Card::date), None)?.id)?,
                    r.sections.first().cloned().unwrap_or_default(),
                ))
            })
            .collect()
    }
    pub fn scan_laws(&self, text: &str) -> Vec<LawRef> {
        self.scanner.scan_draft(text)
    }
    pub fn find_law(&self, r: &LawRef) -> Option<LawCard> {
        self.law_card(self.laws.checked(r)?.id)
    }

    // --- people ---

    pub fn judges(&self, q: &str) -> Vec<Judge> {
        let mut all = self.rows(
            "SELECT key, MIN(name), COUNT(*) AS n FROM judge GROUP BY key HAVING n > 2 ORDER BY n DESC",
            [],
            |r| Ok(Judge { key: r.get(0)?, name: r.get(1)?, n: r.get(2)? }),
        );
        let key = judge_key(q);
        let latin = re!(r"(?i)^[a-z\s.]+$").is_match(q);
        let q = &*re!(r"(?i)\b(?:dr|prof|justice|hon|shri)\b\.?").replace_all(q, "");
        let q = &*re!(r"(?i)\bk\.?\s*c\b\.?").replace_all(q, "ke si");
        let typed: Vec<String> = words(q).map(skeleton).collect();
        let run = skeleton(&q.split_whitespace().collect::<String>());
        // "khil raj" is stored खिलराज
        all.retain(|j| {
            if latin {
                typed.iter().all(|l| words(&j.name).any(|w| skeleton(&romanize(w)).starts_with(l)))
                    || len(&run) > 3 && skeleton(&romanize(&squeezed(&j.name))).contains(&run)
            } else {
                j.key.contains(&key)
            }
        });
        all.truncate(12);
        all
    }

    // --- quotations ---

    /// A quotation that runs on into the next paragraph.
    fn trace_across(&self, quote: &str, id: i64) -> Option<Traced> {
        let b = self.body(id)?;
        let size = crate::text::len(quote) * 3 / 2;
        let best = (1..b.paras.len())
            .filter_map(|i| {
                let (before, after) = (tail(&b.paras[i - 1].2, size), head(&b.paras[i].2, size));
                let text = format!("{before}\n{after}");
                let mut found = locate(quote, &text)?;
                if found.start >= before.len() || found.stop <= before.len() {
                    return None;
                }
                (found.start, found.stop) = (units(&text, found.start), units(&text, found.stop));
                Some((i - 1, text, found))
            })
            .min_by(|a, b| a.2.kind.cmp(&b.2.kind).then(b.2.score.total_cmp(&a.2.score)))?;
        let (idx, text, found) = best;
        Some(Traced {
            card: self.card(id)?.clone(),
            slot: b.paras[idx].1,
            idx,
            n: Self::para_number(&b, idx),
            text,
            found,
        })
    }

    /// Are these words, by and large, words that judgments use? A PDF can hold letters that only look right.
    pub fn readable(&self, text: &str) -> bool {
        let seen: HashSet<String> =
            words(text).filter(|w| has_nepali(w) && w.chars().nth(2).is_some()).take(600).map(stem).collect();
        seen.len() < 20 || seen.iter().filter(|w| self.uses(w) == 0).count() * 5 < seen.len()
    }

    /// Where in the library these words come from. The rarest words find the paragraph; alignment proves it.
    pub fn trace(&self, quote: &str, only: Option<i64>, limit: usize) -> Vec<Traced> {
        let mut seen = HashSet::new();
        let mut known: Vec<(String, i64)> = words(&clean(quote))
            .map(stem)
            .filter(|w| w.chars().nth(1).is_some() && seen.insert(w.clone()))
            .map(|w| {
                let n = self.uses(&w);
                (w, n)
            })
            .filter(|k| k.1 > 0)
            .collect();
        if known.is_empty() {
            return vec![];
        }
        known.sort_by_key(|k| k.1);

        let mut rows: IndexMap<i64, usize, FxBuildHasher> = IndexMap::default();
        let mut near = |list: &[&str]| {
            let all = list.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" AND ");
            for row in
                self.rows("SELECT rowid FROM para_fts WHERE para_fts MATCH ? LIMIT 3000", [all], |r| r.get::<_, i64>(0))
            {
                let (decision, slot, _) = from_rowid(row);
                if slot != Part::Head && only.is_none_or(|o| o == decision) {
                    *rows.entry(row).or_default() += list.len();
                }
            }
        };
        // several overlapping sets of words, so one misquoted word doesn't hide the source
        let rare: Vec<&str> = known.iter().take(12).map(|k| k.0.as_str()).collect();
        for i in 0..rare.len().min(6) {
            let mut set = vec![rare[i]];
            for j in [i + 2, i + 4] {
                if !set.contains(&rare[j % rare.len()]) {
                    set.push(rare[j % rare.len()]);
                }
            }
            near(&set);
        }
        if let Some(id) = only {
            // The limit above can hide a judgment whose words are all common. It's one judgment: read it all.
            let b = self.body(id);
            for (i, _) in b.iter().flat_map(|b| b.headnotes.iter().enumerate()) {
                rows.entry(crate::schema::rowid(id, Part::Note, i)).or_default();
            }
            for (i, p) in b.iter().flat_map(|b| b.paras.iter().enumerate()) {
                rows.entry(crate::schema::rowid(id, p.1, i)).or_default();
            }
        }

        let mut rows: Vec<(i64, usize)> = rows.into_iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.1));
        let mut out: Vec<Traced> = rows
            .into_iter()
            .take(if only.is_some() { usize::MAX } else { 160 })
            .filter_map(|(row, _)| {
                let (decision, slot, idx) = from_rowid(row);
                let (n, text) = self.passage(decision, slot, idx)?;
                let mut found = locate(quote, &text)?;
                (found.start, found.stop) = (units(&text, found.start), units(&text, found.stop));
                Some(Traced { card: self.card(decision)?.clone(), slot, idx, n, text, found })
            })
            .collect();
        if let Some(id) = only
            && !out.iter().any(|t| t.found.kind <= Match::Spelling)
        {
            out.extend(self.trace_across(quote, id));
        }
        out.sort_by(|a, b| {
            a.found
                .kind
                .cmp(&b.found.kind)
                .then(descending(a.found.score, b.found.score))
                .then_with(|| a.card.decided.cmp(&b.card.decided))
        });
        out.truncate(limit);
        out
    }
}

fn squeezed(name: &str) -> String {
    fold(&re!(r"[^\p{L}\p{M}]").replace_all(name, ""))
}

/// The Codes and the commonest Acts by their English names: "evidence act", "penal code 177", "corruption".
fn english_law(q: &str) -> String {
    let low = q.to_lowercase();
    if low.contains("constitution") {
        return "संविधान".into();
    }
    english_acts()
        .flat_map(|(names, title, _)| names.map(move |n| (n.trim_end_matches(" act"), title)))
        .filter(|(n, _)| low.contains(n))
        .max_by_key(|(n, _)| n.len())
        .map_or_else(|| q.to_owned(), |n| n.1.to_owned())
}

/// The Constitution's parts are articles, every other law's are sections.
pub fn unit_of(title: &str) -> &'static str {
    if is_constitution(title) { "धारा" } else { "दफा" }
}

/// Where the query's words are in a text, in bytes.
pub fn marks_in(text: &str, query: &[Term]) -> Vec<Mark> {
    let all: Vec<(String, Mark)> = tokens(text).map(|r| (stem(&clean(&text[r.clone()])), (r.start, r.end))).collect();
    let mut at: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, (s, _)) in all.iter().enumerate() {
        at.entry(s).or_default().push(i);
    }
    let mut marks: Vec<Mark> = Vec::new();
    for f in query.iter().flat_map(|t| &t.forms) {
        for &i in f.first().and_then(|w| at.get(w.as_str())).into_iter().flatten() {
            if f.iter().enumerate().all(|(k, w)| all.get(i + k).is_some_and(|t| t.0 == *w)) {
                marks.push((all[i].1.0, all[i + f.len() - 1].1.1));
            }
        }
    }
    marks.sort_by_key(|&(a, z)| (a, std::cmp::Reverse(z)));
    let mut end = 0;
    marks.retain(|&(a, z)| {
        let keep = a >= end;
        end = end.max(z);
        keep
    });
    marks
}

/// Cut a long paragraph to the part where the matches are.
pub fn clip(text: &str, marks: &[Mark]) -> (String, Vec<Mark>) {
    const SIZE: usize = 420;
    let mut at: Vec<usize> = text.char_indices().map(|c| c.0).collect(); // character -> byte
    let n = at.len();
    if n <= SIZE * 13 / 10 {
        return (text.to_owned(), marks.to_vec());
    }
    at.push(text.len());
    let char_of = |byte: usize| at.partition_point(|b| *b < byte);
    let starts: Vec<usize> = marks.iter().map(|m| char_of(m.0)).collect();
    let mut best = (0, 0);
    for &a in &starts {
        let here = starts.iter().filter(|x| (a..a + SIZE * 4 / 5).contains(x)).count();
        if here > best.0 {
            best = (here, a);
        }
    }
    let mut a = at[best.1.saturating_sub(70)];
    if a > 0 {
        a = text[a..].find(' ').map_or(0, |i| a + i + 1);
    }
    let mut z = at[(char_of(a) + SIZE).min(n)];
    if !text[z..].is_empty() && !text[z..].starts_with(' ') {
        z = text[..z].rfind(' ').filter(|z| *z > a).unwrap_or(z);
    }
    let lead = if a > 0 { "… " } else { "" };
    let out = format!("{lead}{}{}", &text[a..z], if z < text.len() { " …" } else { "" });
    (out, marks.iter().filter(|m| m.0 >= a && m.1 <= z).map(|m| (m.0 - a + lead.len(), m.1 - a + lead.len())).collect())
}
