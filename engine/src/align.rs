//! Finds a quotation in a text and shows where the two differ.

use serde::{Deserialize, Serialize};

use crate::text::{ascii_digits, clean, fold, re, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Match {
    Exact,
    Spelling,
    Changed,
}

/// Missing: in the judgment, not in the quotation. Added: the other way round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Same,
    Missing,
    Added,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub op: Op,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Found {
    pub start: usize,
    pub stop: usize,
    #[serde(rename = "match")]
    pub kind: Match,
    /// Share of the quotation's words found in order.
    pub score: f64,
    pub diff: Vec<Piece>,
}

struct Token<'a> {
    raw: &'a str,
    key: String,
    at: usize,
}
fn read(s: &str, most: usize) -> Vec<Token<'_>> {
    tokens(s)
        .take(most)
        .map(|r| Token { raw: &s[r.clone()], key: key(&s[r.clone()]), at: r.start })
        .filter(|t| !t.key.is_empty())
        .collect() // a stray sign on its own is no word
}

/// How a word is compared. Looser than `fold`: these are the spellings that vary between a judgment and someone typing it out.
fn key(word: &str) -> String {
    let w = ascii_digits(&fold(word)).to_lowercase().replace('ं', "");
    [("त्त्", "त्"), ("कृय", "क्रिय"), ("स्रृ", "सृ"), ("सिर्ज", "सृज"), ("स्रिज", "सृज"), ("उपर्युक्त", "उपरोक्त")]
        .iter()
        .fold(w, |w, (a, b)| w.replace(a, b))
}

const MAX_QUOTE: usize = 1500;
const MAX_TEXT: usize = 6000;

#[derive(Clone, Copy)]
enum Step {
    Pair,
    SkipText,
    SkipQuote,
    /// Text the quotation leaves out with an ellipsis.
    Gap,
}

/// Op, word, index in the quotation, index in the text.
type Edit<'a> = (Op, &'a str, Option<usize>, Option<usize>);

/// गर्नु पर्ने and गर्नुपर्ने are the same words. Returns whether there were any such.
fn respace<'a>(ops: &mut Vec<Edit<'a>>, q: &[Token], t: &[Token<'a>]) -> bool {
    let mut found = false;
    let mut i = 0;
    while i < ops.len() {
        let n = ops[i..].iter().take_while(|o| o.0 != Op::Same).count();
        if n == 0 {
            i += 1;
            continue;
        }
        let run = &ops[i..i + n];
        let added: Vec<usize> = run.iter().filter_map(|o| o.2).collect();
        let mut missing: Vec<usize> = run.iter().filter_map(|o| o.3).collect();
        let joined = |raw: Vec<&str>| key(&raw.concat());
        let said = joined(added.iter().map(|&k| q[k].raw).collect());
        let same = |m: &[usize]| !m.is_empty() && joined(m.iter().map(|&k| t[k].raw).collect()) == said;
        if missing.is_empty() && added.len() <= 3 {
            // at either end the alignment stops at the last word that fits
            let next = ops.get(i + n).and_then(|o| o.3);
            let before = i.checked_sub(1).and_then(|k| ops[k].3);
            let near = (1..=3)
                .filter_map(|k| match (before, next) {
                    (None, Some(j)) => Some((j.checked_sub(k)?..j).collect::<Vec<_>>()),
                    (Some(j), None) => (j + k < t.len()).then(|| (j + 1..=j + k).collect()),
                    _ => None,
                })
                .find(|m| same(m));
            missing = near.unwrap_or_default();
        }
        if !same(&missing) {
            i += n;
            continue;
        }
        let at = added[0];
        let whole: Vec<Edit> = missing.iter().map(|&k| (Op::Same, t[k].raw, Some(at), Some(k))).collect();
        found = true;
        let step = whole.len();
        ops.splice(i..i + n, whole);
        i += step;
    }
    found
}

/// Best place in `text` for `quote`, or None if less than 60% of it is there. Compared word by word.
pub fn locate(quote: &str, text: &str) -> Option<Found> {
    let quote = clean(quote);
    let q = read(&quote, MAX_QUOTE);
    let t = read(text, MAX_TEXT);
    if q.is_empty() || t.is_empty() {
        return None;
    }
    // is there an ellipsis after q[..i]?
    let gap: Vec<bool> =
        std::iter::once(false)
            .chain(q.windows(2).map(|w| {
                re!(r"…|\.\s?\.\s?\.|\*\s?\*\s?\*|।\s?।\s?।").is_match(&quote[w[0].at + w[0].raw.len()..w[1].at])
            }))
            .chain([false])
            .collect();

    // Alignment that may start and end anywhere in the text. row[j] = cost of matching q[..i] ending at t[j].
    let w = t.len() + 1;
    let mut back = vec![Step::SkipQuote; (q.len() + 1) * w];
    let mut prev = vec![0i32; w];
    let mut row = vec![0i32; w];
    for i in 1..=q.len() {
        row[0] = i as i32 * 2;
        for j in 1..w {
            let mut best = (prev[j - 1] + if t[j - 1].key == q[i - 1].key { 0 } else { 3 }, Step::Pair);
            if gap[i] && row[j - 1] < best.0 {
                best = (row[j - 1], Step::Gap);
            }
            if row[j - 1] + 1 < best.0 {
                best = (row[j - 1] + 1, Step::SkipText);
            }
            if prev[j] + 2 < best.0 {
                best = (prev[j] + 2, Step::SkipQuote);
            }
            row[j] = best.0;
            back[i * w + j] = best.1;
        }
        std::mem::swap(&mut prev, &mut row);
    }
    let end = (0..w).min_by_key(|&j| prev[j])?;

    let mut ops: Vec<Edit> = Vec::new();
    let (mut i, mut j) = (q.len(), end);
    while i > 0 {
        match back[i * w + j] {
            Step::Pair => {
                i -= 1;
                j -= 1;
                if q[i].key == t[j].key {
                    ops.push((Op::Same, t[j].raw, Some(i), Some(j)));
                } else {
                    ops.extend([(Op::Added, q[i].raw, Some(i), None), (Op::Missing, t[j].raw, None, Some(j))]);
                }
            }
            Step::SkipText => {
                j -= 1;
                ops.push((Op::Missing, t[j].raw, None, Some(j)));
            }
            Step::Gap => j -= 1,
            Step::SkipQuote => {
                i -= 1;
                ops.push((Op::Added, q[i].raw, Some(i), None));
            }
        }
    }
    ops.reverse();

    let respaced = respace(&mut ops, &q, &t);
    let hits: Vec<usize> = ops.iter().filter(|o| o.0 == Op::Same).filter_map(|o| o.3).collect();
    let (mut first, mut last) = (*hits.first()?, *hits.last()?);
    let score = 1.0 - ops.iter().filter(|o| o.0 == Op::Added).count() as f64 / q.len() as f64;
    if score < 0.6 {
        return None;
    }

    let kind = if hits.len() < ops.len() {
        Match::Changed
    } else if !respaced && ops.iter().all(|o| ascii_digits(q[o.2.unwrap()].raw) == ascii_digits(t[o.3.unwrap()].raw)) {
        Match::Exact
    } else {
        Match::Spelling
    };

    let mut diff: Vec<Piece> = Vec::new();
    for &(op, word, ..) in &ops {
        match diff.last_mut() {
            Some(d) if d.op == op => {
                d.text.push(' ');
                d.text.push_str(word);
            }
            _ => diff.push(Piece { op, text: word.to_owned() }),
        }
    }
    // words of the judgment before the first match and after the last are context, not omissions
    while diff.first().is_some_and(|d| d.op == Op::Missing) {
        diff.remove(0);
    }
    while diff.last().is_some_and(|d| d.op == Op::Missing) {
        diff.pop();
    }

    // A changed first or last word ("नसक्ने" quoted as "सक्ने") is an edge the alignment can't see past. Show what stands there.
    let count = |d: Option<&Piece>| d.filter(|d| d.op == Op::Added).map_or(0, |d| d.text.split(' ').count());
    let stands = |from: usize, to: usize| Piece {
        op: Op::Missing,
        text: t[from..to].iter().map(|x| x.raw).collect::<Vec<_>>().join(" "),
    };
    let before = count(diff.first()).min(first);
    let after = count(diff.last()).min(t.len() - 1 - last);
    if (1..=3).contains(&before) {
        diff.insert(1, stands(first - before, first));
        first -= before;
    }
    if (1..=3).contains(&after) {
        diff.push(stands(last + 1, last + 1 + after));
        last += after;
    }
    Some(Found { start: t[first].at, stop: t[last].at + t[last].raw.len(), kind, score, diff })
}
