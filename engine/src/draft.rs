//! Checks a draft against the library: does each precedent exist, is it the one described, is it still followed, are the
//! quoted words in it, and is the Act still in force.
//!
//! Findings are codes with values, not sentences. The interface words them in Nepali or English.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::align::{Found, Match, Op, locate};
use crate::cite::{LawRef, Precedent, leading_number, precedents};
use crate::laws::is_constitution;
use crate::library::{Card, Citing, LawCard, Library, Passage, Traced, clip, marks_in};
use crate::query::{Term, distance};
use crate::schema::Part;
use crate::text::{
    Mark, fold, head, is_digit, is_nepali, len, look, number, re, romanize, skeleton, stem, tail, terms, unit_marks,
    units, words,
};
use crate::treatment::Treatment;
use crate::{cores, each};

/// Worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Bad,
    Warn,
    Note,
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    Missing,
    NumberYear,
    TooNew,
    Year,
    Issue,
    Parties,
    Pin,
    Overruled,
    Disagreed,
    Referred,
    Distinguished,
    Ambiguous,
    NoNumber,
    QuoteExact,
    QuoteSpelling,
    QuoteChanged,
    QuoteMissing,
    QuoteElsewhere,
    QuoteArgument,
    QuoteSeparate,
    QuotePin,
    QuoteSource,
    LawUnknown,
    LawYear,
    LawRepealed,
    SectionMissing,
    SectionChanged,
    /// There may be such a section, but not in the library.
    SectionUnread,
}

/// The words in the library that a finding rests on.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub card: Option<Card>,
    pub slot: Option<Part>,
    pub idx: usize,
    pub n: Option<i64>,
    pub text: String,
    pub found: Found,
}
impl From<Traced> for Source {
    fn from(t: Traced) -> Self {
        Self { card: Some(t.card), slot: Some(t.slot), idx: t.idx, n: t.n, text: t.text, found: t.found }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    pub code: Code,
    pub level: Level,
    pub values: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Citing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}
impl Finding {
    const fn new(code: Code, level: Level, values: Value) -> Self {
        Self { code, level, values, by: None, source: None }
    }
    fn from_source(code: Code, level: Level, values: Value, source: impl Into<Source>) -> Self {
        Self { source: Some(source.into()), ..Self::new(code, level, values) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Precedent,
    Law,
    Quote,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SectionText {
    pub no: String,
    pub title: String,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub start: usize,
    pub stop: usize,
    pub text: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub start: usize,
    pub stop: usize,
    pub text: String,
    pub level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    /// When a citation fits more than one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Card>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub law: Option<LawCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<SectionText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<Quote>,
    /// All quotations attached to this citation, when more than one is quoted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quotes: Vec<Quote>,
    /// The closest thing the decision says to what the draft claims.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support: Option<Passage>,
    pub findings: Vec<Finding>,
}
impl Item {
    fn new(kind: Kind, start: usize, stop: usize, text: &str) -> Self {
        Self {
            kind,
            start,
            stop,
            text: text.to_owned(),
            level: Level::Ok,
            card: None,
            options: vec![],
            law: None,
            section: None,
            quote: None,
            quotes: vec![],
            support: None,
            findings: vec![],
        }
    }
    fn has(&self, code: Code) -> bool {
        self.findings.iter().any(|f| f.code == code)
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Counts {
    pub bad: usize,
    pub warn: usize,
    pub note: usize,
    pub ok: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub text: String,
    pub items: Vec<Item>,
    pub counts: Counts,
    /// The file's text is scrambled, so citations may have been missed.
    #[serde(default)]
    pub damaged: bool,
}

/// Quoted runs of five words or more. Shorter ones are names and terms.
fn quotes(text: &str) -> Vec<Quote> {
    re!("[“„]([^“”„\"]{15,})[”“\"]|(?:^|[\\s(])\"([^\"\\s][^\"]{15,})\"|‘‘([^’]{15,})’’|‘([^‘’]{25,})’|«([^«»]{15,})»|<<([^<>]{15,})>>|(?:^|[\\s(])''([^']{15,})''|(?:^|[\\s(])'([^'\\n]{25,})'").captures_iter(text)
        .filter_map(|c| c.iter().skip(1).flatten().next())
        .filter(|m| words(m.as_str()).nth(4).is_some() && !m.as_str().contains("\n\n\n"))
        .map(|m| Quote { start: m.start(), stop: m.end(), text: m.as_str().to_owned() }).collect()
}

/// The citations a quotation may belong to, the likeliest first: normally one in the same sentence, on either side.
fn owners(text: &str, q: &Quote, refs: &[Mark]) -> Vec<usize> {
    let mut near = Vec::new();
    let reach = 260;
    for (i, &(start, stop)) in refs.iter().enumerate() {
        if start < q.stop && q.start < stop {
            continue;
        } // part of what is quoted
        let after = start >= q.stop;
        let gap = if after {
            &text[q.stop..start]
        } else if stop <= q.start {
            &text[stop..q.start]
        } else {
            ""
        };
        if gap.len() > 4 * reach {
            continue;
        }
        let stops = look!(r"।(?!\s*[०-९0-9])|\n\s*\n").find_iter(gap).count();
        // "क मा “…” भनी र ख मा “…”": the words belong to क
        let turn = if after {
            if re!(r"(?:^|\s)(?:र|तथा|एवं|त्यस्तै|यस्तै|साथै|त्यसैगरी)\s").is_match(gap)
            {
                60
            } else {
                0
            }
        } else if re!(r"(?:मा|ले|अनुसार)[\s,:–-]*[“\x22‘]*$").is_match(gap) {
            0
        } else {
            15
        };
        let distance = len(gap) + stops * 90 + turn;
        if stops < 2 && distance < reach {
            near.push((distance, i));
        }
    }
    near.sort_unstable();
    near.into_iter().map(|n| n.1).collect()
}

enum Ref {
    Precedent(Precedent),
    Law(LawRef),
}
impl Ref {
    const fn place(&self) -> Mark {
        match self {
            Self::Precedent(r) => (r.start, r.stop),
            Self::Law(r) => (r.start, r.stop),
        }
    }
}

pub fn check(lib: &Library, text: &str) -> Report {
    let mut all: Vec<Ref> = precedents(text).into_iter().map(Ref::Precedent).collect();
    let taken: Vec<Mark> = all.iter().map(Ref::place).collect();
    all.extend(
        lib.scan_laws(text).into_iter().filter(|l| !taken.iter().any(|r| l.start < r.1 && r.0 < l.stop)).map(Ref::Law),
    );
    all.sort_by_key(|r| r.place().0);
    let places: Vec<Mark> = all.iter().map(Ref::place).collect();

    let mut items: Vec<Item> = all
        .iter()
        .enumerate()
        .map(|(i, r)| match r {
            Ref::Precedent(r) => precedent(
                lib,
                text,
                r,
                (if i > 0 { places[i - 1].1 } else { 0 }, places.get(i + 1).map_or(text.len(), |p| p.0)),
            ),
            Ref::Law(r) => law(lib, text, r),
        })
        .collect();

    // Finding where a quotation comes from is the slow part, so they're traced side by side.
    let quotes = quotes(text);
    let traced = each(&quotes, cores(), |q| {
        let compare = |at: usize| match &all[at] {
            Ref::Precedent(r) => quoted(
                lib,
                &items[at],
                &Precedent { pin: r.pin.or_else(|| pin_after(text, q)), ..r.clone() },
                q,
                credit(text, q, places[at]),
            ),
            Ref::Law(r) => law_quote(lib, text, r, &items[at], q).into_iter().collect(),
        };
        let near = owners(text, q, &places);
        // "नि.नं. ७९१५ मा प्रमाण ऐनको दफा ५४ को व्याख्या गर्दै “…”": the nearest isn't always the one quoted
        let is_from = |found: &Vec<Finding>| {
            found.first().is_some_and(|f| {
                matches!(f.code, Code::QuoteExact | Code::QuoteSpelling | Code::QuoteChanged | Code::SectionChanged)
            })
        };
        let Some(&first) = near.first() else {
            return (
                None,
                lib.trace(&q.text, None, 1)
                    .into_iter()
                    .next()
                    .filter(|t| t.found.score > 0.8)
                    .map(|t| {
                        Finding::from_source(
                            Code::QuoteSource,
                            Level::Note,
                            json!({ "number": t.card.number, "pin": t.n }),
                            t,
                        )
                    })
                    .into_iter()
                    .collect(),
            );
        };
        let found = compare(first);
        if is_from(&found) {
            return (Some(first), found);
        }
        // Another judgment only if the two are cited together: "क मा “…” र ख मा “…”" says which is whose.
        let together = |a: usize, b: usize| {
            let (a, b) = (places[a.min(b)].1, places[a.max(b)].0);
            b < a + 60 && !text[a..b].contains(['“', '”', '"', '‘', '’', '«'])
        };
        let other = |at: &&usize| {
            std::mem::discriminant(&all[**at]) != std::mem::discriminant(&all[first]) || together(**at, first)
        };
        if let Some((at, better)) =
            near.iter().skip(1).filter(other).take(2).map(|&at| (at, compare(at))).find(|(_, f)| is_from(f))
        {
            return (Some(at), better);
        }
        // in none of them: say so of a judgment rather than of an Act it was explaining
        let at = if found.is_empty() {
            near.iter().copied().find(|&at| matches!(all[at], Ref::Precedent(_))).unwrap_or(first)
        } else {
            first
        };
        (Some(at), if at == first { found } else { compare(at) })
    });
    let mut loose = Vec::new();
    let mut in_precedent_quote: Vec<Mark> = Vec::new();
    for (q, (at, found)) in quotes.into_iter().zip(traced) {
        if let Some(at) = at {
            if matches!(all[at], Ref::Precedent(_)) && !found.iter().any(|f| f.code == Code::QuoteMissing) {
                in_precedent_quote.push((q.start, q.stop));
            }
            items[at].findings.extend(found);
            items[at].quotes.push(q.clone());
            items[at].quote.get_or_insert(q);
        } else if let Some(source) = found.first().and_then(|f| f.source.as_ref()) {
            let mut item = Item::new(Kind::Quote, q.start, q.stop, &q.text);
            item.card.clone_from(&source.card);
            item.findings = found;
            item.quotes.push(q.clone());
            item.quote = Some(q);
            loose.push(item);
        }
    }

    for (item, &place) in items.iter_mut().zip(&places) {
        if let (Kind::Precedent, Some(card), None) = (item.kind, &item.card, &item.quote) {
            item.support = support(lib, card.id, &claim(text, place));
        }
    }
    // Historical laws named inside a verbatim quote from a judgment are the court's words, not the draft's citation.
    items.retain(|i| i.kind != Kind::Law || !in_precedent_quote.iter().any(|&(a, b)| a <= i.start && i.stop <= b));
    flag_repeal_once(&mut items);
    items.append(&mut loose);
    items.sort_by_key(|i| i.start);

    let mut counts = Counts::default();
    for i in &mut items {
        i.level = i.findings.iter().map(|f| f.level).min().unwrap_or(Level::Ok);
        *match i.level {
            Level::Bad => &mut counts.bad,
            Level::Warn => &mut counts.warn,
            Level::Note => &mut counts.note,
            Level::Ok => &mut counts.ok,
        } += 1;
        (i.start, i.stop) = (units(text, i.start), units(text, i.stop));
        if let Some(q) = &mut i.quote {
            (q.start, q.stop) = (units(text, q.start), units(text, q.stop));
        }
        for q in &mut i.quotes {
            (q.start, q.stop) = (units(text, q.start), units(text, q.stop));
        }
    }
    Report { text: text.to_owned(), items, counts, damaged: false }
}

// --- precedents ---

/// `around`: where the citation before this one ends and the one after it starts.
fn precedent(lib: &Library, text: &str, r: &Precedent, around: Mark) -> Item {
    let mut item = Item::new(Kind::Precedent, r.start, r.stop, &text[r.start..r.stop]);
    // "नि.नं. ७९१५१" is 7915 with a footnote mark, if that's what the year says
    let of_year = |n: i64| {
        r.year.is_some()
            && lib.resolve(Some(n), r.year, None).iter().any(|id| lib.card(*id).is_some_and(|c| c.year == r.year))
    };
    let marked = r
        .number
        .filter(|n| *n > 9999 && !of_year(*n))
        .and_then(|n| [n / 10, n / 100].into_iter().find(|n| *n > 999 && of_year(*n)));
    let r = &Precedent { number: marked.or(r.number), ..r.clone() };
    let mut ids = lib.resolve(r.number, r.year, r.page.as_deref());
    if let Some(issue) = r.issue.as_ref().filter(|_| ids.len() > 1) {
        let same: Vec<i64> =
            ids.iter().copied().filter(|id| lib.card(*id).is_some_and(|c| same_issue(issue, &c.issue))).collect();
        if !same.is_empty() {
            ids = same;
        }
    }
    let Some(mut card) = ids.first().and_then(|id| lib.card(*id)) else {
        item.findings.push(match r.number {
            None => Finding::new(Code::NoNumber, Level::Note, json!({ "year": r.year })),
            Some(n) if n > lib.last_number => {
                let old = r.year.is_some_and(|y| y < lib.last_year);
                Finding::new(
                    if old { Code::NumberYear } else { Code::TooNew },
                    if old { Level::Bad } else { Level::Note },
                    json!({ "number": n, "year": r.year, "last": lib.last_number, "actual": lib.last_year }),
                )
            }
            Some(n) => match (r.year, lib.year_near(n)) {
                (Some(y), Some(near)) if (y - near).abs() > 1 => {
                    Finding::new(Code::NumberYear, Level::Bad, json!({ "number": n, "year": y, "actual": near }))
                }
                _ => Finding::new(Code::Missing, Level::Warn, json!({ "number": n })),
            },
        });
        return item;
    };
    let mut say = Vec::new();
    let said = names_near(text, r, around);
    let near: Vec<[Names; 2]> = said.iter().map(|s| [names(lib, &s[0]), names(lib, &s[1])]).collect();
    let named = |c: &Card| match agree(c, &near) {
        (0, 0) => tally(said.iter().map(|s| [spelt(lib, c, &s[0]), spelt(lib, c, &s[1])])),
        found => found,
    };
    if ids.len() > 1 {
        item.options = ids.iter().filter_map(|id| lib.card(*id).cloned()).collect();
        match ids.iter().filter_map(|id| lib.card(*id)).find(|c| matches!(named(c), (1.., 0))) {
            Some(one) => card = one,
            None => say.push(Finding::new(Code::Ambiguous, Level::Note, json!({ "number": r.number }))),
        }
    }
    if let (Some(y), Some(actual)) = (r.year, card.year)
        && y != actual
    {
        say.push(Finding::new(Code::Year, Level::Bad, json!({ "number": r.number, "year": y, "actual": actual })));
    }
    if let Some(issue) = &r.issue
        && !card.issue.is_empty()
        && r.year == card.year
        && !same_issue(issue, &card.issue)
    {
        say.push(Finding::new(Code::Issue, Level::Warn, json!({ "issue": issue, "actual": card.issue })));
    }
    let (right, wrong) = named(card);
    if wrong > 0 {
        // "नि.नं. २९०९" for 2809
        let digits = |n: i64| {
            let mut d = n.to_string().into_bytes();
            d.sort_unstable();
            d
        };
        let alike = |c: &Card| {
            c.year == r.year
                || c.number
                    .zip(r.number)
                    .is_some_and(|(a, b)| distance(&a.to_string(), &b.to_string()) < 2 || digits(a) == digits(b))
        };
        let other = between(lib, &near).filter(|c| c.id != card.id && alike(c));
        let level = if right > 0 { Level::Note } else { Level::Warn };
        say.push(Finding::new(Code::Parties, level, json!({ "actual": card.sides.join(" वि. "), "number": other.as_ref().and_then(|c| c.number), "year": other.and_then(|c| c.year) })));
    }
    if let Some(pin) = r.pin {
        let last = lib.last_para(card.id);
        if last > 0 && pin > last {
            say.push(Finding::new(Code::Pin, Level::Bad, json!({ "pin": pin, "last": last })));
        }
    }
    let later = lib.cited_by(card.id); // worst first
    if let Some(by) = later.first() {
        let count = later.iter().filter(|c| c.treatment == by.treatment).count();
        let found = match by.treatment {
            Treatment::Overruled => Some((Code::Overruled, Level::Bad)),
            Treatment::Disagreed => Some((Code::Disagreed, Level::Warn)),
            Treatment::Referred => Some((Code::Referred, Level::Note)),
            Treatment::Distinguished => Some((Code::Distinguished, Level::Note)),
            _ => None,
        };
        if let Some((code, level)) = found {
            say.push(Finding {
                by: Some(by.clone()),
                ..Finding::new(code, level, json!({ "number": by.card.number, "year": by.card.year, "count": count }))
            });
        }
    }
    item.card = Some(card.clone());
    item.findings = say;
    item
}

fn same_issue(a: &str, b: &str) -> bool {
    let parts = |s: &str| {
        s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(str::to_owned).collect::<Vec<_>>()
    };
    let b = parts(b);
    parts(a).iter().any(|x| b.contains(x))
}

/// Words beside a party's name that don't tell one party from another. Half the cases are against the same few offices.
static TITLES: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "निवेदक पुनरावेदक वादी प्रतिवादी विपक्षी प्रत्यर्थी अधिवक्ता श्री श्रीमती समेत जम्मा नेपाल सरकार मुद्दा भएको को उत्प्रेषण र मा भन्ने जाहेर जाहेरी कार्यालय मन्त्रालय विभाग अदालत जिल्ला \
    मन्त्री प्रधानमन्त्री मन्त्रिपरिषद मन्त्रिपरिषद् मन्त्रीपरिषद मन्त्रीपरिषद् परिषद परिषद् सचिवालय गृह शाही अञ्चल क्षेत्रीय केन्द्रीय प्रशासन प्रहरी आयोग समिति निगम संस्थान प्रा लि लिमिटेड नगर नगरपालिका महानगरपालिका \
    काठमाडौं काठमाण्डौं सिंहदरबार प्रधान शाखा वारेस छोरा".split_whitespace().map(stem).collect()
});

/// "… “उद्धृत अंश” (प्रकरण नं. ५)"
fn pin_after(text: &str, q: &Quote) -> Option<i64> {
    re!("^[”\"’'»>]*\\s*(?:भनी\\s*|भन्ने\\s*)?[(,]?\\s*(?:सोही\\s*(?:निर्णय|फैसला)को\\s*)?प्रकरण\\s*(?:नं\\.?|नम्बर)?\\s*([०-९0-9]{1,3})").captures(head(&text[q.stop..], 60)).and_then(|c| number(&c[1]))
}

/// "निवेदक राम विरुद्ध श्याम" beside a citation, before it or after it: the words on each side.
fn names_near(text: &str, r: &Precedent, (after, before): Mark) -> Vec<[String; 2]> {
    let nepali = re!(
        r"((?:[\x{0900}-\x{097f}.]+\s+){1,4})(?:विरुद्ध|विरूद्ध|बिरुद्ध|बनाम|[वब]ि\.|वि\s|vs?\.|प्रतिवादी|विपक्षी|प्रत्यर्थी)[\s,]*((?:[\x{0900}-\x{097f}.]+[\s,(]*){1,4})"
    );
    let english = re!(
        r"((?:(?:[A-Z][A-Za-z.'’-]*|of|and|the|&)\s+){1,7})(?:[Vv]s?\.?|[Vv]ersus)\s+((?:(?:[A-Z][A-Za-z.'’-]*|of|and|the|&)[\s,(]*){1,7})"
    );
    let mut out = Vec::new();
    // names in another paragraph, or in brackets after the citation before this one, aren't these
    let gap = text.get(after..r.start).unwrap_or("");
    let gap = &gap[re!(r"^[\s,]*\([^()]*\)").find(gap).filter(|_| after > 0).map_or(0, |m| m.end())..];
    let near = re!(r"\n\s*\n").split(tail(gap, 170)).last().unwrap_or("");
    // "राम विरुद्ध श्याम भएको प्रस्तुत मुद्दामा ने.का.प. …" names the case being argued
    let own = |c: &regex::Captures| {
        re!(r"(?:प्रस्तुत|यस|यो|हालको)\s+(?:मुद्दा|रिट|विवाद|निवेदन)").is_match(&near[c.get(1).unwrap().start()..])
    };
    for sides in [nepali, english] {
        out.extend(sides.captures_iter(near).last().filter(|c| !own(c)).map(|c| [c[1].to_owned(), c[2].to_owned()]));
    }
    // "नि.नं. ७१६६ (राम वि. श्याम)", "नि.नं. ७१६६, राम वि. श्याम"
    let rest = re!(r"\n\s*\n").split(head(text.get(r.stop..before).unwrap_or(""), 170)).next().unwrap_or("");
    for sides in [nepali, english] {
        out.extend(
            sides
                .captures(rest)
                .filter(|c| {
                    re!(r"^[\s,()–:-]*(?:(?:को|मा)\s+)?(?:प्रकाशित\s+)?$").is_match(&rest[..c.get(0).unwrap().start()])
                })
                // "[क], राम वि. श्याम (ख)": the names are ख's
                .filter(|c| {
                    let to = c.get(0).unwrap().end();
                    r.stop + to < before
                        || !rest[..to].trim_end().ends_with(['(', '['])
                        || re!(r"^[\s,–-]*\(").is_match(rest)
                })
                .map(|c| [c[1].to_owned(), c[2].to_owned()]),
        );
    }
    // "विरुद्ध" also means "contrary to": "कानून विरुद्ध हुने"
    out.retain(|s| {
        !re!(r"(?:कानून|कानुन|संविधान|ऐन|नियम|नीति|हित|उद्देश्य|सिद्धान्त|नजिर|का|को)\s*$").is_match(&s[0])
            || re!(r"(?:^|\s)(?:ख[डड़]्?का|रोका|खोका|बोका)\s*$").is_match(&s[0])
    });
    out
}

type Names = Vec<(String, i64)>;
/// The names on one side, with how many judgments have a party called that.
fn names(lib: &Library, side: &str) -> Names {
    words(side)
        .map(|w| {
            let w = stem(w);
            w.strip_suffix("समेत").map(str::to_owned).unwrap_or(w)
        })
        .filter(|w| len(w) > 2 && w.starts_with(is_nepali) && !w.starts_with(is_digit) && !TITLES.contains(w))
        .filter_map(|w| lib.named(&w).map(|n| (w, n)))
        .collect()
}
/// Is one side among the parties to this decision? None if there's too little to tell.
fn fits(card: &Card, side: &Names) -> Option<bool> {
    let people = format!("{} {} {}", card.petitioner, card.respondent, card.sides.join(" ")).replace("बस्ने ", "| "); // not a बस्नेत
    let known: Vec<String> = words(&people).map(stem).collect();
    let joined: String = fold(&people).chars().filter(|c| is_nepali(*c) || *c == '|').collect();
    // "राम बहादुर" is also written "रामबहादुर", and खड्गी also खड्की
    let has = |w: &str| {
        joined.contains(w) || len(w) > 3 && known.iter().any(|k| len(k).abs_diff(len(w)) < 2 && distance(k, w) < 2)
    };
    // a rare name settles it. Common ones (बहादुर, श्रेष्ठ) have to be there all together.
    let (rare, common): (Vec<_>, Vec<_>) = side.iter().partition(|n| n.1 < 60);
    if side.is_empty() {
        None
    } else if rare.is_empty() {
        Some(common.iter().all(|w| has(&w.0)))
    } else {
        Some(rare.iter().any(|w| has(&w.0)))
    }
}

/// How well the names beside a citation agree with a decision, best pair first: in a list, the names nearest may be the next one's.
/// Counts of sides that fit and sides that don't.
fn agree(card: &Card, near: &[[Names; 2]]) -> (usize, usize) {
    tally(near.iter().map(|[a, b]| [fits(card, a), fits(card, b)]))
}
fn tally(pairs: impl Iterator<Item = [Option<bool>; 2]>) -> (usize, usize) {
    pairs
        .map(|sides| {
            let count = |wanted: bool| sides.iter().filter(|s| **s == Some(wanted)).count();
            (count(true), count(false))
        })
        .min_by_key(|&(right, wrong)| (wrong, std::cmp::Reverse(right)))
        .unwrap_or((0, 0))
}

/// [`fits`] for a name in Latin letters, "Ramesh Bhatta", by its consonants. An office's name is translated, not spelt: no telling.
fn spelt(lib: &Library, card: &Card, side: &str) -> Option<bool> {
    let office = re!(
        r"(?i)\b(?:Government|HMG|GoN|Nepal|State|Ministry|Minister|Prime|Cabinet|Council|Office|Officer|Department|Commission|Committee|Board|Court|Judge|Police|Attorney|Municipality|Panchayat|District|Village|Ward|Bank|Finance|Insurance|Company|Co|Corporation|Ltd|Limited|Pvt|Inc|Industr(?:y|ies)|Trad(?:e|ers|ing)|Airlines?|Hotel|School|College|Campus|University|Hospital|Trust|Union|Association|Society|Party|Parliament|Speaker|President|Authority|Cent(?:re|er)|Army|Secretariat|Services?|International|Construction)\b"
    );
    let title = re!(
        r"(?i)^(?:see|also|in|cf|per|the|of|and|case|re|mr|mrs|ms|miss|smt|shri|shree|sri|dr|prof|adv|advocate|petitioner|respondent|appellant|defendant|plaintiff|others?|et|al|nkp|decision|no|sc|supreme)$"
    );
    if office.is_match(side) {
        return None;
    }
    let typed: Vec<String> = re!("[A-Za-z]+")
        .find_iter(side)
        .filter(|w| w.len() > 2 && !title.is_match(w.as_str()))
        .map(|m| skeleton(m.as_str()))
        .filter(|w| w.len() > 1)
        .collect();
    if typed.is_empty() {
        return None;
    }
    let people = format!("{} {}", card.petitioner, card.respondent).replace("समेत", " ").replace("बस्ने", " ");
    let known: Vec<(String, bool)> = words(&people)
        .map(stem)
        .filter(|w| !TITLES.contains(w))
        .map(|w| (skeleton(&romanize(&w)), lib.named(&w).is_none_or(|n| n < 60)))
        .collect();
    let joined: String = known.iter().map(|k| k.0.as_str()).collect();
    let same = |k: &str, w: &str| {
        k == w || w.len() > 3 && k.len().abs_diff(w.len()) < 2 && distance(k, w) < 2 || w.len() > 2 && k.starts_with(w)
    };
    let there = typed
        .iter()
        .filter(|w| known.iter().any(|k| same(&k.0, w)) || w.len() > 3 && joined.contains(w.as_str()))
        .count();
    Some(there * 2 >= typed.len() || typed.iter().any(|w| known.iter().any(|k| k.1 && k.0.len() > 2 && same(&k.0, w))))
}

/// The decision between these parties, when there is just one.
fn between(lib: &Library, near: &[[Names; 2]]) -> Option<Card> {
    let with = |side: &Names| side.iter().flat_map(|w| lib.with_party(&w.0)).copied().collect::<HashSet<i64>>();
    let ids: HashSet<i64> =
        near.iter().flat_map(|[a, b]| with(a).intersection(&with(b)).copied().collect::<Vec<_>>()).collect();
    let mut found = ids.into_iter().filter_map(|id| lib.card(id)).filter(|c| agree(c, near).0 == 2);
    found.next().filter(|_| found.next().is_none()).cloned()
}

/// The sentence a citation supports, without the citation.
fn claim(text: &str, (start, stop): Mark) -> String {
    let before = tail(&text[..start], 420);
    let after = head(&text[stop..], 260);
    let from = look!(r"(?<![०-९])।\s+(?![०-९])|\n").find_iter(before).flatten().last().map_or(0, |m| m.end());
    let to = look!(r"(?<![०-९])।(?=\s)|\n").find(after).ok().flatten().map_or(after.len(), |m| m.start());
    format!("{} {}", &before[from..], &after[..to])
}

fn support(lib: &Library, id: i64, said: &str) -> Option<Passage> {
    let wanted: Vec<(String, f64)> = terms(said)
        .into_iter()
        .filter(|t| !t.starts_with(is_digit))
        .map(|t| {
            let r = lib.rarity(&t);
            (t, r)
        })
        .collect();
    if wanted.len() < 3 {
        return None;
    }
    let b = lib.body(id)?;
    let total: f64 = wanted.iter().map(|w| w.1).sum();
    let share = |text: &str| {
        let have: HashSet<String> = words(text).map(stem).collect();
        wanted.iter().filter(|w| have.contains(&w.0)).map(|w| w.1).sum::<f64>() / total
    };
    let notes = b.headnotes.iter().enumerate().map(|(i, h)| (share(&h.text) * 1.15, Part::Note, i));
    let paras = b
        .paras
        .iter()
        .enumerate()
        .filter(|(_, p)| p.1 == Part::Reasoning)
        .map(|(i, p)| (share(&p.2), Part::Reasoning, i));
    let mut best = (0.0, Part::Note, 0);
    for x in notes.chain(paras) {
        if x.0 > best.0 {
            best = x;
        }
    }
    let (score, slot, idx) = best;
    if score < 0.25 {
        return None;
    }
    let (n, text) = lib.passage(id, slot, idx)?;
    let query: Vec<Term> = wanted.iter().map(|w| Term::word(&w.0)).collect();
    let (text, marks) = clip(&text, &marks_in(&text, &query));
    Some(Passage { slot, idx, n, marks: unit_marks(&text, &marks), text })
}

/// How plainly the draft says these words are the judgment's. None for a statement, a deed or an argument quoted near a citation.
fn credit(text: &str, q: &Quote, (start, stop): Mark) -> Option<Level> {
    const PARTY: &str = "(?:प्रतिवादी|वादी|निवेदक|पुनरावेदक|जाहेरवाला|साक्षी|अभियुक्त|मृतक|पीडित|कानून व्यवसायी|अधिवक्ता)";
    const PAPER: &str =
        "(?:बयान|बकपत्र|कागज|जाहेरी|करार|लिखत|तमसुक|फिराद|प्रतिउत्तर|लिखित जवाफ|जिकिर|बहस|दाबी|दावी|निवेदन|पत्र|प्रतिवेदन)";
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"{PARTY}\S*(?:\s+\S+){{0,3}}\s*$|{PAPER}\S*(?:\s+\S+){{0,1}}\s*$")).unwrap()
    });
    static AFTER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"^\s*[”’']*\s*(?:भनी|भन्ने|भनेर|भनिएको)?\s*(?:\S+\s+)?{PAPER}")).unwrap());
    if BEFORE.is_match(tail(&text[..q.start], 80).trim_end_matches(['“', '"', '‘', '\'']))
        || AFTER.is_match(head(&text[q.stop..], 60).trim_start_matches(['”', '"', '’', '\'']))
    {
        return None;
    }
    let gap = if start >= q.stop { &text[q.stop..start] } else { &text[stop..q.start] };
    Some(if look!(r"।(?!\s*[०-९0-9])|\n").is_match(gap).unwrap_or(false) { Level::Warn } else { Level::Bad })
}

fn quoted(lib: &Library, item: &Item, r: &Precedent, q: &Quote, credit: Option<Level>) -> Vec<Finding> {
    let here = item.card.as_ref().map(|c| lib.trace(&q.text, Some(c.id), 6)).unwrap_or_default();
    let pins: Vec<Option<i64>> = here.iter().map(|h| h.n).collect();
    // the same words often appear in the headnote, in a party's argument and in the reasoning: the reasoning counts
    let top = here.into_iter().reduce(|a, b| {
        let d = f64::from(a.found.kind as i32 - b.found.kind as i32);
        let d = if d == 0.0 { b.found.score - a.found.score } else { d };
        if d.abs() > 0.02 {
            return if d < 0.0 { a } else { b };
        }
        if matches!(a.slot, Part::Reasoning | Part::Note) { a } else { b }
    });
    let Some(top) = top else {
        let Some(level) = credit else { return vec![] };
        if let Some(other) = lib.trace(&q.text, None, 1).into_iter().next().filter(|t| t.found.score > 0.85) {
            // no number in the citation, but the words say which one it is
            let level = if item.card.is_none() { Level::Note } else { level };
            return vec![Finding::from_source(
                Code::QuoteElsewhere,
                level,
                json!({ "number": other.card.number, "year": other.card.year, "pin": other.n }),
                other,
            )];
        }
        return item
            .card
            .iter()
            .map(|c| Finding::new(Code::QuoteMissing, level, json!({ "number": c.number })))
            .collect();
    };

    let mut values = json!({ "number": top.card.number, "pin": top.n });
    let (code, level) = match top.found.kind {
        Match::Exact => (Code::QuoteExact, Level::Ok),
        Match::Spelling => (Code::QuoteSpelling, Level::Note),
        Match::Changed => {
            values["words"] = top
                .found
                .diff
                .iter()
                .filter(|d| d.op != Op::Same)
                .map(|d| d.text.split(' ').count())
                .sum::<usize>()
                .into();
            (Code::QuoteChanged, if turned(&top.found) { Level::Bad } else { Level::Warn })
        }
    };
    let mut out = vec![Finding::from_source(code, level, values.clone(), top.clone())];
    let (slot, n) = (top.slot, top.n);
    if slot == Part::Facts {
        out.push(Finding::from_source(Code::QuoteArgument, Level::Warn, values, top));
    } else if slot == Part::Separate {
        out.push(Finding::from_source(Code::QuoteSeparate, Level::Warn, values, top));
    }
    if r.pin.is_some() && n.is_some() && !pins.contains(&r.pin) {
        out.push(Finding::new(Code::QuotePin, Level::Warn, json!({ "pin": r.pin, "actual": n })));
    }
    out
}

/// Did a "न" or a number change? Then the quotation may say the opposite, or something else.
fn turned(f: &Found) -> bool {
    let changed = |op: Op| f.diff.iter().filter(move |d| d.op == op).flat_map(|d| words(&d.text));
    let negative = |w: &str| {
        let prefix = w.strip_prefix('न').is_some_and(|r| {
            r != "ै" && !["ेपाल", "िज", "ियम", "िर्णय", "जिर", "्याय", "ाम"].iter().any(|x| r.starts_with(x))
        });
        prefix || ["दैन", "दैनन्", "इन", "होइन", "छैन", "छैनन्", "एन", "एनन्"].iter().any(|x| w.ends_with(x))
    };
    // who, or which way
    let telling = |w: &str| {
        re!("^(?:सदर|बदर|उल्टी|वादी|प्रतिवादी|निवेदक|विपक्षी|पुनरावेदक|प्रत्यर्थी|दोषी|निर्दोष)")
            .find(w)
            .map(|m| m.as_str().to_owned())
    };
    let (put, gone): (HashSet<String>, HashSet<String>) =
        (changed(Op::Added).filter_map(telling).collect(), changed(Op::Missing).filter_map(telling).collect());
    put != gone
        || changed(Op::Added).filter(|w| negative(w)).count() != changed(Op::Missing).filter(|w| negative(w)).count()
        || changed(Op::Added).chain(changed(Op::Missing)).any(|w| w.starts_with(is_digit))
}

// --- laws ---

fn law(lib: &Library, text: &str, r: &LawRef) -> Item {
    let mut item = Item::new(Kind::Law, r.start, r.stop, &text[r.start..r.stop]);
    let Some(found) = lib.find_law(r) else {
        let other = r.year.and_then(|_| lib.find_law(&LawRef { year: None, ..r.clone() }).filter(|o| o.has_text));
        item.findings.push(match &other {
            Some(o) => {
                Finding::new(Code::LawYear, Level::Warn, json!({ "title": o.title, "year": r.year, "actual": o.year }))
            }
            None => Finding::new(Code::LawUnknown, Level::Note, json!({ "title": r.law, "year": r.year })),
        });
        item.law = other;
        return item;
    };
    if let Some(by) = &found.repealed {
        let name = by.year.map_or_else(|| by.title.clone(), |y| format!("{}, {y}", by.title));
        item.findings.push(Finding::new(Code::LawRepealed, Level::Warn, json!({ "title": found.title, "by": name, "id": by.id, "section": by.section, "article": is_constitution(&by.title) })));
    }
    let article = is_constitution(&found.title);
    if let Some(no) = r.sections.first().filter(|_| found.has_text) {
        item.section = lib.section(found.id, no).map(|s| SectionText { no: s.no, title: s.title, text: s.text });
        let last = lib.last_section(found.id);
        for no in r.sections.iter().filter(|no| leading_number(no).is_some_and(|n| n > last)) {
            item.findings.push(Finding::new(
                Code::SectionMissing,
                Level::Bad,
                json!({ "section": no, "last": last, "article": article }),
            ));
        }
        // in between, but not among those the library has: "दफा ५४ज"
        for no in r
            .sections
            .iter()
            .filter(|no| leading_number(no).is_some_and(|n| n <= last) && lib.section(found.id, no).is_none())
        {
            item.findings.push(Finding::new(
                Code::SectionUnread,
                Level::Note,
                json!({ "section": no, "article": article }),
            ));
        }
    } else if let Some(no) = r.sections.first().filter(|_| found.repealed.is_none()) {
        item.findings.push(Finding::new(
            Code::SectionUnread,
            Level::Note,
            json!({ "section": no, "article": article }),
        ));
    }
    item.law = Some(found);
    item
}

fn law_quote(lib: &Library, text: &str, r: &LawRef, item: &Item, q: &Quote) -> Option<Finding> {
    let first = item.section.as_ref()?;
    let law_card = item.law.as_ref()?;
    let law = law_card.id;
    let article = is_constitution(&law_card.title);
    let place = |s: SectionText| locate(&q.text, &s.text).map(|f| (s, f));
    let read = |no: &str| lib.section(law, no).map(|s| SectionText { no: s.no, title: s.title, text: s.text });
    let better = |a: &Found, b: &Found| a.kind.cmp(&b.kind).then(b.score.total_cmp(&a.score));
    let Some((s, mut found)) = r.sections.iter().filter_map(|no| place(read(no)?)).min_by(|a, b| better(&a.1, &b.1))
    else {
        // word for word in another section
        if let Some((other, _)) = lib
            .sections_of(law)
            .into_iter()
            .filter_map(|s| place(SectionText { no: s.no, title: s.title, text: s.text }))
            .find(|x| x.1.kind <= Match::Spelling)
        {
            return Some(Finding::new(
                Code::QuoteMissing,
                Level::Bad,
                json!({ "section": first.no, "actual": other.no, "article": article }),
            ));
        }
        // Often it's a gloss on the section. "दफा ५४ मा “…” भन्ने व्यवस्था" says it's the section itself.
        let plain =
            text.get(r.stop..q.start).is_some_and(|gap| re!(r"^\s*(?:मा|ले|को)[\s,:–-]*[“\x22‘]+$").is_match(gap))
                && re!(r"^[”\x22’]+\s*(?:भन्ने|भनी)").is_match(&text[q.stop..]);
        return plain.then(|| {
            Finding::new(Code::QuoteMissing, Level::Warn, json!({ "section": first.no, "article": article }))
        });
    };
    (found.start, found.stop) = (units(&s.text, found.start), units(&s.text, found.stop));
    let values = json!({ "section": s.no, "article": article });
    Some(match found.kind {
        Match::Exact => Finding::new(Code::QuoteExact, Level::Ok, values),
        Match::Spelling => Finding::new(Code::QuoteSpelling, Level::Note, values),
        Match::Changed => Finding::from_source(
            Code::SectionChanged,
            if turned(&found) { Level::Bad } else { Level::Warn },
            values,
            Source { card: None, slot: None, idx: 0, n: None, text: s.text.clone(), found },
        ),
    })
}

/// A repealed Act cited ten times is one problem. After the first it's only a note.
fn flag_repeal_once(items: &mut [Item]) {
    let mut seen = HashSet::new();
    for i in items {
        let Some(id) = i.law.as_ref().map(|l| l.id).filter(|_| i.has(Code::LawRepealed)) else { continue };
        if seen.insert(id) {
            continue;
        }
        for f in i.findings.iter_mut().filter(|f| f.code == Code::LawRepealed) {
            f.level = Level::Note;
        }
    }
}
