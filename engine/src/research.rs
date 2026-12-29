//! Answers a question from the library.
//!
//! The order of work is fixed here, not left to a model: search, read, sort out what is still law, look for conflict, write.
//! A model helps with the reading and the writing, under rules that hold however weak it is:
//!
//! - it picks sentences and sections by number and the text is copied from the library, so it can't misquote;
//! - what matters is asked twice with the choices turned round, so an answer given out of habit cancels itself;
//! - every sentence it writes must cite a source, pass [`verify`] and then the checker. One that goes too far is written again, once, and struck if that doesn't mend it;
//! - it never supplies a citation. The numbers come from the library.
//!
//! With no model the reader gets the same excerpts and conflicts, without the prose.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use indexmap::IndexMap;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use crate::library::{Card, Citing, Filters, LawCard, Library, Repealed, Section, marks_in, unit_of};
use crate::limits;
use crate::model::{Model, numbers};
use crate::query::Term;
use crate::schema::Part;
use crate::text::{
    Mark, ascii_digits, fold, has_nepali, has_phrase, head, is_nepali, len, look, nepali_digits, padded, re, stem,
    terms, unit_marks, words,
};
use crate::treatment::{Treatment, sentences};
use crate::{Problem, cores, each};

/// Which way a passage points on the question. A rule matters but takes no side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stance {
    Yes,
    No,
    Rule,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Excerpt {
    pub n: usize,
    pub card: Card,
    pub slot: Part,
    pub idx: usize,
    pub pin: Option<i64>,
    pub text: String,
    pub marks: Vec<Mark>,
    pub stance: Stance,
    /// How many of the other results cite this judgment.
    pub leading: i64,
    /// The later judgment that overruled or disagreed with it.
    pub bad: Option<Citing>,
    #[serde(default)]
    pub old: Option<Old>,
}
/// The law a judgment applied, if that law has since gone.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Old {
    pub title: String,
    pub year: Option<i64>,
    /// Set when the Act still stands and only this section was taken out.
    pub no: Option<String>,
    pub by: Option<Repealed>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Statute {
    pub n: usize,
    pub law: i64,
    pub title: String,
    pub year: Option<i64>,
    #[serde(default)]
    pub chapter: String,
    pub no: String,
    pub heading: String,
    pub text: String,
    pub repealed: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conflict {
    /// overruled, disagreed, opposed or repealed
    pub kind: String,
    /// Excerpt or statute number.
    pub a: usize,
    /// The ones on the other side.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Citing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// Excerpts: 1, 2, 3. Statutes: 101, 102.
    pub cites: Vec<usize>,
    /// Rests only on judgments under a law since replaced.
    #[serde(default)]
    pub old: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Uncited,
    Number,
    Quote,
    OffTopic,
    Unsupported,
    Citation,
    /// A section in force says otherwise.
    Overtaken,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Struck {
    #[serde(flatten)]
    pub line: Line,
    pub why: Why,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Used {
    pub name: String,
    pub calls: usize,
    pub flipped: usize,
    pub problem: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Answer {
    pub question: String,
    /// The question as searched, after any follow-up was filled in.
    pub asked: String,
    pub lines: Vec<Line>,
    pub struck: Vec<Struck>,
    pub excerpts: Vec<Excerpt>,
    pub statutes: Vec<Statute>,
    pub conflicts: Vec<Conflict>,
    pub model: Option<Used>,
    pub searched: usize,
    /// There are lines, but they leave the question itself open.
    #[serde(default)]
    pub indirect: bool,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Step {
    pub step: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<usize>,
}
const fn step(step: &'static str) -> Step {
    Step { step, done: None, of: None }
}

const READ: usize = 22;
const KEEP: usize = 10;
const STATUTE: usize = 100;
/// The longest section read whole. One in seventy is longer.
const WHOLE: usize = 3000;

struct Session<'a> {
    lib: &'a Library,
    model: Option<&'a dyn Model>,
    stop: &'a AtomicBool,
    calls: AtomicUsize,
    flipped: AtomicUsize,
    /// Once the model fails it isn't asked again: the search results stand on their own.
    problem: OnceLock<&'static str>,
}

impl Session<'_> {
    /// An empty reply when there's no model, or it has failed. The only error is being stopped.
    fn ask(&self, system: &str, prompt: &str, tokens: u32) -> Result<String, Problem> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(Problem("stopped"));
        }
        let Some(model) = self.model.filter(|_| self.problem.get().is_none()) else { return Ok(String::new()) };
        self.calls.fetch_add(1, Ordering::Relaxed);
        match model.ask(system, prompt, tokens, self.stop) {
            Err(Problem("stopped")) => Err(Problem("stopped")),
            Err(p) => {
                let _ = self.problem.set(p.0);
                Ok(String::new())
            }
            Ok(reply) => Ok(reply),
        }
    }
    fn works(&self) -> bool {
        self.model.is_some() && self.problem.get().is_none()
    }
    /// Does the work on as many threads as the model can answer, and keeps the order.
    fn each<T: Sync, R: Send>(
        &self,
        items: &[T],
        work: impl Fn(&T) -> Result<R, Problem> + Sync,
    ) -> Result<Vec<R>, Problem> {
        each(items, self.model.map_or_else(cores, Model::parallel), work).into_iter().collect()
    }
}

/// `before`: the questions already asked in this thread, for follow-ups.
pub fn research(
    lib: &Library,
    question: &str,
    model: Option<&dyn Model>,
    tell: &(dyn Fn(Step) + Sync),
    before: &[String],
    stop: &AtomicBool,
) -> Result<Answer, Problem> {
    let s = Session {
        lib,
        model,
        stop,
        calls: AtomicUsize::new(0),
        flipped: AtomicUsize::new(0),
        problem: OnceLock::new(),
    };

    tell(step("search"));
    let asked = plain(standalone(&s, question, before)?);
    let phrases = expand(&s, &asked)?;
    let found = gather(lib, &asked, &phrases);

    let reading = &found[..found.len().min(READ)];
    let of = Some(reading.len());
    tell(Step { step: "read", done: Some(0), of });
    let query = Weighed::new(lib, &asked, &phrases);
    let done = AtomicUsize::new(0);
    let (read, statutes) = std::thread::scope(|t| {
        let laws = t.spawn(|| statutes(&s, &asked, &phrases, &query, &found));
        let read = s.each(reading, |f| {
            let e = read_one(&s, &asked, &query, f);
            tell(Step { step: "read", done: Some(done.fetch_add(1, Ordering::Relaxed) + 1), of });
            e
        });
        (read, laws.join().unwrap_or(Err(Problem("other"))))
    });
    let (read, statutes) = (read?, statutes?);
    let excerpts = select(lib, read.into_iter().flatten().collect());

    tell(step("check"));
    let conflicts = find_conflicts(&s, &asked, &excerpts, &statutes)?;

    if s.works() && excerpts.len() + statutes.len() > 0 {
        tell(step("write"));
    }
    let (lines, struck) = write(&s, &asked, &query, &excerpts, &statutes)?;
    let indirect = !lines.is_empty() && !settles(&s, &asked, &lines)?;
    let model = model.map(|m| Used {
        name: m.name().to_owned(),
        calls: s.calls.into_inner(),
        flipped: s.flipped.into_inner(),
        problem: s.problem.get().map(|p| (*p).to_owned()),
    });
    Ok(Answer {
        question: question.to_owned(),
        asked,
        lines,
        struck,
        excerpts,
        statutes,
        conflicts,
        model,
        searched: lib.len(),
        indirect,
    })
}

// --- searching ---

/// "र छोरीको हकमा?" means nothing alone. Fill it in from the question before.
fn standalone(s: &Session, question: &str, before: &[String]) -> Result<String, Problem> {
    let Some(last) = before.last() else { return Ok(question.to_owned()) };
    let earlier: String = before[before.len().saturating_sub(3)..].iter().map(|q| format!("- {q}\n")).collect();
    let reply = s.ask(
        "You rewrite follow-up questions so they can be understood alone. Reply with the question only, in the language it was asked in.",
        &format!("Earlier questions:\n{earlier}\nFollow-up: {question}\n\nRewrite the follow-up as one complete question."), 200,
    )?;
    let line = reply.lines().next().unwrap_or("").trim();
    if !line.is_empty() && len(line) < 400 && !terms(line).is_empty() {
        return Ok(line.to_owned());
    }
    // without a model: a short follow-up borrows the last question's words
    Ok(if s.lib.query(question).len() < 3 { format!("{question} {last}") } else { question.to_owned() })
}

/// जारी is "issued" nearly everywhere, but asked about as an offence it is the old Code's word for adultery.
fn plain(question: String) -> String {
    if re!(r"^\s*जारी\s*(?:गर|मा\s|को\s*(?:मुद्दा|कसूर|कसुर|सजाय|हदम्याद))|जारी\s*मुद्दा").is_match(&question)
    {
        format!("{question} (जारी: अर्काकी स्वास्नीसँग करणी गर्ने कसूर)")
    } else {
        question
    }
}

/// Terms of art that don't translate word for word, or mean something else outside a court.
const GLOSSARY: [(&str, &str); 24] = [
    ("राजिनामा", "sale deed"),
    ("बकसपत्र", "gift deed"),
    ("मोही", "tenant farmer"),
    ("अंश", "share of the family property"),
    ("सगोल", "undivided family"),
    ("हदम्याद", "limitation period"),
    ("बदर", "set aside"),
    ("अपुताली", "succession"),
    ("जाहेरी", "complaint to the police"),
    ("साबिती", "confession"),
    ("अन्यत्र", "alibi"),
    ("बिगो", "amount in dispute"),
    ("कपाली तमसुक", "unsecured loan deed"),
    ("दृष्टिबन्धक", "mortgage without possession"),
    ("भोगबन्धक", "mortgage with possession"),
    ("फिराद", "plaint"),
    ("प्रतिउत्तर", "statement of defence"),
    ("पेवा", "pewa, a wife's own property"),
    ("बैनाबट्टा", "agreement to sell, with a deposit"),
    ("थुनछेक", "bail and detention pending trial"),
    ("पुनरावलोकन", "review"),
    ("धरौटी", "bail"),
    ("मुचुल्का", "recorded memorandum"),
    ("कर्तव्य ज्यान", "homicide"),
];

fn expand(s: &Session, question: &str) -> Result<Vec<String>, Problem> {
    let low = question.to_lowercase();
    let notes: Vec<String> = GLOSSARY
        .iter()
        .filter(|(_, en)| words(en).any(|w| len(w) > 4 && low.contains(w)))
        .map(|(ne, en)| format!("{en} = {ne}"))
        .collect();
    let notes = if notes.is_empty() { String::new() } else { format!("\nTerms: {}", notes.join("; ")) };
    let reply = s.ask(
        "You help search judgments of the Supreme Court of Nepal, which are written in Nepali.",
        &format!("Question: {question}{notes}\n\nWrite 4 short search phrases in Nepali (Devanagari), one per line, 2 to 6 words each, using the words Nepali judges would use for this issue. No case names, no numbers, no commentary."), 250,
    )?;
    let usable =
        |l: &String| has_nepali(l) && !re!(r"विरुद्ध|विरूद्ध|नि\.\s*नं").is_match(l) && (1..=9).contains(&terms(l).len());
    Ok(reply
        .lines()
        .map(|l| re!("^[\\s\\-*•0-9०-९.)(\"“]+|[\"”)]+$").replace_all(l, "").trim().to_owned())
        .filter(usable)
        .take(4)
        .collect())
}

#[derive(Clone)]
struct Found {
    id: i64,
    slot: Part,
    idx: usize,
    score: f64,
    leading: i64,
}

fn gather(lib: &Library, question: &str, phrases: &[String]) -> Vec<Found> {
    let mut out: IndexMap<(i64, &str, usize), Found> = IndexMap::new();
    for (r, q) in std::iter::once(question).chain(phrases.iter().map(String::as_str)).enumerate() {
        let hits = lib.search(q, &Filters::default(), 0, if r == 0 { 24 } else { 12 }).hits;
        for (rank, h) in hits.into_iter().enumerate() {
            for p in h.passages {
                let score = if r == 0 { 1.0 } else { 0.75 } / (12 + rank) as f64;
                out.entry((h.card.id, p.slot.name(), p.idx))
                    .or_insert(Found { id: h.card.id, slot: p.slot, idx: p.idx, score: 0.0, leading: 0 })
                    .score += score;
            }
        }
    }

    // The judgment everyone else cites on the point belongs near the top even if its own words differ.
    let mut ids: Vec<i64> = out.values().map(|f| f.id).collect();
    ids.sort_unstable();
    ids.dedup();
    let best = out.values().map(|f| f.score).fold(0.0, f64::max);
    let query: Vec<Term> =
        std::iter::once(question).chain(phrases.iter().map(String::as_str)).flat_map(|q| lib.query(q)).collect();
    for (id, n) in lib.cited_among(&ids).into_iter().filter(|v| v.1 > 1) {
        let mut have = false;
        for f in out.values_mut().filter(|f| f.id == id) {
            have = true;
            f.leading = n;
            f.score *= 1.0 + 0.2 * n as f64;
        }
        if have {
            continue;
        }
        if let Some((slot, idx)) = lib.closest(id, &query) {
            out.insert(
                (id, slot.name(), idx),
                Found { id, slot, idx, score: best * 0.5 * (n as f64 / 4.0).min(1.0), leading: n },
            );
        }
    }
    // and the bench that ended a line of cases has to be read with them
    for (id, slot, idx) in lib.overruling(&ids) {
        out.entry((id, slot.name(), idx)).or_insert(Found { id, slot, idx, score: 0.0, leading: 0 }).score += best;
    }
    let mut out: Vec<Found> = out.into_values().filter(|f| f.slot != Part::Facts).collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut noted = HashSet::new();
    out.retain(|f| f.slot != Part::Note || noted.insert(f.id)); // read_one reads the rest of its headnotes with it
    out
}

// --- statutes ---

type Place = (LawCard, Section);

fn law_name(title: &str, year: Option<i64>) -> String {
    year.map_or_else(|| title.to_owned(), |y| format!("{title}, {y}"))
}

/// The sections in force that decide the question.
fn statutes(
    s: &Session,
    question: &str,
    phrases: &[String],
    query: &Weighed,
    found: &[Found],
) -> Result<Vec<Statute>, Problem> {
    // those that share its words, and those the judgments found apply
    let mut seen: IndexMap<(i64, String), (f64, bool)> = IndexMap::new();
    let mut ids: Vec<i64> = vec![];
    for f in found {
        if ids.len() < READ && !ids.contains(&f.id) {
            ids.push(f.id);
        }
    }
    for (x, worth) in s.lib.applied_by(&ids) {
        seen.insert((x.law.id, x.no), (worth / 30.0, true));
    }
    for (r, q) in std::iter::once(question).chain(phrases.iter().map(String::as_str)).enumerate() {
        for (i, x) in s.lib.sections(q, 6).into_iter().enumerate() {
            let e = seen.entry((x.law.id, x.no)).or_default();
            e.0 += if r > 0 { 0.6 } else { 1.0 } / (3 + i) as f64;
            e.1 |= x.share >= 0.75 && r == 0;
        }
    }
    let mut seen: Vec<_> = seen.into_iter().collect();
    seen.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    let hits: Vec<(Place, bool)> = seen
        .into_iter()
        .take(10)
        .filter_map(|((law, no), (_, sure))| Some(((s.lib.law_card(law)?, s.lib.section(law, &no)?), sure)))
        .collect();
    let live = |p: &Place| p.0.repealed.is_none() && p.1.text.contains(char::is_alphabetic);

    let mut kept: Vec<Place> = vec![];
    if s.works() {
        let mut places: Vec<Place> = by_contents(s, question, phrases, query, &hits)?;
        places.extend(hits.iter().map(|h| h.0.clone()));
        // "kati din bhitra" is asked too, and there the phrases are the only Nepali
        let timed =
            |q: &str| re!(r"(?i)म्याद|कहिले\s?सम्म|भित्र|limitation|time limit|deadline|how long|within").is_match(q);
        if timed(question) || !has_nepali(question) && phrases.iter().any(|q| timed(q)) {
            // each chapter has its own limitation, and it is easy to pass over
            let mut chapters: IndexMap<(i64, String), (usize, LawCard)> = IndexMap::new();
            for (law, x) in places.iter().filter(|p| live(p)) {
                chapters.entry((law.id, x.chapter.clone())).or_insert((0, law.clone())).0 += 1;
            }
            let mut chapters: Vec<_> = chapters.into_iter().collect();
            chapters.sort_by_key(|c| std::cmp::Reverse(c.1.0));
            let limits: Vec<Place> = chapters
                .into_iter()
                .flat_map(|((id, chapter), (_, law))| {
                    s.lib
                        .sections_of(id)
                        .into_iter()
                        .filter(|x| x.chapter == chapter && x.title.contains("हदम्याद"))
                        .map(|x| (law.clone(), x))
                        .collect::<Vec<_>>()
                })
                .take(6)
                .collect();
            places.splice(0..0, limits);
        }
        let mut told = HashSet::new();
        places.retain(|p| live(p) && told.insert((p.0.id, p.1.no.clone())));
        places.truncate(16);
        // Asked about the provision as a whole, a model goes by its heading and passes over the one sub-section that matters.
        let judged = |places: &[Place]| {
            s.each(places, |p| {
            let reply = s.ask("You read statutes for a Nepali lawyer. Reply in the exact format asked for.",
                &format!("Question: {question}\n\nProvision: {}\n\nA rule often sits in one sub-section of a provision that is mostly about something else, so look at each sub-section by itself. Reply with one line:\n\
                    RULE and the numbers of the sub-sections = they answer the question or part of it, say who may, where, how long, how much or when not, or give the very power, right or remedy it asks about\n\
                    TERMS = nothing here answers it, but it defines a word or a class of people the answer turns on\n\
                    NONE = no part of it bears on what was asked\n\nExample reply: RULE 2 5", worded(s.lib, p, query)), 24)?;
            Ok(["RULE", "TERMS"].iter().position(|w| says(&reply, w)))
        })
        };
        let governs = judged(&places)?;
        // "राजस्व न्यायाधिकरण ऐन, २०३१ बमोजिम पुनरावेदन दिन सक्नेछ": the time limit is in the Act it names
        let mut next: Vec<LawCard> = vec![];
        for (p, _) in places.iter().zip(&governs).filter(|(_, g)| **g == Some(0)) {
            for (law, _) in s.lib.laws_named(&p.1.text, None) {
                if law.repealed.is_none() && !next.iter().chain(places.iter().map(|p| &p.0)).any(|l| l.id == law.id) {
                    next.push(law);
                }
            }
        }
        let next: Vec<Place> = next
            .into_iter()
            .take(2)
            .flat_map(|law| {
                let mut there: Vec<(f64, Section)> = s
                    .lib
                    .sections_of(law.id)
                    .into_iter()
                    .map(|x| (query.weigh(&format!("{} {}", x.title, x.text)), x))
                    .filter(|x| x.0 > 0.0)
                    .collect();
                there.sort_by(|a, b| b.0.total_cmp(&a.0));
                there.into_iter().take(3).map(move |x| (law.clone(), x.1)).collect::<Vec<_>>()
            })
            .collect();
        let more = judged(&next)?;
        let mut read: Vec<(Place, Option<usize>)> = places
            .into_iter()
            .zip(governs)
            .chain(next.into_iter().zip(more).filter(|p| p.1 == Some(0)))
            .filter(|p| p.1.is_some())
            .collect();
        read.sort_by_key(|p| p.1);
        let rule = read.iter().filter(|p| p.1 == Some(0)).count();
        read.truncate(rule + 2);
        kept = read.into_iter().map(|p| p.0).collect();
    }
    if !s.works() {
        kept = hits.into_iter().filter(|h| h.1 && live(&h.0)).map(|h| h.0).collect();
    }
    Ok(kept
        .into_iter()
        .take(6)
        .enumerate()
        .map(|(i, (law, x))| Statute {
            n: STATUTE + 1 + i,
            law: law.id,
            title: law.title,
            year: law.year,
            chapter: x.chapter,
            no: x.no,
            heading: x.title,
            text: x.text,
            repealed: law.repealed.map(|r| law_name(&r.title, r.year)),
        })
        .collect())
}

/// Finds sections the way a lawyer does with the book open: which law, which chapter, which heading.
/// Words can't do it alone. The section that says how long you have to sue is called "हदम्याद" and names only "this chapter".
fn by_contents(
    s: &Session,
    question: &str,
    phrases: &[String],
    query: &Weighed,
    hits: &[(Place, bool)],
) -> Result<Vec<Place>, Problem> {
    const ALWAYS: [&str; 9] = [
        "मुलुकी देवानी संहिता",
        "मुलुकी देवानी कार्यविधि संहिता",
        "मुलुकी अपराध संहिता",
        "मुलुकी फौजदारी कार्यविधि संहिता",
        "फौजदारी कसूर (सजाय निर्धारण तथा कार्यान्वयन) ऐन",
        "नेपालको संविधान",
        "प्रमाण ऐन",
        "न्याय प्रशासन ऐन",
        "निजामती सेवा ऐन",
    ];
    let mut laws: Vec<LawCard> = s.lib.law_list("", false).into_iter().filter(|l| l.repealed.is_none()).collect();
    // the Act on the very subject may never repeat its title in a section
    let asked: HashSet<String> = std::iter::once(question)
        .chain(phrases.iter().map(String::as_str))
        .flat_map(|q| s.lib.query(q))
        .flat_map(|t| t.forms)
        .flatten()
        .collect();
    let titled = laws
        .iter()
        .filter(|l| {
            let title: Vec<(bool, f64)> = terms(&l.title)
                .iter()
                .filter(|w| !matches!(w.as_str(), "ऐन" | "सम्बन्धी"))
                .map(|w| (asked.contains(w), s.lib.rarity(w).min(8.0)))
                .collect();
            title.iter().filter(|w| w.0).map(|w| w.1).sum::<f64>() > title.iter().map(|w| w.1).sum::<f64>() / 2.0
        })
        .map(|l| l.id);
    let near: Vec<i64> = titled
        .chain(hits.iter().map(|h| h.0.0.id))
        .chain(s.lib.sections(question, 30).into_iter().map(|h| h.law.id))
        .chain(phrases.iter().flat_map(|q| s.lib.sections(q, 12)).map(|h| h.law.id))
        .collect();
    laws.retain(|l| ALWAYS.contains(&l.title.as_str()) || near.contains(&l.id));
    laws.sort_by_key(|l| {
        if ALWAYS.contains(&l.title.as_str()) { 0 } else { 1 + near.iter().position(|n| *n == l.id).unwrap_or(0) }
    });
    laws.truncate(40);

    let asked = if has_nepali(question) { question.to_owned() } else { format!("{question} ({})", phrases.join("; ")) };
    let question = asked.as_str();
    let names: Vec<String> = laws.iter().map(|l| law_name(&l.title, l.year)).collect();
    let mut picked = choose(s, question, "of these laws", &names, 4)?;
    // the laws the judgments themselves applied are opened whatever the model says
    let applied: Vec<usize> = hits
        .iter()
        .filter(|h| h.1)
        .filter_map(|h| laws.iter().position(|l| l.id == h.0.0.id))
        .filter(|i| !picked.contains(i))
        .collect();
    for i in applied {
        if picked.len() < 6 && !picked.contains(&i) {
            picked.push(i);
        }
    }
    // and most everyday law is in the two codes, whether it thinks of them or not
    for code in ["मुलुकी देवानी संहिता", "मुलुकी अपराध संहिता"]
    {
        if let Some(i) = laws.iter().position(|l| l.title == code)
            && picked.len() < 6
            && !picked.contains(&i)
        {
            picked.push(i);
        }
    }
    let books: Vec<(&LawCard, Vec<Section>)> =
        picked.into_iter().map(|i| (&laws[i], s.lib.sections_of(laws[i].id))).collect();

    // A short Act is read through its headings. In a long one the chapter is picked first.
    let mut chapters: Vec<(usize, &str, bool)> = vec![];
    for (b, (_, sections)) in books.iter().enumerate() {
        for x in sections {
            if !chapters.iter().any(|c| c.0 == b && c.1 == x.chapter) {
                chapters.push((b, &x.chapter, sections.len() > 60));
            }
        }
    }
    let long: Vec<(usize, &str)> = chapters.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect();
    let names: Vec<String> = long
        .iter()
        .map(|(b, c)| {
            format!("{}: {}", books[*b].0.title, re!(r"^\S*परिच्छेद\S*\s*[०-९0-9]*\s*[:–-]?\s*").replace(c, ""))
        })
        .collect();
    let picked: Vec<(usize, &str)> = choose(s, question, "chapters", &names, 6)?.into_iter().map(|i| long[i]).collect();
    let open = |b: usize, x: &Section| books[b].1.len() <= 60 || picked.contains(&(b, x.chapter.as_str()));
    let mut headings: Vec<(usize, &Section)> = books
        .iter()
        .enumerate()
        .flat_map(|(b, (_, list))| list.iter().map(move |x| (b, x)))
        .filter(|(b, x)| open(*b, x))
        .take(260)
        .collect();
    // Sections go by their own numbers: given a list numbered from 1, a model answers with the section's number anyway.
    let mut list = String::new();
    for (i, (b, x)) in headings.iter().enumerate() {
        let letter = char::from(b'A' + *b as u8);
        if i == 0 || headings[i - 1].0 != *b {
            list.push_str(&format!("{letter} = {}\n", books[*b].0.title));
        }
        list.push_str(&format!("{letter}{} {}\n", x.no, x.title));
    }
    let reply = if headings.is_empty() {
        String::new()
    } else {
        s.ask(
        "You pick provisions for a Nepali lawyer. Answer with section numbers only.",
        &format!("Question: {question}\n\n{list}\nWhich sections would a lawyer open to answer this: the rule itself, who and what it covers, its exceptions, the penalty, the time limit? Reply with 3 to 12 of them as written above, like A12 B7, the most important first, or NONE."), 120,
    )?
    };
    let mut out: Vec<usize> = vec![];
    for c in re!(r"([A-F])\s?([0-9]+\s?[क-ह]*[0-9]*)").captures_iter(&ascii_digits(&reply)) {
        let (b, no) = (usize::from(c[1].as_bytes()[0] - b'A'), c[2].replace(' ', ""));
        if let Some(i) = headings.iter().position(|(k, x)| *k == b && ascii_digits(&x.no) == no)
            && !out.contains(&i)
            && out.len() < 12
        {
            out.push(i);
        }
    }

    // a rule can sit in an explanation under a heading that gives no sign of it, or in a chapter that wasn't opened
    let shut = headings.len();
    headings.extend(
        books
            .iter()
            .enumerate()
            .flat_map(|(b, (_, list))| list.iter().map(move |x| (b, x)))
            .filter(|(b, x)| !open(*b, x)),
    );
    let mut near: Vec<(usize, f64)> = headings
        .iter()
        .enumerate()
        .map(|(i, (_, x))| (i, query.weigh(&x.text)))
        .filter(|n| n.1 > if n.0 < shut { 0.2 } else { 0.35 } && !out.contains(&n.0))
        .collect();
    near.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.extend(near.into_iter().take(4).map(|n| n.0));
    Ok(out.into_iter().map(|i| (books[headings[i].0].0.clone(), headings[i].1.clone())).collect())
}

/// The rows a model picks out of a list, likeliest first.
fn choose(s: &Session, question: &str, what: &str, rows: &[String], most: usize) -> Result<Vec<usize>, Problem> {
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let list: String = rows.iter().enumerate().map(|(i, r)| format!("({}) {r}\n", i + 1)).collect();
    let reply = s.ask(
        "You pick provisions for a Nepali lawyer. Answer with numbers only.",
        &format!("Question: {question}\n\n{list}\nWhich {what} could hold the rule that answers the question, its conditions, exceptions, penalty or time limit? List every one a careful lawyer would check, at most {most}, by the number in brackets, the likeliest first. Reply 0 if there is none."), 80,
    )?;
    let mut seen = HashSet::new();
    Ok(numbers(&reply)
        .into_iter()
        .filter(|n| (1..=rows.len()).contains(n) && seen.insert(*n))
        .map(|n| n - 1)
        .take(most)
        .collect())
}

/// A section as the model reads it. "यस परिच्छेद" means nothing without the chapter's name, nor "दफा २२०" without that section's.
fn worded(lib: &Library, (law, x): &Place, query: &Weighed) -> String {
    let unit = unit_of(&law.title);
    let mut named: Vec<String> = vec![];
    for c in re!(r"(\S*)\s*दफा\s*([०-९0-9]+[क-ह]?\.?(?:(?:\s*,\s*|\s*(?:र|वा|तथा)\s*(?:दफा\s*)?)[०-९0-9]+[क-ह]?\.?)*)")
        .captures_iter(&x.text)
    {
        if c[1].ends_with("को") {
            continue;
        } // another law's
        for m in re!(r"[0-9]+[क-ह]?").find_iter(&ascii_digits(&c[2])) {
            if m.as_str() == x.no || named.len() > 11 {
                continue;
            }
            let Some(other) = lib.section(law.id, m.as_str()).filter(|o| !o.title.is_empty()) else { continue };
            // "दफा ३६ को उपदफा (२) मा तोकिएको म्याद": the period itself has to be on the page
            let sub =
                Regex::new(&format!(r"दफा\s*{}\.?\s*को\s*उपदफा\s*(\([०-९0-9]+[क-ह]?\))", nepali_digits(m.as_str())))
                    .unwrap();
            let part = sub.captures(&x.text).and_then(|c| {
                other.text.split('\n').find(|l| l.starts_with(&c[1])).filter(|l| len(l) <= 500).map(str::to_owned)
            });
            // "दफा ४३ देखि ४७ अन्तर्गतको कसूरमा बाहेक": which offences those are isn't always in their headings
            let part = part.or_else(|| x.title.contains("हदम्याद").then(|| head(&other.text, 240).to_owned()));
            let line =
                format!("{unit} {}: {}{}", other.no, other.title, part.map(|p| format!(" {p}")).unwrap_or_default());
            if !named.contains(&line) {
                named.push(line);
            }
        }
    }
    let named = if named.is_empty() { String::new() } else { format!("\n({})", named.join("; ")) };
    format!(
        "{}, {}, {unit} {}: {}\n{}{named}",
        law_name(&law.title, law.year),
        x.chapter,
        x.no,
        x.title,
        fit(&x.text, query, WHOLE)
    )
}

/// The whole of a text that isn't too long. Of a longer one, its opening and the parts nearest the question, in order.
fn fit(text: &str, query: &Weighed, most: usize) -> String {
    if len(text) <= most {
        return text.to_owned();
    }
    // a sub-section and its (क), (ख), (ग) stay together
    let mut parts: Vec<&str> = vec![];
    let mut from = 0;
    for m in re!(r"\n\([०-९]+[क-ह]?\)").find_iter(text) {
        parts.push(&text[from..=m.start()]);
        from = m.start() + 1;
    }
    parts.push(&text[from..]);
    let mut order: Vec<usize> = (1..parts.len()).collect();
    order.sort_by(|a, b| query.weigh(parts[*b]).total_cmp(&query.weigh(parts[*a])));
    let mut keep = vec![0];
    let mut room = most.saturating_sub(len(parts[0]));
    for i in order {
        if len(parts[i]) < room {
            room -= len(parts[i]);
            keep.push(i);
        }
    }
    keep.sort_unstable();
    let mut out = String::new();
    for (k, i) in keep.iter().enumerate() {
        if k > 0 && keep[k - 1] + 1 != *i {
            out.push_str("…\n");
        }
        out.push_str(head(parts[*i], most));
    }
    out
}

// --- reading ---

/// The question's terms, and at a lower rate the model's phrases, each with what finding it is worth.
struct Weighed {
    terms: Vec<Term>,
    worth: Vec<f64>,
}
impl Weighed {
    fn new(lib: &Library, question: &str, phrases: &[String]) -> Self {
        let mut terms = lib.query(question);
        terms.extend(phrases.iter().flat_map(|q| lib.query(q)).map(|t| Term { weight: t.weight * 0.3, ..t }));
        let worth = terms.iter().map(|t| t.weight * lib.term_rarity(t).min(6.0)).collect();
        Self { terms, worth }
    }
    fn weigh(&self, s: &str) -> f64 {
        let have = padded(words(s).map(stem));
        let hit: f64 = self
            .terms
            .iter()
            .zip(&self.worth)
            .filter(|(t, _)| t.forms.iter().any(|f| has_phrase(&have, f)))
            .map(|(_, w)| w)
            .sum();
        let all: f64 = self.worth.iter().sum();
        let argued = re!(r"जिकिर|बहस\s*(?:गर्नु|जिकिर)|दा[बव]ी\s*लिए|निवेदन\s*(?:जिकिर|माग)|लिखित\s*जवाफ|पुनरावेदन\s*(?:पत्र|जिकिर)|भन्ने\s*(?:समेत|व्यहोरा)").is_match(s);
        if all == 0.0 { 0.0 } else { hit / all * if argued { 0.4 } else { 1.0 } }
    }
}

fn read_one(s: &Session, question: &str, query: &Weighed, f: &Found) -> Result<Option<(Excerpt, f64)>, Problem> {
    let lib = s.lib;
    let Some(card) = lib.card(f.id) else { return Ok(None) };
    // The headnote whose words match is often about that case's own facts, and the rule is in the one after it: they are read together.
    let mut texts: Vec<(usize, _, String)> = if f.slot == Part::Note {
        (0..).map_while(|i| lib.passage(f.id, f.slot, i).map(|(pin, t)| (i, pin, t))).collect()
    } else {
        lib.passage(f.id, f.slot, f.idx).map(|(pin, t)| (f.idx, pin, t)).into_iter().collect()
    };
    texts.sort_by(|a, b| (b.0 == f.idx).cmp(&(a.0 == f.idx)).then(query.weigh(&b.2).total_cmp(&query.weigh(&a.2))));
    let mut spans: Vec<(usize, Mark)> = vec![];
    for (t, (_, _, whole)) in texts.iter().enumerate() {
        let more: Vec<_> = sentences(whole)
            .into_iter()
            .filter(|&(a, z)| words(&whole[a..z]).nth(4).is_some())
            .map(|m| (t, m))
            .collect();
        if t == 0 || spans.len() + more.len() <= 14 {
            spans.extend(more);
        }
    }
    if spans.is_empty() {
        return Ok(None);
    }
    let said: Vec<&str> = spans.iter().map(|&(t, (a, z))| texts[t].2[a..z].trim()).collect();
    let Some((stance, picked)) = judge(s, question, &said)? else { return Ok(None) };

    // the excerpt comes from one text, the one the model put first
    let from = picked.first().map_or(spans[0].0, |&i| spans[i].0);
    let first = spans.iter().position(|x| x.0 == from).unwrap_or(0);
    let picked: Vec<usize> = picked.into_iter().filter(|&i| spans[i].0 == from).map(|i| i - first).collect();
    let spans: Vec<Mark> = spans.iter().filter(|x| x.0 == from).map(|x| x.1).collect();
    let (idx, pin, whole) = texts.swap_remove(from);
    let scores: Vec<f64> = spans.iter().map(|&(a, z)| query.weigh(whole[a..z].trim())).collect();
    let best_of = |list: &mut dyn Iterator<Item = usize>| list.reduce(|a, b| if scores[b] > scores[a] { b } else { a });
    let length = |lo: usize, hi: usize| len(&whole[spans[lo].0..spans[hi].1]);
    let (mut lo, mut hi, centre);
    if let Some(&first) = picked.first() {
        // One run of text, from the sentence the model put first out to the others it named. What lies between them belongs to the thought.
        (lo, hi, centre) = (first, first, best_of(&mut picked.iter().copied()).unwrap_or(first));
        for &i in &picked[1..] {
            let (a, z) = (lo.min(i), hi.max(i));
            if z - a < 6 && length(a, z) <= 1100 {
                (lo, hi) = (a, z);
            }
        }
    } else {
        let Some(top) = best_of(&mut (0..spans.len())).filter(|i| scores[*i] >= 0.12) else { return Ok(None) };
        (lo, hi, centre) = (top, top, top);
        if f.slot == Part::Note {
            while hi + 1 < spans.len() && hi < 2 {
                hi += 1;
            }
            while lo > 0 && hi - lo < 2 {
                lo -= 1;
            }
        }
    }
    // the condition or the holding is often in the sentence next door
    if hi + 1 < spans.len() && length(lo, hi + 1) <= 900 {
        hi += 1;
    }
    if lo > 0 && length(lo - 1, hi) <= 900 {
        lo -= 1;
    }
    let text = whole[spans[lo].0..spans[hi].1].trim().to_owned();
    let bench = match card.bench.as_deref() {
        Some("larger") => 1.35,
        Some("constitutional") => 1.3,
        Some("full") => 1.2,
        Some("special") => 1.1,
        _ => 1.0,
    };
    let old = replaced(lib, card, f.slot, idx, &whole);
    let weight = f.score
        * (0.25 + scores[centre])
        * if old.is_some() { 0.6 } else { 1.0 }
        * if stance == Stance::Rule { 1.0 } else { 1.25 }
        * if f.slot == Part::Note { 1.25 } else { 1.0 }
        * bench;
    let marks = unit_marks(&text, &marks_in(&text, &query.terms));
    let bad = lib.cited_by(f.id).into_iter().next().filter(|c| c.treatment.is_bad()); // worst first
    Ok(Some((
        Excerpt { n: 0, card: card.clone(), slot: f.slot, idx, pin, text, marks, stance, leading: f.leading, bad, old },
        weight,
    )))
}

fn of_constitution(o: &Old) -> bool {
    o.title.contains("संविधान")
}

fn gone(lib: &Library, law: &LawCard, no: &str) -> Option<Old> {
    let removed = || !no.is_empty() && lib.section(law.id, no).is_some_and(|x| !x.text.contains(char::is_alphabetic));
    (law.repealed.is_some() || removed()).then(|| Old {
        title: law.title.clone(),
        year: law.year,
        no: law.repealed.is_none().then(|| no.to_owned()),
        by: law.repealed.clone(),
    })
}

/// The law a passage rests on, if it has since been replaced. Goes by what the paragraph names, else by what the judgment
/// applies most, courts' own procedure aside.
fn replaced(lib: &Library, card: &Card, slot: Part, idx: usize, text: &str) -> Option<Old> {
    let all = lib.applies(card.id);
    // The Act can be alive and the section this judgment is about gone: the cheque offence left the Act of 2034, its limitation didn't.
    let lost = |law: &LawCard, no: &str| {
        gone(lib, law, no).or_else(|| {
            let used: Vec<Option<Old>> =
                all.iter().filter(|r| r.2.id == law.id && !r.3.is_empty()).map(|r| gone(lib, law, &r.3)).collect();
            (used.iter().flatten().count() * 2 >= used.len()).then(|| used.into_iter().flatten().next()).flatten()
        })
    };
    let here: Vec<Option<Old>> = if slot == Part::Note {
        lib.laws_named(text, Some(card)).iter().map(|(law, no)| lost(law, no)).collect()
    } else {
        all.iter().filter(|r| r.0 == idx as i64 && r.1 == slot.name()).map(|r| lost(&r.2, &r.3)).collect()
    };
    if !here.is_empty() {
        let old = here.iter().flatten().count();
        return if old * 2 >= here.len() { here.into_iter().flatten().next() } else { None };
    }
    let mut uses: IndexMap<i64, (usize, Option<Old>)> = IndexMap::new();
    for (_, part, law, no) in &all {
        if part == "separate" || re!("अदालती|न्याय प्रशासन|नियमावली|संविधान").is_match(&law.title)
        {
            continue;
        }
        let e = uses.entry(law.id).or_default();
        e.0 += 1;
        if law.repealed.is_some() {
            e.1 = gone(lib, law, no);
        }
    }
    uses.into_values().max_by_key(|u| u.0)?.1
}

type Reading = (Option<Stance>, Vec<usize>);

/// None: about something else, or not the court speaking. Otherwise which way it points, and the sentences that say so.
fn judge(s: &Session, question: &str, lines: &[&str]) -> Result<Option<(Stance, Vec<usize>)>, Problem> {
    let once = |order: &[usize]| -> Result<Option<Reading>, Problem> {
        let list = order
            .iter()
            .enumerate()
            .map(|(k, i)| format!("({}) {}", k + 1, head(lines[*i], 900)))
            .collect::<Vec<_>>()
            .join("\n");
        let reply = s.ask(
            "You sort passages from Nepali judgments. Answer with one line in the exact format asked for and nothing else.",
            &format!("Question: {question}\n\nPassage:\n{list}\n\nWhat does the court itself say here on the question? Reply with one word, then the numbers of the one to three sentences where the court says it.\n\
                YES = the court's words support answering yes\nNO = they support answering no\nRULE = they state a rule that matters but point neither way, or it isn't a yes-or-no question\n\
                PARTY = on this question it only reports what a party, lawyer, witness or lower court said\nEARLIER = on this question it only recounts an earlier case, without adopting it\nSKIP = it is about something else\n\nExample reply: RULE 2 3"), 24,
        )?;
        let Some(m) = re!(r"(?i)(?-u:\b)(?:YES|NO|RULE|PARTY|EARLIER|SKIP)(?-u:\b)").find(&reply) else {
            return Ok(None);
        };
        let stance = match m.as_str().to_uppercase().as_str() {
            "YES" => Some(Stance::Yes),
            "NO" => Some(Stance::No),
            "RULE" => Some(Stance::Rule),
            _ => None,
        };
        let picked = numbers(&reply[m.end()..])
            .into_iter()
            .take(3)
            .filter(|n| (1..=order.len()).contains(n))
            .map(|n| order[n - 1])
            .collect();
        Ok(Some((stance, picked)))
    };
    let mut order: Vec<usize> = (0..lines.len().min(24)).collect();
    let Some((stance, picked)) = once(&order)? else { return Ok(Some((Stance::Rule, vec![]))) };
    if stance == Some(Stance::Rule) {
        return Ok(Some((Stance::Rule, picked)));
    }
    if stance.is_none() {
        return Ok(None);
    }
    order.reverse();
    if let Some((again, others)) = once(&order)?
        && again != stance
    {
        s.flipped.fetch_add(1, Ordering::Relaxed);
        if again.is_none() {
            return Ok(None);
        }
        return Ok(Some((Stance::Rule, picked.into_iter().filter(|i| others.contains(i)).collect())));
    }
    Ok(stance.map(|x| (x, picked)))
}

fn select(lib: &Library, mut found: Vec<(Excerpt, f64)>) -> Vec<Excerpt> {
    let value = |(e, weight): &(Excerpt, f64)| {
        weight * if e.slot == Part::Separate { 0.6 } else { 1.0 } * (1.0 + 0.15 * e.leading as f64)
    };
    found.sort_by(|a, b| value(b).total_cmp(&value(a)));
    let mut out: Vec<Excerpt> = Vec::new();
    for (e, _) in found {
        if out.len() >= KEEP || out.iter().filter(|o| o.card.id == e.card.id).count() >= 2 {
            continue;
        }
        // A headnote is usually lifted from a paragraph. One of them is enough, and better the one with a number to cite.
        let twin = out.iter_mut().find(|o| {
            o.card.id == e.card.id && ((o.pin.is_some() && o.pin == e.pin) || likeness(lib, &o.text, &e.text) > 0.6)
        });
        match twin {
            Some(t) => {
                if t.pin.is_none() && e.pin.is_some() {
                    *t = e;
                }
            }
            None => out.push(e),
        }
    }
    // two passages from one judgment are read together
    let order: Vec<i64> = out.iter().map(|e| e.card.id).collect();
    out.sort_by_key(|e| order.iter().position(|id| *id == e.card.id));
    // a judgment can't be on both sides of the question
    let torn: Vec<i64> = out
        .iter()
        .filter(|e| e.stance == Stance::Yes && out.iter().any(|o| o.card.id == e.card.id && o.stance == Stance::No))
        .map(|e| e.card.id)
        .collect();
    for (i, e) in out.iter_mut().enumerate() {
        e.n = i + 1;
        if torn.contains(&e.card.id) {
            e.stance = Stance::Rule;
        }
    }
    out
}

// --- conflict ---

fn find_conflicts(
    s: &Session,
    question: &str,
    excerpts: &[Excerpt],
    statutes: &[Statute],
) -> Result<Vec<Conflict>, Problem> {
    let mut out: Vec<Conflict> = Vec::new();
    for e in excerpts {
        let Some(by) = &e.bad else { continue };
        if out.iter().any(|c| excerpts[c.a - 1].card.id == e.card.id) {
            continue;
        }
        out.push(Conflict {
            kind: by.treatment.name().to_owned(),
            a: e.n,
            b: vec![],
            by: Some(by.clone()),
            note: None,
        });
    }
    // Judgments sorted to opposite sides. Different facts can explain that, so each pair is read again before it's called a conflict.
    // The old law against the new is a change, not a conflict, and a dissent is supposed to disagree.
    let side = |x: Stance| excerpts.iter().filter(move |e| e.stance == x && e.slot != Part::Separate);
    let mut pairs: Vec<(&Excerpt, &Excerpt, f64)> = side(Stance::Yes)
        .flat_map(|a| {
            side(Stance::No)
                .filter(|b| a.card.id != b.card.id && a.old.is_some() == b.old.is_some())
                .map(move |b| (a, b))
        })
        .map(|(a, b)| (a, b, likeness(s.lib, &a.text, &b.text)))
        .filter(|p| p.2 > 0.12)
        .collect();
    pairs.sort_by(|x, y| y.2.total_cmp(&x.2));
    pairs.truncate(6);
    // "Where" and "how long" have no yes or no to be on opposite sides of.
    let whole: Vec<&Excerpt> = excerpts.iter().filter(|e| e.slot != Part::Separate).collect();
    if whole.len() > 1 {
        let list: String = whole.iter().map(|e| format!("({}) {}\n\n", e.n, head(&e.text, 800))).collect();
        let reply = s.ask("You look for disagreement among Nepali judgments. Reply with pairs of numbers only.",
            &format!("Question: {question}\n\n{list}Do any two of these give answers to the question that can't both be right? Reply with the pairs, like 2-5, at most three, or 0 if none do."), 40)?;
        let at = |n: &str| ascii_digits(n).parse::<usize>().ok().and_then(|n| whole.iter().copied().find(|e| e.n == n));
        for c in re!(r"([0-9]+)\s*(?:-|–|and|,)\s*([0-9]+)").captures_iter(&reply).take(3) {
            let (Some(a), Some(b)) = (at(&c[1]), at(&c[2])) else { continue };
            let known = pairs.iter().any(|p| (p.0.n, p.1.n) == (a.n, b.n) || (p.0.n, p.1.n) == (b.n, a.n));
            if !known && a.card.id != b.card.id && a.old.is_some() == b.old.is_some() {
                pairs.push((a, b, 1.0));
            }
        }
    }
    const SAME: [&str; 3] = [
        "on the same facts and the same law, they answer the question in ways that can't both be right",
        "they differ because the facts, the law or the point are different",
        "they do not disagree",
    ];
    let real = s.each(&pairs, |(a, b, _)| {
        let opposed = |a: &Excerpt, b: &Excerpt, turned| {
            pick(
                s,
                "You compare passages from two Nepali judgments. Reply with one number.",
                &format!(
                    "Question: {question}\n\nPassage A:\n{}\n\nPassage B:\n{}\n\nHow do A and B stand to each other?",
                    head(&a.text, 1100),
                    head(&b.text, 1100)
                ),
                &SAME,
                turned,
            )
        };
        Ok(opposed(a, b, false)? == Some(0) && opposed(b, a, true)? == Some(0))
    })?;

    // one judgment against five is one disagreement, not five
    let mut against: IndexMap<usize, Vec<usize>> = IndexMap::new();
    for ((a, b, _), real) in pairs.iter().zip(real) {
        if !real {
            continue;
        }
        against.entry(a.n).or_default().push(b.n);
        against.entry(b.n).or_default().push(a.n);
    }
    let mut against: Vec<(usize, Vec<usize>)> = against.into_iter().collect();
    against.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
    let mut told = HashSet::new();
    for (a, mut b) in against {
        b.retain(|n| !told.contains(n));
        if told.contains(&a) || b.is_empty() {
            continue;
        }
        told.insert(a);
        told.extend(&b);
        b.sort_unstable();
        out.push(Conflict { kind: "opposed".into(), a, b, by: None, note: None });
    }
    out.extend(statutes.iter().filter(|x| x.repealed.is_some()).map(|x| Conflict {
        kind: "repealed".into(),
        a: x.n,
        b: vec![],
        by: None,
        note: x.repealed.clone(),
    }));
    Ok(out)
}

/// Which of three answers a model gives, by number. Turned round, the same answer has another number.
fn pick(s: &Session, system: &str, prompt: &str, choices: &[&str; 3], turned: bool) -> Result<Option<usize>, Problem> {
    pick_in(s, system, prompt, choices, if turned { [2, 1, 0] } else { [0, 1, 2] })
}
fn pick_in(
    s: &Session,
    system: &str,
    prompt: &str,
    choices: &[&str; 3],
    order: [usize; 3],
) -> Result<Option<usize>, Problem> {
    let list: String = order.iter().enumerate().map(|(i, c)| format!("\n{} = {}", i + 1, choices[*c])).collect();
    let reply = s.ask(system, &format!("{prompt}{list}"), 8)?;
    Ok(numbers(&reply).first().and_then(|n| order.get(n.checked_sub(1)?).copied()))
}

fn says(reply: &str, word: &str) -> bool {
    reply.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.eq_ignore_ascii_case(word))
}

/// Shared words of two texts, the rare ones counting for more. 1 when the shorter is all in the longer.
pub fn likeness(lib: &Library, a: &str, b: &str) -> f64 {
    let (x, y) = (terms(a), terms(b));
    let sum = |list: &mut dyn Iterator<Item = &String>| list.map(|w| lib.rarity(w)).sum::<f64>();
    let both = sum(&mut x.iter().filter(|w| y.contains(w)));
    both / sum(&mut x.iter()).min(sum(&mut y.iter())).max(1.0)
}

// --- writing ---

/// Nepali in either script. Someone who types "mohi hak sarcha" reads Devanagari better than English,
/// whereas an English question with a Nepali legal term in parentheses is still an English question.
fn asks_in_nepali(question: &str) -> bool {
    let nep = question.chars().filter(|c| ('\u{0900}'..='\u{097F}').contains(c)).count();
    let asc = question.chars().filter(char::is_ascii_alphabetic).count();
    (nep > 0 && nep >= asc) || re!(r"(?i)\b(?:cha|chha|chhan|chaina|chhaina|huncha|hunchha|hunna|hudaina|garna|garne|garnu|garda|gareko|bhane|bhaye|bhayo|lai|le|ko|ki|ka|ma|bata|sakcha|sakchha|sakincha|sakinchha|sakdaina|paincha|painchha|paidaina|pauchha|milcha|milchha|mildaina|lagcha|lagchha|kati|kasari|kun|kahile|kina|sarcha)\b").find_iter(question).nth(1).is_some()
}

fn write(
    s: &Session,
    question: &str,
    query: &Weighed,
    excerpts: &[Excerpt],
    statutes: &[Statute],
) -> Result<(Vec<Line>, Vec<Struck>), Problem> {
    let nothing = Ok((vec![], vec![]));
    if !s.works() || excerpts.is_empty() && statutes.is_empty() {
        return nothing;
    }
    let judgments: Vec<&Excerpt> = excerpts.iter().filter(|e| e.slot != Part::Separate).collect();
    let settled: Vec<(i64, Part, usize)> = s.lib.overruling(&judgments.iter().map(|e| e.card.id).collect::<Vec<_>>());
    let sources: IndexMap<usize, String> = statutes
        .iter()
        .map(|x| {
            let place = s.lib.law_card(x.law).zip(s.lib.section(x.law, &x.no));
            (
                x.n,
                place.map_or_else(String::new, |p| worded(s.lib, &p, query))
                    + if x.repealed.is_some() { " (REPEALED)" } else { "" },
            )
        })
        .chain(judgments.iter().map(|e| {
            let doubt = e
                .bad
                .as_ref()
                .map(|b| {
                    if b.treatment == Treatment::Overruled {
                        ", OVERRULED by a later bench"
                    } else {
                        ", DOUBTED by a later bench"
                    }
                })
                .unwrap_or_default();
            let bench = match e.card.bench.as_deref() {
                Some(b @ ("full" | "larger" | "constitutional" | "special")) => format!(", {b} bench"),
                _ => String::new(),
            };
            let old = e
                .old
                .as_ref()
                .map(|o| {
                    if of_constitution(o) {
                        ", decided under an earlier constitution".into()
                    } else {
                        format!(
                            ", applying {}{}",
                            law_name(&o.title, o.year),
                            o.no.as_ref().map(|n| format!(" दफा {n}")).unwrap_or_default()
                        )
                    }
                })
                .unwrap_or_default();
            let doubt =
                if settled.contains(&(e.card.id, e.slot, e.idx)) { ", OVERRULES earlier judgments" } else { doubt };
            let about = format!(", {} case: {}", e.card.field, e.card.subject);
            (
                e.n,
                format!(
                    "Supreme Court, {}{bench}{about}{old}{doubt}\n{}",
                    e.card.year.map(|y| y.to_string()).unwrap_or_default(),
                    head(&e.text, 1600)
                ),
            )
        }))
        .collect();
    let group = |title: &str, keep: &dyn Fn(usize) -> bool| {
        let list: Vec<String> = sources.iter().filter(|(n, _)| keep(**n)).map(|(n, x)| format!("[{n}] {x}")).collect();
        if list.is_empty() { String::new() } else { format!("{title}\n\n{}\n\n", list.join("\n\n")) }
    };
    // Principles outlive a constitution more often than they outlive an Act.
    let old = |n: usize| n < STATUTE && excerpts[n - 1].old.as_ref().is_some_and(|o| !of_constitution(o));
    let shown = [
        group("THE LAW IN FORCE", &|n| n > STATUTE),
        group("JUDGMENTS", &|n| n < STATUTE && !old(n)),
        group("JUDGMENTS UNDER LAW SINCE REPLACED", &old),
    ]
    .concat();

    let nepali = asks_in_nepali(question);
    let (language, before) = if nepali {
        ("Nepali (Devanagari)", "पुरानो कानूनमा")
    } else {
        ("English", "Under the old law")
    };
    let gloss: Vec<String> = GLOSSARY
        .iter()
        .filter(|(ne, _)| !nepali && shown.contains(ne))
        .map(|(ne, en)| format!("{ne} = {en}"))
        .collect();
    let gloss = if gloss.is_empty() { String::new() } else { format!("Terms: {}\n\n", gloss.join("; ")) };
    let reply = s.ask(
        "You are a careful research assistant to a Nepali lawyer. You use only the numbered sources you are given.",
        &format!("Question: {question}\n\n{shown}{gloss}Answer the question in {language}, in 2 to 7 short sentences, one per line.\n\
            - Begin with the direct answer to the question, and the condition it depends on.\n\
            - Go by the law in force first. Where it and a judgment differ, the law in force is right.\n\
            - Say each thing once. Leave out what the question doesn't ask, and what was only one case's own facts.\n\
            - If a source says there is no fixed rule or limit, that is the answer.\n\
            - Keep every condition, exception, amount and time limit that changes the answer. Don't make a rule wider than its source.\n\
            - Each sentence must make sense read alone: say what it is about, call a chapter or section by its subject and not only its number, and don't write \"the source\".\n\
            - What rests only on a judgment under law since replaced goes last, in a sentence beginning \"{before}\".\n\
            - A judgment decided under an earlier constitution still states the court's principle, unless a source in force says otherwise. Don't call it old law.\n\
            - A rule for one court or office isn't a rule for another: name the one the source is about.\n\
            - If judgments disagree on the same law, say so. If a source is marked OVERRULED or REPEALED, say that. One marked OVERRULES settles the point: say what it decided and that earlier judgments to the contrary no longer hold.\n\
            - A rule for criminal cases isn't one for civil cases, nor the other way round.\n\
            - \"क नगरी ख गर्न सक्ने छैन\" bars ख to whoever hasn't done क. It doesn't say that ख is open to whoever has.\n\
            - No case names or decision numbers.\n\
            - End each sentence with the numbers of the sources it rests on, like [2] or [101][3].\n\
            If the sources don't answer the question, reply with just: NONE"), 4000,
    )?;
    if reply.is_empty() || re!(r"(?i)^[^a-z]*NONE[^a-z]*$").is_match(&reply) {
        return nothing;
    }

    let text: HashMap<usize, String> = sources.into_iter().collect();
    let law: String =
        statutes.iter().filter(|x| x.repealed.is_none()).map(|x| format!("{}\n\n", head(&text[&x.n], 1800))).collect();
    let drafted: Vec<Line> = split(&reply).into_iter().map(|l| named(l, statutes)).collect();
    let checked = s.each(&drafted, |l| {
        let mut l = l.clone();
        // the opening "yes, if ..." often comes without its numbers
        if l.cites.is_empty() {
            let reply = s.ask("You match statements to sources. Reply with numbers only.",
                &format!("{shown}Statement: {}\n\nWhich of the numbered sources say this? Reply with at most three numbers, or 0 if none does.", l.text), 40)?;
            l.cites = numbers(&reply).into_iter().filter(|n| text.contains_key(n)).take(3).collect();
        }
        let mut l = match check(s, question, &l, &text)?.map(|l| named(l, statutes)) { Ok(l) => l, Err(why) => return Ok(Err(why)) };
        // it names a law or a section that is gone
        if !l.old && s.lib.laws_named(&l.text, None).iter().any(|(law, no)| gone(s.lib, law, no).is_some()) && !l.cites.iter().any(|n| *n > STATUTE) { l.old = true; return Ok(Ok(l)); }
        // a judgment can be right about its own day and wrong about today
        if l.cites.iter().any(|n| *n > STATUTE) { return Ok(Ok(l)); }
        let past = l.text.starts_with(before) || l.cites.iter().all(|n| old(*n));
        let words = if in_nepali(&l.text) { l.text.clone() } else { l.cites.iter().map(|n| head(&excerpts[n - 1].text, 300)).collect::<Vec<_>>().join(" ") };
        let near: String = s.lib.sections(&words, 6).into_iter().filter(|h| h.law.repealed.is_none() && !statutes.iter().any(|x| x.law == h.law.id && x.no == h.no)).take(3)
            .filter_map(|h| Some(format!("{}\n\n", head(&worded(s.lib, &(s.lib.law_card(h.law.id)?, s.lib.section(h.law.id, &h.no)?), query), 1200)))).collect();
        let now = if law.is_empty() && near.is_empty() { None } else {
            pick(s, "You read statutes for a Nepali lawyer. Reply with one number.", &format!("In force now:\n{law}{near}Statement: {}\n\nWhat do these provisions say on the point the statement makes?", l.text.trim_start_matches(before).trim_start_matches([',', ' '])),
                &["something different: another rule, amount, time limit or condition", "the same", "nothing"], false)?
        };
        // "different" can also mean that the judgment adds to the section, so it's asked again in sharper words, both ways round
        const TODAY: [&str; 3] = ["the statement is wrong today: these provisions set a different rule on that very point", "the statement can stand beside them: they are silent on it, or add to it", "they say the same"];
        let wrong = |turned| pick(s, "You read statutes for a Nepali lawyer. Reply with one number.", &format!("{law}{near}Statement: {}\n\nHow does the statement stand to these provisions?", l.text), &TODAY, turned);
        if now == Some(0) && !past && (wrong(false)? == Some(0) || wrong(true)? == Some(0)) { return Ok(Err(Why::Overtaken)); }
        // what the law used to be is worth a line only if it changed
        if now == Some(1) && drafted.len() > 1 && l.text.starts_with(before) { l.text.clear(); }
        l.old = l.text.starts_with(before) || past && now != Some(1);
        Ok(Ok(l))
    })?;
    if !s.works() {
        return nothing;
    } // it failed half way, so nothing here has been checked
    let (mut lines, mut struck) = (Vec::new(), Vec::new());
    let mut fell = None;
    let opened = checked.first().is_some_and(Result::is_ok);
    for (line, checked) in drafted.into_iter().zip(checked) {
        // "यो व्यवस्था तब लागू हुन्छ" says nothing once the sentence before it is gone
        let leans = re!(r"^(?:यो|यस्तो|त्यो|त्यस्तो|सो|उक्त|यसरी|त्यसरी)\s|^(?:This|That|These|Those|Such|It|They)\b")
            .is_match(&line.text);
        let checked = match (fell, checked) {
            (Some(why), Ok(_)) if leans => Err(why),
            (_, checked) => checked,
        };
        fell = checked.as_ref().err().copied();
        match checked {
            Err(why) => struck.push(Struck { line, why }),
            Ok(l) if l.text.is_empty() => {}
            // two sentences cut down to what their source says can end up the same; the fuller one stays, and today's law before old law
            Ok(l) => match lines
                .iter_mut()
                .find(|o: &&mut Line| (o.old == l.old || l.old) && repeats(s.lib, &o.text, &l.text))
            {
                Some(o) => {
                    if o.old == l.old && len(&l.text) > len(&o.text) {
                        *o = l;
                    }
                }
                None => lines.push(l),
            },
        }
    }
    // What an answer most often lacks is the rest of a section it already cites: the lesser offence, the exception, the other deadline.
    let cited: Vec<usize> = statutes
        .iter()
        .filter(|x| x.repealed.is_none() && lines.iter().any(|l| l.cites.contains(&x.n)))
        .map(|x| x.n)
        .take(3)
        .collect();
    let so_far: String = lines.iter().map(|l| format!("{}\n", l.text)).collect();
    let gaps = s.each(&cited, |n| {
        let reply = s.ask("You look for gaps in answers for a Nepali lawyer. Reply with one sentence, or NONE.",
            &format!("Question: {question}\n\nProvision:\n{}\n\nAnswer so far:\n{so_far}\nDoes this provision hold another case, exception, amount or time limit that the question asks about and the answer leaves out? \
                If so, state that rule itself in {language}, in one sentence of at most 40 words that makes sense read alone, without mentioning the answer or what it lacks. If the answer has what the question needs, reply NONE.", text[n]), 400)?;
        let reply = re!(r"(?i)^\s*(?:yes|हो)[\s:,.–—-]+").replace(&reply, "");
        let Some(l) = split(&reply).into_iter().next().filter(|l| len(&l.text) > 12 && !l.text.contains("NONE")) else { return Ok(None) };
        let Ok(l) = check(s, question, &named(Line { cites: vec![*n], ..l }, statutes), &text)? else { return Ok(None) };
        // most of what a section still holds is true and beside the point
        let needed = |turned| pick(s, "You edit answers for a Nepali lawyer. Reply with one number.",
            &format!("Question: {question}\n\nAnswer so far:\n{so_far}\nSentence: {}\n\nShould the sentence be added to the answer?", l.text),
            &["yes: without it the answer to this question is incomplete or misleading", "no: the answer already says it", "no: it is about something the question doesn't ask"], turned);
        Ok((needed(false)? == Some(0) && needed(true)? == Some(0)).then_some(l))
    })?;
    let mut at = if opened { lines.len() } else { 0 }; // the direct answer fell, so this is the nearest thing to it
    for l in gaps.into_iter().flatten() {
        if !lines.iter().any(|o| repeats(s.lib, &o.text, &l.text)) {
            lines.insert(at, l);
            at += 1;
        }
    }
    // Each is true to its own source. Next to the rest of the law one can still mislead, or be about something else.
    if lines.len() > 1 {
        let list: String = lines.iter().enumerate().map(|(i, l)| format!("({}) {}\n", i + 1, l.text)).collect();
        let law = if law.is_empty() { String::new() } else { format!("In force now:\n{law}") };
        let reply = s.ask("You proofread answers for a Nepali lawyer. Reply with numbers only.",
            &format!("Question: {question}\n\n{law}Sentences of the answer:\n{list}\nWhich of these sentences states the law in force wrongly, contradicts another one that is right, or is about something the question doesn't ask? Reply with their numbers, or 0 if none does."), 40)?;
        let mut wrong: Vec<usize> =
            numbers(&reply).into_iter().filter_map(|n| n.checked_sub(1)).filter(|i| *i < lines.len()).collect();
        wrong.sort_unstable();
        wrong.dedup();
        // picked out of a list, a good sentence is accused now and then, so each is looked at alone before it goes
        const STANDS: [&str; 3] = [
            "it helps to answer the question, and they don't contradict it",
            "it is about something the question doesn't ask",
            "they contradict it",
        ];
        let sure = s.each(&wrong, |i| {
            let ask = |turned| pick(s, "You read statutes for a Nepali lawyer. Reply with one number.", &format!("Question: {question}\n\n{law}Statement: {}\n\nHow does the statement stand to the question and to these provisions?", lines[*i].text), &STANDS, turned);
            let (once, again) = (ask(false)?, ask(true)?);
            Ok(match once.filter(|x| again == Some(*x)) { Some(1) => Some(Why::OffTopic), Some(2) if !lines[*i].old => Some(Why::Overtaken), _ => None })
        })?;
        for (i, why) in wrong.into_iter().zip(sure).rev() {
            if let Some(why) = why {
                struck.push(Struck { line: lines.remove(i), why });
            }
        }
    }
    for i in (1..lines.len()).rev() {
        let rest: String = lines
            .iter()
            .enumerate()
            .filter(|(k, o)| *k != i && o.old == lines[i].old && o.cites.iter().any(|n| lines[i].cites.contains(n)))
            .map(|(_, o)| format!("{} ", o.text))
            .collect();
        if covered(s.lib, &lines[i].text, &rest) {
            lines.remove(i);
        }
    }
    lines.sort_by_key(|l| l.old);
    Ok((lines, struck))
}

/// "यस परिच्छेद" and "यस ऐन" lifted from a section mean nothing outside it, so they get the name of what they point to.
pub fn named(mut l: Line, statutes: &[Statute]) -> Line {
    let mut laws = l.cites.iter().filter(|n| **n > STATUTE).filter_map(|n| statutes.iter().find(|x| x.n == *n));
    let (Some(x), None) = (laws.next(), laws.next()) else { return l };
    let chapter = re!(r"^\S*परिच्छेद\S*\s*[०-९0-9]*\s*[:–-]?\s*").replace(&x.chapter, "");
    l.text = re!(r"(^|\s)यसै?\s+(परिच्छेद|दफा|ऐन|संहिता|संविधान|नियमावली)")
        .replace_all(&l.text, |c: &regex::Captures| match &c[2] {
            "परिच्छेद" if chapter.is_empty() => c[0].to_owned(),
            "परिच्छेद" if chapter.ends_with("व्यवस्था") => {
                format!("{}{chapter}", &c[1])
            }
            "परिच्छेद" => format!("{}“{chapter}” परिच्छेद", &c[1]),
            "दफा" => format!("{}दफा {}", &c[1], nepali_digits(&x.no)),
            _ => format!("{}{}", &c[1], x.title),
        })
        .into_owned();
    l
}

/// Everything in a sentence is in the others already.
pub fn covered(lib: &Library, a: &str, rest: &str) -> bool {
    len(rest) > len(a) && repeats(lib, a, rest) && likeness(lib, a, rest) > 0.9
}

/// The same thing said twice, in a word or two more or less. Figures have to agree.
pub fn repeats(lib: &Library, a: &str, b: &str) -> bool {
    let (short, long) = if len(a) < len(b) { (a, b) } else { (b, a) };
    let there = ascii_digits(long);
    re!("[0-9]+").find_iter(&ascii_digits(short)).all(|n| {
        re!("[0-9]+").find_iter(&there).any(|m| m.as_str() == n.as_str())
            || n.as_str().parse().is_ok_and(|n| limits::in_words(n, long))
    }) && likeness(lib, a, b) > 0.8
}

/// Whether the sources bear a sentence out. One that goes too far is written again, once.
fn check(
    s: &Session,
    question: &str,
    l: &Line,
    sources: &HashMap<usize, String>,
) -> Result<Result<Line, Why>, Problem> {
    const HOW_FAR: [&str; 3] = [
        "the source says all of it, with the conditions and limits that change its meaning",
        "the main point is there, but the statement adds something, drops a condition that changes the meaning, or is wider than the source",
        "the source does not say it, says the opposite, or only reports what a party argued",
    ];
    if let Some(why) = verify(s.lib, question, l, sources) {
        return Ok(Err(why));
    }
    if re!(r"(?:^|\s)(?:यस|प्रस्तुत|उक्त)\s+(?:मुद्दा|रिट|विवाद)मा\s").is_match(&l.text)
    {
        return Ok(Err(Why::OffTopic));
    } // that case's own facts
    let source = l.cites.iter().map(|n| sources[n].as_str()).collect::<Vec<_>>().join("\n\n");
    let grade = |text: &str| -> Result<[Option<usize>; 2], Problem> {
        let ask = |order| {
            pick_in(
                s,
                "You check statements against sources. Reply with one number.",
                &format!(
                    "Question asked: {question}\n\nSource:\n{source}\n\nStatement: {text}\n\nHow far does the source support the statement?"
                ),
                &HOW_FAR,
                order,
            )
        };
        Ok(match [ask([0, 1, 2])?, ask([2, 1, 0])?] {
            // "1" both times. Now "1" is the middle one, so that only a model that has read them can say yes
            [Some(0), Some(2)] | [Some(2), Some(0)] => [ask([1, 0, 2])?; 2],
            both => both,
        })
    };
    match grade(&l.text)? {
        [Some(0), Some(0)] => return Ok(Ok(l.clone())),
        [Some(2) | None, Some(2) | None] => return Ok(Err(Why::Unsupported)),
        _ => {}
    }
    let reply = s.ask(
        "You correct statements so that they match their source. Reply with ONLY the single rewritten sentence and no preamble or commentary.",
        &format!("Question asked: {question}\n\nSource:\n{source}\n\nStatement: {}\n\nMake sure the statement says only what the source says on the question, with every condition, exception, amount, and time limit that changes its meaning. \
            Reply in the same language as one standalone sentence of at most 65 words, with no meta-commentary (never write \"The statement...\" or \"the source\") and no citation numbers. If the source has nothing on this, reply NONE.", l.text), 1200,
    )?;
    let reply = re!(r"(?i)^\s*(?:the statement[^:]*:|here is[^:]*:|rewritten[^:]*:|corrected[^:]*:|संशोधित[^:]*:)\s*")
        .replace(&reply, "");
    let Some(mended) = split(&reply).into_iter().next().filter(|m| len(&m.text) > 12 && !m.text.contains("NONE"))
    else {
        return Ok(Err(Why::Unsupported));
    };
    let mended = Line { cites: l.cites.clone(), ..mended };
    if verify(s.lib, question, &mended, sources).is_some() {
        return Ok(Err(Why::Unsupported));
    }
    // it has been narrowed once already, so one reader quibbling doesn't sink it
    Ok(if matches!(grade(&mended.text)?, [Some(0), Some(0 | 1)] | [Some(1), Some(0)]) {
        Ok(mended)
    } else {
        Err(Why::Unsupported)
    })
}

fn settles(s: &Session, question: &str, lines: &[Line]) -> Result<bool, Problem> {
    let answer: String = lines.iter().filter(|l| !l.old).map(|l| format!("{}\n", l.text)).collect();
    if answer.is_empty() {
        return Ok(false);
    }
    let reply = s.ask("You read answers for a Nepali lawyer. Reply with one word.", &format!("Question: {question}\n\nAnswer:\n{answer}\nIs the question answered?\nYES = the answer settles it, even if with conditions\nNO = the answer gives background but leaves the question itself open"), 8)?;
    Ok(!says(&reply, "NO"))
}

/// The sentences of a reply, each with the source numbers that close it.
pub fn split(reply: &str) -> Vec<Line> {
    const ENDS: [char; 4] = ['।', '.', '?', '!'];
    let mut out = Vec::new();
    let mut close = |text: &mut String, cites: &mut Vec<usize>| {
        let said = re!(r"\s+").replace_all(text.trim(), " ").into_owned();
        text.clear();
        let mut cites = std::mem::take(cites);
        if !said.contains(char::is_alphabetic) {
            return;
        }
        let end = if said.ends_with(ENDS) {
            ""
        } else if in_nepali(&said) {
            " ।"
        } else {
            "."
        };
        let mut seen = HashSet::new();
        cites.retain(|n| seen.insert(*n));
        out.push(Line { text: format!("{said}{end}"), cites, old: false });
    };
    for raw in reply.lines() {
        let line = re!(r"^[\s\-*•]+|\*\*").replace_all(raw, "");
        let line = re!(r"^[०-९0-9]{1,2}[.)]\s+").replace(&line, "");
        let (mut text, mut cites, mut rest) = (String::new(), vec![], line.trim());
        while let Some(m) = re!(r"(?:\s*\[[0-9०-९,\s]+\])+").find(rest) {
            text.push_str(&rest[..m.start()]);
            cites.extend(numbers(m.as_str()));
            rest = &rest[m.end()..];
            // "दफा २३५ [101] बमोजिम छ महिना [102]।" is one sentence with two sources
            let after = rest.trim_start();
            if text.trim_end().ends_with(ENDS) || after.is_empty() || after.starts_with(ENDS) {
                rest = after.trim_start_matches(ENDS);
                close(&mut text, &mut cites);
            }
        }
        text.push_str(rest);
        close(&mut text, &mut cites);
    }
    out
}

/// Mostly, that is: an English sentence can name a Nepali Act.
fn in_nepali(s: &str) -> bool {
    let (ne, all) =
        s.chars().filter(|c| c.is_alphabetic()).fold((0, 0), |(ne, all), c| (ne + usize::from(is_nepali(c)), all + 1));
    ne * 2 > all
}

/// "१–१.५ लाख" and "Rs 1.5 lakh" as 100000 and 150000, the way the law writes them.
fn figures(s: &str) -> String {
    // 1,000,000 and 1,50,000 lose their commas, but "1,2,3" is a list
    let mut s = ascii_digits(s);
    let comma = look!(r"([0-9]),([0-9]{2,3})(?=,|[^0-9]|$)");
    while let Ok(next) = std::panic::catch_unwind(|| comma.replace_all(&s, "$1$2").into_owned())
        && next != s
    {
        s = next;
    }
    let s = re!(r"(?i)([0-9])\s*(?:(lakhs?)|(crores?)|thousand)\b")
        .replace_all(&s, |c: &Captures| {
            format!(
                "{} {}",
                &c[1],
                if c.get(2).is_some() {
                    "लाख"
                } else if c.get(3).is_some() {
                    "करोड"
                } else {
                    "हजार"
                }
            )
        })
        .into_owned();
    let s = re!(r"([0-9.]+)(\s*(?:-|–|—|to|देखि)\s*)([0-9.]+)\s*(करोड|लाख|हजार)")
        .replace_all(&s, "$1 $4$2$3 $4")
        .into_owned();
    re!(r"([0-9]+)\.([0-9]{1,2})\s*(करोड|लाख|हजार)")
        .replace_all(&s, |c: &Captures| {
            let unit = limits::amount(&format!("1 {}", &c[3])).unwrap_or(1);
            (c[1].parse::<i64>().unwrap_or(0) * unit
                + c[2].parse::<i64>().unwrap_or(0) * unit / 10i64.pow(c[2].len() as u32))
            .to_string()
        })
        .into_owned()
}

/// Can this sentence rest on the sources it names? Returns the reason if not. Needs no model.
pub fn verify(lib: &Library, question: &str, l: &Line, sources: &HashMap<usize, String>) -> Option<Why> {
    if l.cites.is_empty() || l.cites.iter().any(|n| !sources.contains_key(n)) {
        return Some(Why::Uncited);
    }
    let source = l.cites.iter().map(|n| sources[n].as_str()).collect::<Vec<_>>().join(" ");
    let number = re!(r"नि\s*\.?\s*नं");
    if re!(r"(?i)नि\s*\.?\s*नं|ने\s*\.?\s*का\s*\.?\s*प|Decision No|NKP").is_match(&l.text) && !number.is_match(&source)
    {
        return Some(Why::Citation);
    }
    let known: HashSet<String> = words(&source).map(stem).collect();
    // "क विरुद्ध ख": a case name it wasn't given
    if let Some(c) = re!(r"(\S+)\s+(?:विरु?ू?द्ध|वि\.|vs?\.)\s+(\S+)").captures(&l.text)
        && !known.contains(&stem(&c[1]))
        && !known.contains(&stem(&c[2]))
    {
        return Some(Why::Citation);
    }

    let (digits, said) =
        (figures(&format!("{source} {}", limits::in_figures(question))), figures(&limits::in_figures(&l.text)));
    // 2.5 years is looked for as it is, not as a 2 and a 5
    let decimal = re!(r"[0-9]+\.[0-9]+");
    for m in decimal.find_iter(&said) {
        if !digits.contains(m.as_str()) {
            return Some(Why::Number);
        }
    }
    let said_whole = decimal.replace_all(&said, " ");
    // "१ लाख ५० हजार" is one figure, and may stand in the source as "एक लाख पचास हजार" or 150000
    let amount = re!(r"[0-9]+\s*सय\s*[0-9]+|[0-9]+(?:\s*(?:करोड|लाख|हजार|सय)(?:\s*[0-9]+\s*(?:करोड|लाख|हजार|सय))*)?");
    let all = |s: &str| amount.find_iter(s).filter_map(|m| limits::amount(m.as_str())).collect::<HashSet<i64>>();
    // Section 3 doesn't vouch for three years.
    let places = re!(
        r"(?i)\(\s*[0-9०-९]{1,3}[क-ह]?\s*\)|(?:दफा|धारा|नियम|अनुसूची|परिच्छेद|section|article|नं\.?)[\s–-]*[0-9०-९]{1,3}[क-ह]?(?:\s*(?:,|र|वा|तथा|and|or)\s*[0-9०-९]{1,3}[क-ह]?(?:\s|,|\.))*"
    );
    let (have, counted, without) =
        (all(&digits), all(&places.replace_all(&digits, " ")), places.replace_all(&source, " "));
    for m in amount.find_iter(&said_whole) {
        let unit = re!(
            r"(?i)^(?:[\s-]*(?:दिन|हप्ता|घण्टा|मह[िी]ना|[वब]र्+ष|प्रतिशत|%|hours?|days?|weeks?|months?|years?|per\s?cent))"
        )
        .is_match(&said_whole[m.end()..]);
        let known = |n: i64| {
            if unit {
                counted.contains(&n) || limits::in_words(n, &without)
            } else {
                have.contains(&n) || limits::in_words(n, &source)
            }
        };
        if !limits::amount(m.as_str()).is_some_and(known) {
            return Some(Why::Number);
        }
    }
    let tight = |s: &str| fold(s).split_whitespace().collect::<String>();
    for c in re!("[“\"‘]([^”\"’]{8,})[”\"’]").captures_iter(&l.text) {
        if words(&c[1]).nth(3).is_none() {
            continue;
        } // a term in quotation marks, not a passage
        if !tight(&source).contains(&tight(&c[1])) {
            return Some(Why::Quote);
        }
    }
    // That the law sets no limit has to be said somewhere. A section that doesn't mention one is no authority for it.
    let open = |s: &str| {
        re!(r"(?:तोकिएको|तोकेको|तोकिए|व्यवस्था|उल्लेख|किटान)[^।]{0,25}(?:छैन|देखि[ँं]?दैन|पाइ[ँं]?दैन|नभएको|नगरिएको|नगरेको)")
            .is_match(s)
    };
    let silent = re!(
        r"(?i)(?-u:\b)no (?:fixed|specific|express|set|particular|explicit)\s+(?:\w+\s+)?(?:time|limit|period|provision|deadline|rule|days)|does not (?:expressly |explicitly )?(?:set|specify|state|fix|provide|mention|require|prescribe)|(?:sources?|passages?|excerpts?|materials?) (?:here |given |provided |cited )?(?:contains?|gives?|provides?|says?|mentions?|has|have|do(?:es)?) (?:no|not)(?-u:\b)"
    );
    if (open(&l.text) || silent.is_match(&l.text)) && !open(&source) {
        return Some(Why::Unsupported);
    }
    if in_nepali(&l.text) {
        // figures and what they count were checked above, and "लाखभन्दा" would pass for a rare word
        let counts = re!("[0-9]|^(?:सय|हजार|लाख|करोड|रु|बर्स|महिना|दिन|हप्ता|प्रतिसत|बढि|देखि)");
        let said: Vec<String> = terms(&l.text).into_iter().filter(|w| !counts.is_match(w)).collect();
        let total: f64 = said.iter().map(|w| lib.rarity(w)).sum();
        let known: HashSet<String> = known.into_iter().chain(terms(question)).collect();
        let hit: f64 = said.iter().filter(|w| known.contains(*w)).map(|w| lib.rarity(w)).sum();
        if total > 0.0 && hit / total < 0.25 {
            return Some(Why::OffTopic);
        }
    }
    None
}
