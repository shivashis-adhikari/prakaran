//! Turns what someone typed into groups of search terms. Any member of a group will do; more groups is better.

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::text::{clean, has_nepali, len, re, romanize, skeleton, stem, terms, words};

#[derive(Clone, Debug)]
pub struct Term {
    /// As shown to the reader.
    pub label: String,
    /// The other ways of saying it that are searched for.
    pub also: Vec<String>,
    /// Each form is a phrase, as stems.
    pub forms: Vec<Vec<String>>,
    /// From "quotes" or +word.
    pub required: bool,
    pub weight: f64,
}
impl Term {
    pub fn word(stem: &str) -> Self {
        Self { label: stem.to_owned(), also: vec![], forms: vec![vec![stem.to_owned()]], required: false, weight: 1.0 }
    }
    /// For `MATCH`.
    pub fn expression(&self) -> String {
        self.forms.iter().map(|f| format!("\"{}\"", f.join(" "))).collect::<Vec<_>>().join(" OR ")
    }
}

fn phrase(s: &str) -> Vec<String> {
    words(&clean(s)).map(stem).filter(|w| !w.is_empty()).collect()
}

struct Known {
    label: String,
    own: Vec<String>, // Nepali: stems. English: lower-case words.
    also: Vec<String>,
    forms: Vec<Vec<String>>,
}
/// Nepali and English expressions from the glossary, the longest first.
static GLOSSARY: LazyLock<(Vec<Known>, Vec<Known>)> = LazyLock::new(|| {
    let (mut ne, mut en) = (Vec::new(), Vec::new());
    let list = |side: &str| side.split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    for (english, nepali) in
        include_str!("../data/glossary.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('|'))
    {
        let (english, nepali) = (list(english), list(nepali));
        let forms: Vec<_> = nepali.iter().map(|t| phrase(t)).collect();
        for t in &nepali {
            ne.push(Known {
                label: t.clone(),
                own: phrase(t),
                also: nepali.iter().filter(|x| *x != t).cloned().collect(),
                forms: forms.clone(),
            });
        }
        for t in &english {
            en.push(Known {
                label: t.clone(),
                own: t.to_lowercase().split_whitespace().map(str::to_owned).collect(),
                also: nepali.clone(),
                forms: forms.clone(),
            });
        }
    }
    for side in [&mut ne, &mut en] {
        side.sort_by_key(|k| std::cmp::Reverse(k.own.len()));
    }
    (ne, en)
});

/// Two romanizations of a word that differ only in habit come out the same.
fn squash(w: &str) -> String {
    let s = w
        .to_lowercase()
        .replace(['v', 'w'], "b")
        .replace("sh", "s")
        .replace("chh", "ch")
        .replace('m', "n")
        .replace("ee", "i")
        .replace("oo", "u")
        .replace("aa", "a");
    s.strip_suffix('a').map(str::to_owned).unwrap_or(s)
}

pub fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut next = vec![i];
        for j in 1..=b.len() {
            next.push((row[j] + 1).min(next[j - 1] + 1).min(row[j - 1] + usize::from(a[i - 1] != b[j - 1])));
        }
        row = next;
    }
    row[b.len()]
}

fn singular(w: &str) -> String {
    let w = w.to_lowercase();
    w.strip_suffix("'s").or_else(|| w.strip_suffix('s')).map(str::to_owned).unwrap_or(w)
}

/// `sounds` gives the stems in the library that sound like a word in Latin letters, most used first.
pub fn parse(q: &str, sounds: impl Fn(&str) -> Vec<String>) -> Vec<Term> {
    let mut out: Vec<Term> = Vec::new();
    let mut add = |t: Term| {
        let known = |o: &Term| t.forms.iter().all(|f| o.forms.contains(f));
        if !t.forms.is_empty() && !out.iter().any(known) {
            out.push(t);
        }
    };

    let q = clean(q);
    let quoted = re!("[\"“”]([^\"“”]+)[\"“”]");
    for c in quoted.captures_iter(&q) {
        let form = phrase(&c[1]);
        if !form.is_empty() {
            add(Term { label: c[1].trim().to_owned(), also: vec![], forms: vec![form], required: true, weight: 1.5 });
        }
    }
    let rest = quoted.replace_all(&q, " ").into_owned();
    let plus = re!(r"(^|\s)\+(\S+)");
    for c in plus.captures_iter(&rest) {
        let form = phrase(&c[2]);
        if !form.is_empty() {
            add(Term { label: c[2].to_owned(), also: vec![], forms: vec![form], required: true, weight: 1.2 });
        }
    }
    let rest = plus.replace_all(&rest, "$1").into_owned();
    let useful: HashSet<String> = terms(&rest).into_iter().collect();

    // Nepali: known expressions first, then single words
    let nepali: Vec<&str> = words(&rest).filter(|w| has_nepali(w)).collect();
    let stems: Vec<String> = nepali.iter().map(|w| stem(w)).collect();
    let mut used = vec![false; stems.len()];
    for k in &GLOSSARY.0 {
        let n = k.own.len();
        for i in 0..(stems.len() + 1).saturating_sub(n) {
            if stems[i..i + n] != k.own[..] || used[i..i + n].contains(&true) {
                continue;
            }
            used[i..i + n].fill(true);
            let mut forms = vec![k.own.clone()];
            forms.extend(k.forms.iter().filter(|f| **f != k.own).cloned());
            add(Term {
                label: nepali[i..i + n].join(" "),
                also: k.also.clone(),
                forms,
                required: false,
                weight: if n > 1 { 1.4 } else { 1.0 },
            });
        }
    }
    for (i, s) in stems.iter().enumerate() {
        if !used[i] && useful.contains(s) {
            add(Term { label: nepali[i].to_owned(), ..Term::word(s) });
        }
    }

    // Latin letters: English legal terms, else romanized Nepali
    let latin: Vec<&str> = re!("[a-zA-Z][a-zA-Z'-]*").find_iter(&rest).map(|m| m.as_str()).collect();
    let mut taken = vec![false; latin.len()];
    for k in &GLOSSARY.1 {
        let n = k.own.len();
        for i in 0..(latin.len() + 1).saturating_sub(n) {
            if (0..n).any(|j| taken[i + j] || singular(&k.own[j]) != singular(latin[i + j])) {
                continue;
            }
            taken[i..i + n].fill(true);
            add(Term {
                label: k.label.clone(),
                also: k.also.clone(),
                forms: k.forms.clone(),
                required: false,
                weight: if n > 1 { 1.4 } else { 1.0 },
            });
        }
    }
    for (i, w) in latin.iter().enumerate() {
        if taken[i] || len(w) < 3 || !useful.contains(&w.to_lowercase()) {
            continue;
        }
        let key = skeleton(w);
        if key.len() < 2 {
            continue;
        }
        // the skeleton is loose on purpose; how close the full spelling comes decides
        let typed = squash(w);
        let found: Vec<(String, usize)> = sounds(&key)
            .into_iter()
            .map(|s| {
                let d = distance(&typed, &squash(&romanize(&s)));
                (s, d)
            })
            .collect();
        let near = found.iter().map(|f| f.1).min().unwrap_or(0);
        let also: Vec<String> =
            found.into_iter().filter(|f| f.1 <= (near + 1).min(typed.len().div_ceil(3))).map(|f| f.0).collect();
        let forms = also.iter().map(|s| vec![s.clone()]).chain([vec![w.to_lowercase()]]).collect();
        add(Term { label: (*w).to_owned(), also, forms, required: false, weight: 0.8 });
    }

    for n in re!("[०-९0-9]{3,5}").find_iter(&rest) {
        add(Term { label: n.as_str().to_owned(), weight: 0.6, ..Term::word(&stem(n.as_str())) });
    }
    out
}
