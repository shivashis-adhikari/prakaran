//! Fills a library file. Used by the builder (bin/library.rs), and by the app when it downloads new decisions.

use std::path::Path;

use indexmap::IndexMap;
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, Result, params};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::cite::{LawRef, LawScanner, Precedent, precedents};
use crate::dates::Bs;
use crate::decision::Decision;
use crate::format::short_party;
use crate::laws::{LawIndex, LawRow, constitution_title, is_constitution, is_real, law_key, still_named};
use crate::schema::{Part, SCHEMA, VERSION, rowid};
use crate::text::{Mark, clean, fold, has_nepali, indexable, len, re, romanize, signs, skeleton, untitled};
use crate::treatment::{Treatment, case_key, overruled_cases, treatment};

#[derive(Clone, Debug, Deserialize)]
pub struct LawFile {
    pub title: String,
    pub year: Option<i64>,
    pub kind: String,
    pub volume: String,
    pub page: String,
    pub pdf: String,
    pub certain: f64,
    pub preamble: String,
    pub sections: Vec<SectionFile>,
    pub schedules: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct SectionFile {
    pub no: String,
    pub title: String,
    pub chapter: String,
    pub text: String,
}

/// The text of a decision, as stored.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Body {
    pub headnotes: Vec<Headnote>,
    pub relied: Vec<String>,
    pub laws: Vec<String>,
    pub lower: Vec<String>,
    /// प्रकरण number, part, text
    pub paras: Vec<(Option<i64>, Part, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Headnote {
    pub text: String,
    pub pin: Option<i64>,
}

/// Writ, criminal, civil or revenue. The registry's code in the case number decides where it can: a writ or a criminal case
/// is numbered as one. Appeals numbered as civil include writs and tax, so there the subject comes first.
pub fn field_of(subject: &str, case_no: &[String]) -> &'static str {
    let code = case_no.join(" ");
    let coded = |r: &Regex| r.is_match(&code);
    if coded(re!(r"-W[A-Z]{1,2}-|(?:^|[\s.])(?:रि|रिट)(?:$|[\s.])")) {
        return "writ";
    }
    if re!(r"उत्प्रेषण|परमादेश|प्र(?:त्य[ाे]?|त्)क्ष|प्रतिषेध|अधिकारपृच्छा|संविधान|संवैधानिक|(?:^|\s)रिट|आदेश\s*जारी").is_match(subject)
    {
        return "writ";
    }
    if re!(r"(?:^|[^\p{L}\p{M}])(?:(?:आ|अा)\s*य|[बव]िक्र[िी]|जग्गा)?\s*कर(?:$|[^\p{L}\p{M}])|राजस्व|भन्सार|भंसार|अन्तः?\s*शुल्क|मूल्य\s*अभिवृद्धि").is_match(subject)
        && !re!("चोर|चुहावट|भ्रष्टाचार").is_match(subject) { return "revenue"; }
    if coded(re!("-(?:CR|RC|CF)-|फौ")) {
        return "criminal";
    }
    if re!(r"ज्यान|मारेको|मारी|खुन|करणी|चोर|डा[ँं]?का|डकैती|ला[गि][ुू]\s*औषध|भ्रष्ट|घुस|रिसवत|ठगी|क[िी]र्ते|जालसाज|मानव\s*बेच|ज[िी]उ(?:$|\s|मास्ने)|कुटप[िी]ट|लुटप[िी]ट|अपहरण|हातहतियार|खरखजाना|वैदेशिक\s*रोजगार|जबरजस्ती|अपराध|कस[ुू]र|शुद्धीकरण|चुहावट|गर्भपतन|बह[ुू]\s*विवाह|नक्कली|राहदानी|फौजदारी|वन्यजन्तु|(?:^|[^\p{L}\p{M}])(?:नोट|बम)(?:$|[^\p{L}\p{M}])").is_match(subject) { return "criminal"; }
    "civil"
}

/// One judge is printed as "डा.आनन्दमोहन भट्टराई", "। श्री आनन्दमोहन भट्टराई" and "आनन्द मोहन भट्टराई".
pub fn judge_key(name: &str) -> String {
    // and खडका or खड्का, धनेन्द्र or धनेन्द्र्र, सिंह or सिह
    fold(&re!(r"[^\p{L}\p{M}]").replace_all(untitled(name), "")).replace(['्', 'ं', 'ँ'], "").replace("रर", "र")
}

/// Everything about a decision that can be worked out without the database, so that the builder can do it on every core.
pub struct Prepared {
    d: Decision,
    /// Paragraph (relied-on precedents count down from -1), citation, treatment.
    cites: Vec<(i64, Precedent, Treatment)>,
    /// Paragraph, and the case overruled there by its number in the register.
    struck: Vec<(i64, Mark, String)>,
    index: Vec<(i64, String)>,
    laws: Vec<(i64, Part, LawRef)>,
    body: Vec<u8>,
}

/// None if there's no judgment in it: some numbers on the site are empty pages.
pub fn prepare(scanner: &LawScanner, d: Decision) -> Option<Prepared> {
    if d.paras.is_empty() {
        return None;
    }
    let mut cites = Vec::new();
    let mut struck = Vec::new();
    let small = matches!(d.bench, Some("joint" | "single"));
    let mut index = Vec::new();
    let mut laws = Vec::new();
    for (i, p) in d.paras.iter().enumerate() {
        let refs = precedents(&p.text);
        let places: Vec<Mark> = refs.iter().map(|r| (r.start, r.stop)).collect();
        for (k, r) in refs.into_iter().enumerate() {
            let mut kind = treatment(&p.text, r.start, r.stop, p.part, &places[k + 1..]);
            if kind == Treatment::Overruled && small {
                kind = Treatment::Cited;
            }
            cites.push((i as i64, r, kind));
        }
        if !small && !matches!(p.part, Part::Facts) {
            struck.extend(overruled_cases(&p.text).into_iter().map(|(at, no)| (i as i64, at, no)));
        }
        index.push((rowid(d.id, p.part, i), indexable(&p.text)));
        // A judgment quoting "Section 30 of the Evidence Act" in English is quoting an Indian case. Nepal's Acts come with their year.
        let foreign = |r: &LawRef| {
            r.year.is_none()
                && p.text[r.start..].starts_with(|c: char| c.is_ascii_alphabetic())
                && !is_constitution(&r.law)
        };
        laws.extend(scanner.scan(&p.text).into_iter().filter(|r| !foreign(r)).map(|r| (i as i64, p.part, r)));
    }
    for (i, line) in d.relied.iter().enumerate() {
        cites.extend(precedents(line).into_iter().map(|r| (-1 - i as i64, r, Treatment::Followed)));
    }
    for (i, h) in d.headnotes.iter().enumerate() {
        index.push((rowid(d.id, Part::Note, i), indexable(&h.0)));
    }
    let caption = [
        d.subject.as_str(),
        &d.petitioner,
        &d.respondent,
        &d.judges.join(" "),
        &d.case_no.join(" "),
        &d.laws.join(" "),
    ]
    .join(" ");
    index.push((rowid(d.id, Part::Head, 0), indexable(&caption)));
    for l in &d.laws {
        laws.extend(scanner.scan(l).into_iter().map(|r| (4000, Part::Head, r)));
    }

    let body = Body {
        headnotes: d.headnotes.iter().map(|(text, pin)| Headnote { text: text.clone(), pin: *pin }).collect(),
        relied: d.relied.clone(),
        laws: d.laws.clone(),
        lower: d.lower.clone(),
        paras: d.paras.iter().map(|p| (p.n, p.part, p.text.clone())).collect(),
    };
    let body = zstd::encode_all(serde_json::to_vec(&body).ok()?.as_slice(), 9).ok()?;
    Some(Prepared { d, cites, struck, index, laws, body })
}

pub struct Writer {
    db: Connection,
    /// Adding to a finished library, not building one.
    update: bool,
    pub scanner: LawScanner,
    laws: LawIndex,
    /// References without a year, kept until every law that is cited with one is known.
    later: Vec<(i64, Option<Bs>, i64, Part, LawRef)>,
    struck: Vec<(i64, i64, Mark, String)>,
    next_law: i64,
    uses: IndexMap<String, i64, rustc_hash::FxBuildHasher>,
}

pub(crate) fn law_rows(db: &Connection) -> Result<Vec<LawRow>> {
    db.prepare("SELECT id, title, year, pdf IS NOT NULL, repealed_by IS NOT NULL, cited FROM law")?
        .query_map([], |r| {
            Ok(LawRow {
                id: r.get(0)?,
                title: r.get(1)?,
                year: r.get(2)?,
                text: r.get(3)?,
                repealed: r.get(4)?,
                uses: r.get(5)?,
            })
        })?
        .collect()
}

impl Writer {
    pub fn create(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(&format!(
            "PRAGMA page_size = 8192; PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; {SCHEMA} BEGIN;"
        ))?;
        Ok(Self {
            db,
            update: false,
            scanner: LawScanner::new([]),
            laws: LawIndex::default(),
            later: vec![],
            struck: vec![],
            next_law: 1,
            uses: IndexMap::default(),
        })
    }
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        let rows = law_rows(&db)?;
        db.execute_batch("BEGIN")?;
        Ok(Self {
            db,
            update: true,
            scanner: LawScanner::new(rows.iter().map(|r| r.title.as_str())),
            next_law: rows.iter().map(|r| r.id).max().unwrap_or(0) + 1,
            laws: LawIndex::new(rows),
            later: vec![],
            struck: vec![],
            uses: IndexMap::default(),
        })
    }

    pub fn add_laws(&mut self, mut files: Vec<LawFile>) -> Result<()> {
        for f in &mut files {
            for s in [&mut f.title, &mut f.preamble, &mut f.schedules] {
                *s = clean(&signs(s));
            }
            for s in &mut f.sections {
                (s.title, s.text) = (signs(&s.title), signs(&s.text));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for f in &files {
            let year = if f.kind == "constitution" { Some(2072) } else { f.year };
            if f.sections.is_empty() || !seen.insert((law_key(&f.title), year)) {
                continue;
            } // the site lists some Acts under two volumes
            let id = self.next_law;
            self.next_law += 1;
            let amended = re!(r"२०[०-९]{2}[।./-][०-९]{1,2}[।./-][०-९]{1,2}")
                .find_iter(&f.preamble)
                .map(|m| m.as_str().replace(['.', '/', '-'], "।"))
                .max();
            self.db.prepare_cached("INSERT INTO law (id, title, year, kind, volume, page, pdf, certain, amended, preamble, schedules) VALUES (?,?,?,?,?,?,?,?,?,?,?)")?
                .execute(params![id, f.title, year, f.kind, f.volume, f.page, f.pdf, f.certain, amended, f.preamble, f.schedules])?;
            self.laws.add(LawRow { id, title: f.title.clone(), year, text: true, repealed: false, uses: 0 });
            for (i, s) in f.sections.iter().enumerate() {
                self.db
                    .prepare_cached("INSERT INTO section VALUES (?,?,?,?,?,?)")?
                    .execute(params![id, i as i64, s.no, s.title, s.chapter, s.text])?;
                self.db
                    .prepare_cached("INSERT INTO section_fts (rowid, t) VALUES (?,?)")?
                    .execute(params![id * 4096 + i as i64, indexable(&format!("{0} {0} {1}", s.title, s.text))])?;
            }
        }
        self.scanner = LawScanner::new(files.iter().map(|f| f.title.as_str()));
        self.repeals()?;
        // and the old Acts by the names the new ones give them
        let titles: Vec<String> = law_rows(&self.db)?.into_iter().map(|l| l.title).collect();
        self.scanner = LawScanner::new(titles.iter().map(String::as_str));
        Ok(())
    }

    /// New Acts say which old ones they replace, normally in a last section headed खारेजी.
    fn repeals(&mut self) -> Result<()> {
        let all: Vec<(i64, String, String, String, i64)> = self.db
            .prepare("SELECT s.law, s.no, s.title, s.text, COALESCE(l.year, 0) FROM section s JOIN law l ON l.id = s.law WHERE s.text LIKE '%खारेज%'")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_>>()?;
        for (law, no, title, text, year) in all {
            let Some(until) = re!(r"खारेज\s*(?:गरिए|गरिने|हुने|भए)").find(&text)
            else {
                continue;
            };
            if !title.contains("खारेज") && !re!(r"ऐन[^।]{0,60}खारेज\s*गरिए").is_match(&text)
            {
                continue;
            }
            // a list may follow: "देहायका ऐनहरू खारेज गरिएका छन्ः- (क) …"
            let before = &text[..until.start()];
            let list = if before.contains("देहाय") {
                re!(r"\n\([२2]\)").split(&text).next().unwrap_or("")
            } else {
                before
            };
            let mut done = 0;
            for r in self.scanner.scan(list) {
                // The scanner takes "पारिश्रमिक र सुविधा सम्बन्धी ऐन" to begin after the र. Here nothing else can come before a title.
                let lead = re!(r"^[\s,।]*(?:\([^)]{1,4}\)\s*)*(?:(?:र|तथा|एवं)\s+)?")
                    .replace(&list[done..r.start], "")
                    .into_owned();
                let title = if re!(r"^[\x{0900}-\x{0963}\s(),]+$").is_match(&lead)
                    && !re!("देहाय|ऐन|अध्यादेश").is_match(&lead)
                {
                    format!("{lead}{}", r.law)
                } else {
                    r.law.clone()
                };
                done = r.stop;
                let Some(was) =
                    r.year.filter(|y| r.sections.is_empty() && (*y < year || *y == year && r.law.contains("अध्यादेश")))
                else {
                    continue;
                };
                // "भूमि सम्बन्धी ऐन, २०२१ को परिच्छेद ९क. खारेज" takes out one chapter, not the Act
                if re!(r"^\s*(?:को|मा|का|बमोजिम|अन्तर्गत)").is_match(&list[r.stop..])
                {
                    continue;
                }
                let id = self.law_id(&title, Some(was))?;
                self.db.execute(
                    "UPDATE law SET repealed_by = ?, repealed_in = ? WHERE id = ? AND repealed_by IS NULL",
                    params![law, no, id],
                )?;
            }
        }
        Ok(())
    }

    fn law_id(&mut self, title: &str, year: Option<i64>) -> Result<i64> {
        let wanted = LawRef { law: title.to_owned(), year, ..Default::default() };
        if let Some(found) = self.laws.find(&wanted, None, None) {
            return Ok(found.id);
        }
        let id = self.next_law;
        self.next_law += 1;
        self.db
            .prepare_cached("INSERT INTO law (id, title, year) VALUES (?,?,?)")?
            .execute(params![id, title, year])?;
        self.laws.add(LawRow { id, title: title.to_owned(), year, text: false, repealed: false, uses: 0 });
        Ok(id)
    }

    /// False if there was no judgment to add.
    pub fn add_decision(&mut self, d: Decision) -> Result<bool> {
        let Some(p) = prepare(&self.scanner, d) else { return Ok(false) };
        self.add_prepared(&p)?;
        Ok(true)
    }

    pub fn add_prepared(&mut self, p: &Prepared) -> Result<()> {
        let d = &p.d;
        for (para, r, kind) in &p.cites {
            self.db.prepare_cached("INSERT INTO cite VALUES (?,?,?,?,NULL,?,?,?,?,?)")?.execute(params![
                d.id,
                para,
                r.start as i64,
                r.stop as i64,
                r.number,
                r.year,
                r.first_page(),
                r.pin,
                kind.name()
            ])?;
        }
        self.struck.extend(p.struck.iter().map(|(para, at, no)| (d.id, *para, *at, no.clone())));
        for (row, text) in &p.index {
            self.db.prepare_cached("INSERT INTO para_fts (rowid, t) VALUES (?,?)")?.execute(params![row, text])?;
            for w in text.split(' ').filter(|w| len(w) > 2) {
                match self.uses.get_mut(w) {
                    Some(n) => *n += 1,
                    None => {
                        self.uses.insert(w.to_owned(), 1);
                    }
                }
            }
        }
        self.law_refs(d.id, d.decided, &p.laws)?;
        for name in &d.judges {
            self.db.prepare_cached("INSERT OR IGNORE INTO judge VALUES (?,?,?)")?.execute(params![
                judge_key(name),
                name,
                d.id
            ])?;
        }
        self.db.prepare_cached("INSERT INTO decision (id, number, year, volume, month, issue, decided, bench, field, subject, petitioner, respondent, sides, case_no, judges, repaired, lead, body) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")?
            .execute(params![
                d.id, d.number, d.year, d.volume, d.month, d.issue, d.decided.map(Bs::iso), d.bench, field_of(&d.subject, &d.case_no), d.subject, d.petitioner, d.respondent,
                format!("{}\n{}", short_party(&d.petitioner), short_party(&d.respondent)), d.case_no.join("; "), d.judges.join("\n"), d.repaired, d.headnotes.first().map(|h| &h.0), p.body,
            ])?;
        Ok(())
    }

    fn law_refs(&mut self, decision: i64, when: Option<Bs>, refs: &[(i64, Part, LawRef)]) -> Result<()> {
        let (mut named, mut at) = (None, None);
        for (para, part, r) in refs {
            if at.replace(*para) != Some(*para) {
                named = still_named(named, when);
            }
            let constitution = is_constitution(&r.law);
            if !self.update && r.year.is_none() && !constitution {
                self.later.push((decision, when, *para, *part, r.clone()));
                continue;
            }
            let law = self.laws.find(r, when, named).cloned();
            if constitution {
                named = law.as_ref().and_then(|l| l.year).or(named);
            }
            let target = match (law, r.year) {
                (Some(l), _) => l.id,
                (None, _) if constitution => self.constitution(r, when, named)?,
                (None, Some(_)) => self.law_id(&r.law, r.year)?,
                _ => continue,
            };
            self.law_ref(target, decision, *para, *part, &r.sections)?;
        }
        Ok(())
    }
    fn law_ref(&self, law: i64, decision: i64, para: i64, part: Part, sections: &[String]) -> Result<()> {
        let whole = [String::new()];
        for s in if sections.is_empty() { &whole[..] } else { sections } {
            self.db.prepare_cached("INSERT OR IGNORE INTO law_ref VALUES (?,?,?,?,?)")?.execute(params![
                law,
                s,
                decision,
                para,
                part.name()
            ])?;
        }
        Ok(())
    }
    fn undated(&mut self) -> Result<()> {
        self.db.execute_batch(
            "UPDATE law SET cited = (SELECT COUNT(DISTINCT decision) FROM law_ref WHERE law = law.id)",
        )?;
        self.laws = LawIndex::new(law_rows(&self.db)?);
        for (decision, when, para, part, r) in std::mem::take(&mut self.later) {
            if let Some(law) = self.laws.find(&r, when, None) {
                self.law_ref(law.id, decision, para, part, &r.sections)?;
            }
        }
        Ok(())
    }

    fn constitution(&mut self, r: &LawRef, when: Option<Bs>, named: Option<i64>) -> Result<i64> {
        for y in [2015, 2019, 2047, 2063, 2072] {
            self.law_id(constitution_title(y), Some(y))?;
        }
        match self.laws.find(r, when, named) {
            Some(l) => Ok(l.id),
            None => self.law_id("नेपालको संविधान", Some(2072)),
        }
    }

    /// "मालपोत ऐन" found alone and with a stray word in front are one Act, if the year agrees. "गुठी संस्थान ऐन" and "संस्थान ऐन" are two.
    fn merge_laws(&self) -> Result<()> {
        struct Row {
            id: i64,
            key: String,
            text: bool,
            uses: i64,
        }
        let mut years: IndexMap<i64, Vec<Row>> = IndexMap::new();
        let mut naming: FxHashSet<String> = FxHashSet::default();
        let mut q = self.db.prepare("SELECT l.id, l.title, l.year, l.pdf IS NOT NULL OR l.repealed_by IS NOT NULL, COUNT(r.law) FROM law l LEFT JOIN law_ref r ON r.law = l.id WHERE l.year IS NOT NULL GROUP BY l.id")?;
        for row in q.query_map([], |r| Ok((r.get(2)?, r.get::<_, String>(1)?, r.get(0)?, r.get(3)?, r.get(4)?)))? {
            let (year, title, id, text, uses) = row?;
            if text {
                naming.extend(title.split_whitespace().map(law_key).filter(|w| len(w) > 2));
            }
            years.entry(year).or_default().push(Row { id, key: law_key(&title), text, uses });
        }
        naming.extend(
            ["चियाबगान", "प्राधिकरण", "लिमिटेड", "निकाय", "परिषद्", "विश्वविद्यालय", "क्याम्पस", "क्षेत्रीय", "अञ्चल"]
                .map(law_key),
        );
        for w in [
            "नेपाल",
            "फैसला",
            "आदेश",
            "निर्णय",
            "मुद्दा",
            "कानून",
            "सम्बन्धी",
            "लागि",
            "तथा",
            "भएको",
            "गर्ने",
            "गरेको",
            "व्यक्ति",
            "अधिकार",
            "सरकार",
        ] {
            naming.remove(&law_key(w));
        }
        for mut list in years.into_values() {
            list.sort_by_key(|r| (!r.text, -r.uses));
            let mut kept: Vec<Row> = Vec::new();
            for i in 0..list.len() {
                let r = &list[i];
                let front = |k: &Row| r.key.strip_suffix(&k.key).map(|f| f.trim_end_matches("को").to_owned());
                let into = kept
                    .iter()
                    .filter(|k| front(k).is_some())
                    .max_by_key(|k| k.key.len())
                    .filter(|k| front(k).is_some_and(|f| !naming.iter().any(|w| f.ends_with(w.as_str()))))
                    .map(|k| k.id)
                    // cut short in front: only if there's one it can be
                    .or_else(|| {
                        let mut whole =
                            list.iter().filter(|k| k.key != r.key && (k.text || k.uses > 2) && k.key.ends_with(&r.key));
                        whole
                            .next()
                            .filter(|_| whole.next().is_none() && !kept.iter().any(|k| k.key == r.key))
                            .map(|k| k.id)
                    })
                    .filter(|id| !r.text && kept.iter().any(|k| k.id == *id));
                let Some(into) = into else {
                    kept.push(Row { id: r.id, key: r.key.clone(), text: r.text, uses: r.uses });
                    continue;
                };
                self.db.execute(
                    "INSERT OR IGNORE INTO law_ref SELECT ?, section, decision, para, part FROM law_ref WHERE law = ?",
                    params![into, r.id],
                )?;
                self.db.execute("DELETE FROM law_ref WHERE law = ?", [r.id])?;
                self.db.execute("DELETE FROM law WHERE id = ?", [r.id])?;
            }
        }
        Ok(())
    }

    /// The Codes of 2074 took over from the Muluki Ain on 1 Bhadra 2075, and each constitution from the last.
    fn successors(&self) -> Result<()> {
        let id = |title: &str, year: i64| {
            self.db
                .query_row("SELECT id FROM law WHERE title = ? AND year = ?", params![title, year], |r| {
                    r.get::<_, i64>(0)
                })
                .optional()
        };
        let (Some(civil), Some(criminal), Some(procedure), Some(constitution)) = (
            id("मुलुकी देवानी संहिता", 2074)?,
            id("मुलुकी अपराध संहिता", 2074)?,
            id("मुलुकी देवानी कार्यविधि संहिता", 2074)?,
            id("नेपालको संविधान", 2072)?,
        ) else {
            return Ok(());
        };
        let old: Vec<(i64, String)> = self.db
            .prepare("SELECT id, title FROM law WHERE year <= 2063 AND pdf IS NULL AND (title LIKE 'मुलुकी ऐन%' OR title LIKE '%संविधान%' OR title LIKE '%शासन विधान%')")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_>>()?;
        for (id, title) in old {
            if !title.contains("मुलुकी") && !is_constitution(&title) && !title.ends_with("विधान")
            {
                continue;
            }
            let by = if !title.contains("मुलुकी") {
                constitution
            } else if title.contains("अदालती") {
                procedure
            } else if re!("ज्यान|चोरी|करणी|कीर्ते|किर्ते|ठगी|कुटप[िी]ट|लुटप[िी]ट|आगो|[बव]ेइज्जती|बेच्ने|दण्ड सजाय").is_match(&title)
            {
                criminal
            } else {
                civil
            };
            self.db.execute("UPDATE law SET repealed_by = ? WHERE id = ? AND repealed_by IS NULL", params![by, id])?;
        }

        // An Act replaced by a later one of the same name. The other way round it's a slip: there's no "प्रमाण ऐन, २०४८".
        let mut rows = law_rows(&self.db)?;
        rows.retain(|l| re!("(?:ऐन|नियमावली)$").is_match(&l.title));
        let mut most: FxHashMap<String, i64> = FxHashMap::default();
        for l in &rows {
            let e = most.entry(law_key(&l.title)).or_default();
            *e = (*e).max(l.uses);
        }
        // rules mostly have no text here, so there it's enough that the year is no slip
        let known = |l: &LawRow| l.text || l.title.ends_with("नियमावली") && is_real(l, most[&law_key(&l.title)]);
        let all: Vec<(i64, String, i64, bool)> =
            rows.iter().filter_map(|l| Some((l.id, l.title.clone(), l.year?, known(l)))).collect();
        let mut newest: FxHashMap<String, (i64, i64)> = FxHashMap::default();
        for (id, title, year, _) in all.iter().filter(|l| l.3) {
            let e = newest.entry(law_key(title)).or_insert((*year, *id));
            *e = (*e).max((*year, *id));
        }
        // and those that went into a law of another name
        let moved: Vec<(String, i64)> = [
            ("करार ऐन", "मुलुकी देवानी संहिता"),
            ("करारसम्बन्धी ऐन", "मुलुकी देवानी संहिता"),
            ("सरकारी मुद्दासम्बन्धी ऐन", "मुलुकी फौजदारी कार्यविधि संहिता"),
            ("कोर्ट फी ऐन", "मुलुकी देवानी कार्यविधि संहिता"),
            ("न्याय प्रशासन सुधार ऐन", "न्याय प्रशासन ऐन"),
            ("मध्यस्थ ऐन", "मध्यस्थता ऐन"),
            ("वाणिज्य बैंक ऐन", "बैङ्क तथा वित्तीय संस्था सम्बन्धी ऐन"),
            ("कारखानामा काम गर्ने मजदूर सम्बन्धी ऐन", "श्रम ऐन"),
            ("नगरपालिका ऐन", "स्थानीय सरकार सञ्चालन ऐन"),
            ("नगरपञ्चायत ऐन", "स्थानीय सरकार सञ्चालन ऐन"),
            ("गाउँ पञ्चायत ऐन", "स्थानीय सरकार सञ्चालन ऐन"),
            ("जिल्ला पञ्चायत ऐन", "स्थानीय सरकार सञ्चालन ऐन"),
        ]
        .into_iter()
        .filter_map(|(old, new)| {
            let by = all
                .iter()
                .filter(|l| l.3 && law_key(&l.1) == law_key(new))
                .max_by_key(|l| l.2)
                .map(|l| l.0)
                .or_else(|| id(new, 2074).ok().flatten())?;
            Some((law_key(old), by))
        })
        .collect();
        let year_of = |law: i64| all.iter().find(|l| l.0 == law).map_or(2074, |l| l.2);
        let texts: std::collections::HashSet<i64> = rows.iter().filter(|l| l.text).map(|l| l.id).collect();
        for (id, title, year, _) in all.iter().filter(|l| !texts.contains(&l.0)) {
            let key = law_key(title);
            let by =
                newest.get(&key).copied().or_else(|| moved.iter().find(|m| m.0 == key).map(|m| (year_of(m.1), m.1)));
            if let Some((_, by)) = by.filter(|b| b.0 > *year) {
                self.db
                    .execute("UPDATE law SET repealed_by = ? WHERE id = ? AND repealed_by IS NULL", params![by, id])?;
            }
        }
        Ok(())
    }

    /// Point every citation at a decision: by number first, else by the year and page other judgments give for it.
    fn resolve(&self) -> Result<()> {
        let mut by_number: FxHashMap<i64, Vec<(i64, Option<i64>)>> = FxHashMap::default();
        let mut q = self.db.prepare("SELECT number, id, year FROM decision WHERE number IS NOT NULL")?;
        for row in q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))? {
            let (number, d) = row?;
            by_number.entry(number).or_default().push(d);
        }
        let open: Vec<(i64, i64, Option<i64>)> = self
            .db
            .prepare("SELECT rowid, number, year FROM cite WHERE target IS NULL AND number IS NOT NULL")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_>>()?;
        for (row, number, year) in open {
            let Some(options) = by_number.get(&number) else { continue };
            let (id, its) = *options.iter().find(|o| o.1 == year).unwrap_or(&options[0]);
            // a number whose year is far off is a typing mistake in one or the other: don't guess
            if year.zip(its).is_none_or(|(a, b)| (a - b).abs() <= 1) {
                self.db.prepare_cached("UPDATE cite SET target = ? WHERE rowid = ?")?.execute([id, row])?;
            }
        }
        self.db.execute_batch("
            CREATE TEMP TABLE place AS SELECT year, page, MIN(target) AS target FROM cite WHERE target IS NOT NULL AND year IS NOT NULL AND page IS NOT NULL
              GROUP BY year, page HAVING COUNT(DISTINCT target) = 1;
            UPDATE cite SET target = (SELECT target FROM place p WHERE p.year = cite.year AND p.page = cite.page)
              WHERE target IS NULL AND number IS NULL AND page IS NOT NULL;
            DROP TABLE place;")
    }

    fn strike(&self) -> Result<()> {
        if !self.struck.is_empty() {
            let mut by_case: FxHashMap<String, Vec<i64>> = FxHashMap::default();
            for row in self
                .db
                .prepare("SELECT id, case_no FROM decision WHERE case_no != ''")?
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            {
                let (id, cases) = row?;
                for no in cases.split(';') {
                    by_case.entry(case_key(no)).or_default().push(id);
                }
            }
            for (source, para, (start, stop), no) in &self.struck {
                // two judgments under one number: don't guess
                let Some(&[target]) = by_case.get(no).map(Vec::as_slice) else { continue };
                if target == *source {
                    continue;
                }
                self.db.execute(
                    "INSERT INTO cite SELECT ?,?,?,?,id,number,year,NULL,NULL,'overruled' FROM decision WHERE id = ?",
                    params![source, para, *start as i64, *stop as i64, target],
                )?;
            }
        }
        // the list of precedents relied on includes the ones a judgment turned down
        for t in [Treatment::Overruled, Treatment::Disagreed, Treatment::Distinguished] {
            self.db.execute("UPDATE cite SET treatment = ?1 WHERE para < 0 AND treatment = 'followed' AND EXISTS (SELECT 1 FROM cite c WHERE c.source = cite.source AND c.target = cite.target AND c.para >= 0 AND c.treatment = ?1)", [t.name()])?;
        }
        Ok(())
    }

    /// Returns a line that says what's in it.
    pub fn finish(mut self) -> Result<String> {
        self.resolve()?;
        self.strike()?;
        if !self.update {
            self.merge_laws()?;
            self.undated()?;
            self.successors()?;
        }
        let db = &self.db;
        db.execute_batch("
            UPDATE decision SET cited = (SELECT COUNT(DISTINCT source) FROM cite WHERE target = decision.id AND source != decision.id AND treatment != 'argued');
            UPDATE decision SET trouble = NULL;
            DELETE FROM law WHERE pdf IS NULL AND repealed_by IS NULL AND (SELECT COUNT(DISTINCT decision) FROM law_ref WHERE law = law.id) < 3;
            DELETE FROM law_ref WHERE law NOT IN (SELECT id FROM law);
            UPDATE law SET cited = (SELECT COUNT(DISTINCT decision) FROM law_ref WHERE law = law.id);")?;
        for t in [Treatment::Overruled, Treatment::Disagreed, Treatment::Distinguished] {
            db.execute("UPDATE decision SET trouble = ?1 WHERE id IN (SELECT target FROM cite WHERE treatment = ?1 AND source != target) AND trouble IS NULL", [t.name()])?;
        }
        for (w, n) in &self.uses {
            if (*n > 2 || self.update) && has_nepali(w) {
                db.prepare_cached(
                    "INSERT INTO word VALUES (?,?,?) ON CONFLICT (stem) DO UPDATE SET uses = uses + excluded.uses",
                )?
                .execute(params![w, skeleton(&romanize(w)), n])?;
            }
        }
        let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0));
        let now =
            time::OffsetDateTime::now_utc().format(&time::format_description::well_known::Rfc3339).unwrap_or_default();
        for (k, v) in [
            ("version", VERSION.to_string()),
            ("built", now),
            ("last", count("SELECT MAX(id) FROM decision")?.to_string()),
        ] {
            db.execute("INSERT OR REPLACE INTO meta VALUES (?,?)", [k, &v])?;
        }
        db.execute_batch("COMMIT")?;
        if !self.update {
            db.execute_batch("INSERT INTO para_fts(para_fts) VALUES ('optimize'); INSERT INTO section_fts(section_fts) VALUES ('optimize'); ANALYZE; VACUUM;")?;
        }
        Ok(format!(
            "{} decisions, {} laws, {} sections, {} citations, {} resolved, {} law references",
            count("SELECT COUNT(*) FROM decision")?,
            count("SELECT COUNT(*) FROM law WHERE pdf IS NOT NULL")?,
            count("SELECT COUNT(*) FROM section")?,
            count("SELECT COUNT(*) FROM cite")?,
            count("SELECT COUNT(*) FROM cite WHERE target IS NOT NULL")?,
            count("SELECT COUNT(*) FROM law_ref")?,
        ))
    }
}
