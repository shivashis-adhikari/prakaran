//! Which law a reference means. Names vary in spelling, years get left out, and "संविधान" has meant six documents.

use std::collections::HashMap;

use crate::cite::{LawRef, leading_number};
use crate::dates::Bs;
use crate::text::{fold, re};

pub fn law_key(title: &str) -> String {
    // विद्युत् is also विद्युत, बैंकिङ also बैंकिङ्ग, and the Codes' full titles are "मुलुकी देवानी (संहिता) ऐन"
    let key = fold(&re!(r"[\s,()–—-]+").replace_all(title, ""))
        .replace("संबंधि", "")
        .replace('्', "")
        .replace('ङ', "ंग")
        .replace("संहिताऐन", "संहिता");
    match re!("^(?:मुलुकि)?(देबानि|देबानिकारयबिधि|फौजदारिकारयबिधि|फौजदारि|अपराध)संहिता$").captures(&key)
    {
        Some(c) => format!("मुलुकि{}संहिता", if &c[1] == "फौजदारि" { "अपराध" } else { &c[1] }),
        None => key,
    }
}

/// Year, title, the day it took effect as yyyymmdd, and the last article.
const CONSTITUTIONS: [(i64, &str, i64, i64); 7] = [
    (2004, "नेपाल सरकार वैधानिक कानून", 20050101, 999),
    (2007, "नेपालको अन्तरिम शासन विधान", 20071217, 999),
    (2015, "नेपाल अधिराज्यको संविधान", 20151101, 999),
    (2019, "नेपालको संविधान", 20190901, 97),
    (2047, "नेपाल अधिराज्यको संविधान", 20470723, 133),
    (2063, "नेपालको अन्तरिम संविधान", 20631001, 167),
    (2072, "नेपालको संविधान", 20720603, 308),
];
pub fn constitution_title(year: i64) -> &'static str {
    CONSTITUTIONS.iter().find(|c| c.0 == year).map_or("नेपालको संविधान", |c| c.1)
}
/// "संविधान" alone means the one named before it. In a case from under that constitution this holds to the end. Decades later
/// the old text is only quoted, and the next paragraph is back in the present.
pub fn still_named(named: Option<i64>, when: Option<Bs>) -> Option<i64> {
    let after = CONSTITUTIONS.iter().find(|c| Some(c.0) > named).map(|c| c.2 / 10_000);
    named.filter(|_| match (after, when) {
        (Some(end), Some(day)) => day.y <= end + 8,
        _ => true,
    })
}
/// The Constitution itself, not an Act or rule with the word in its name.
pub fn is_constitution(title: &str) -> bool {
    title.contains("संविधान") && !re!("ऐन|नियम").is_match(title)
}

/// The constitution meant by a reference in a document of this date. `named` is the last one named in full.
fn constitution_year(r: &LawRef, when: Option<Bs>, named: Option<i64>) -> i64 {
    // in English the year is the Gregorian one
    if r.law.is_ascii()
        && let Some(y) = match r.year {
            Some(2015) => Some(2072),
            Some(2007) => Some(2063),
            _ => None,
        }
    {
        return y;
    }
    if let Some(y) = r.year
        && CONSTITUTIONS.iter().any(|c| c.0 == y)
    {
        return y;
    }
    if re!(r"अन्तरिम\s*संविधान").is_match(&r.law) {
        return 2063;
    }
    if r.law.contains("शासन") {
        return 2007;
    }
    if r.law.contains("अधिराज्य") {
        return if when.is_some_and(|d| d.stamp() < 20190901) { 2015 } else { 2047 };
    }
    let cited = r.sections.iter().filter_map(|s| leading_number(s)).max().unwrap_or(0);
    let has = |y: i64| CONSTITUTIONS.iter().any(|c| c.0 == y && cited <= c.3);
    if let Some(y) = named.filter(|y| has(*y))
        && (r.law == "संविधान" || r.law.eq_ignore_ascii_case("constitution"))
    {
        return y;
    }
    let Some(day) = when else { return 2072 };
    CONSTITUTIONS.iter().rev().find(|c| day.stamp() >= c.2).map_or(2019, |c| c.0)
}

#[derive(Clone, Debug)]
pub struct LawRow {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    /// The library has its text.
    pub text: bool,
    /// Officially repealed by a later law in the library.
    pub repealed: bool,
    /// Judgments that cite it.
    pub uses: i64,
}
/// Of the laws with one name, those that aren't a slip in the year: "प्रमाण ऐन, २०४८" is in a judgment or two and nowhere else.
pub fn is_real(l: &LawRow, most: i64) -> bool {
    l.text || l.repealed || l.uses >= 5 && l.uses * 25 >= most
}

#[derive(Default)]
pub struct LawIndex {
    by_key: HashMap<String, Vec<LawRow>>,
}

impl LawIndex {
    /// As `find`, but a year that is only somebody's slip counts as wrong when there's a law of that name to have meant.
    pub fn checked(&self, r: &LawRef) -> Option<&LawRow> {
        let Some(found) = self.find(r, None, None) else { return self.longer(r) };
        let list = self.by_key.get(&law_key(&found.title))?;
        let most = list.iter().map(|l| l.uses).max().unwrap_or(0);
        if is_constitution(&found.title) || is_real(found, most) {
            return Some(found);
        }
        self.longer(r).or_else(|| (!list.iter().any(|l| is_real(l, most))).then_some(found))
    }
    /// "मानव अधिकार आयोग ऐन, २०६८" is the one law of that year whose title ends so.
    fn longer(&self, r: &LawRef) -> Option<&LawRow> {
        let key = law_key(&r.law);
        if r.year.is_none() || key.chars().count() < 6 {
            return None;
        }
        let mut fit = self
            .by_key
            .iter()
            .filter(|(k, _)| k.ends_with(&key))
            .flat_map(|(_, l)| l)
            .filter(|l| l.text && l.year == r.year);
        fit.next().filter(|_| fit.next().is_none())
    }

    pub fn new(rows: impl IntoIterator<Item = LawRow>) -> Self {
        let mut index = Self::default();
        for r in rows {
            index.add(r);
        }
        index
    }

    pub fn add(&mut self, r: LawRow) {
        self.by_key.entry(law_key(&r.title)).or_default().push(r);
    }

    /// Exact year if there is one. Otherwise the newest law of that name that existed when the document was written.
    pub fn find(&self, r: &LawRef, when: Option<Bs>, named: Option<i64>) -> Option<&LawRow> {
        if re!("(?i)संविधान|Constitution").is_match(&r.law) && !re!("ऐन|नियम").is_match(&r.law)
        {
            let year = constitution_year(r, when, named);
            return self.by_key.get(&law_key(constitution_title(year)))?.iter().find(|l| l.year == Some(year));
        }
        let list = self.by_key.get(&law_key(&r.law))?;
        if r.year.is_some() {
            return list.iter().find(|l| l.year == r.year);
        }
        let most = list.iter().map(|l| l.uses).max().unwrap_or(0);
        // the first of the newest, so not max_by_key, which gives the last
        list.iter()
            .filter(|l| when.is_none_or(|d| l.year.is_none_or(|y| y <= d.y)))
            .rev()
            .max_by_key(|l| (is_real(l, most), l.year.unwrap_or(0)))
    }
}
