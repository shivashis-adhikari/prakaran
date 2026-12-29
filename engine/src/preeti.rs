//! Preeti and its relatives: fonts that draw Nepali over ASCII codes. Most older Nepali legal documents are typed in them.

use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

use crate::text::{nepali_digits, re, regex};

#[derive(Deserialize)]
struct Table {
    letters: IndexMap<char, String>,
    /// The loop drawn onto a letter to make another (m) and the hook over a cluster ({) are typed out of order.
    reorder: Vec<(String, String)>,
}
static TABLE: LazyLock<Table> = LazyLock::new(|| serde_json::from_str(include_str!("../data/preeti.json")).unwrap());
static REORDER: LazyLock<Vec<(Regex, String)>> = LazyLock::new(|| {
    TABLE
        .reorder
        .iter()
        .map(|(from, to)| (regex(from), re!(r"\$(\d)").replace_all(to, "$${$1}").into_owned()))
        .collect()
});

pub fn to_unicode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    let mut rest = text;
    while !rest.is_empty() {
        let space = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..space]);
        let chunk = rest[space..].split(char::is_whitespace).next().unwrap_or("");
        let mut s = String::new();
        for c in chunk.chars() {
            match TABLE.letters.get(&c) {
                Some(v) => s.push_str(v),
                None => s.push(c),
            }
        }
        for (from, to) in REORDER.iter() {
            if from.is_match(&s) {
                s = from.replace_all(&s, to).into_owned();
            }
        }
        out.push_str(&s);
        rest = &rest[space + chunk.len()..];
    }
    out
}

/// Longest first, so that a ligature wins over its parts.
static KEYS: LazyLock<Vec<(&str, char)>> = LazyLock::new(|| {
    let mut keys: Vec<(&str, char)> =
        TABLE.letters.iter().map(|(k, v)| (v.as_str(), *k)).filter(|&(v, k)| v != "ङ" || k == 'ª').collect();
    keys.sort_by_key(|(v, _)| std::cmp::Reverse(v.chars().count()));
    keys
});

pub fn from_unicode(text: &str) -> String {
    let mut s: String = text.nfc().filter(|c| !matches!(c, '\u{200c}' | '\u{feff}')).collect();
    // It has no Latin digits and only round brackets
    s = nepali_digits(&s).replace(['[', '{'], "(").replace([']', '}'], ")");
    // In Preeti the hyphen key draws a bracket, the colon स् and the quotes ू and ु
    let quoted = re!(r#"(^|[\s(\[–-])""#).replace_all(&s, "${1}“").replace('"', "”");
    s = re!(r"(^|[\s(\[–-])'")
        .replace_all(&quoted, "${1}‘")
        .replace('\'', "’")
        .replace('-', "–")
        .replace(':', "ः")
        .replace('॥', "।।");
    for (from, to) in [
        ("ो", "ाे"),
        ("ौ", "ाै"),
        ("ओ", "अाे"),
        ("औ", "अाै"),
        ("आ", "अा"),
        ("ऐ", "एे"),
        ("ई", "इ{"),
        ("ऊ", "उm"),
        ("झ", "भm"),
        ("फ", "पm"),
        ("क्र", "त्रm"),
        ("क्त", "त्तm"),
    ] {
        s = s.replace(from, to);
    }
    // र् before a consonant is drawn as a hook after its whole cluster
    let s = re!("र्((?:[क-ह]m?्)*[क-ह]m?[ािीुूृेै]*)").replace_all(&s, "${1}{");
    // ि is typed before the cluster it follows
    let s = re!("((?:[क-ह]m?्)*[क-ह]m?)ि").replace_all(&s, "ि${1}");
    let mut out = String::new();
    let mut rest = &*s;
    while let Some(c) = rest.chars().next() {
        // a consonant left with a halant and no half-form: full letter plus the halant key
        if let Some((v, key)) = KEYS.iter().find(|(v, _)| rest.starts_with(v)) {
            out.push(*key);
            rest = &rest[v.len()..];
            continue;
        }
        // ण and ष have only the half letter, and f draws the stem
        match KEYS.iter().find(|(v, _)| v.strip_suffix('्') == Some(&rest[..c.len_utf8()])) {
            Some((_, half)) => out.extend([*half, 'f']),
            None => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

const COMMON: &str = "g]kfn g]kfnsf] ;/sf/ cbfnt cbfntsf] cbfntaf6 jfbL k|ltjfbL ePsf] ePsf eO{ eGg] egL ug{ ug]{ u/L ul/Psf] u/]sf] tyf jf d'2f P]g P]gsf] bkmf wf/f sfg\"g lgj]bg xf] 5g\\ b]lvG5 ldlt >L ;d]t";

/// Does this look like Preeti rather than English?
pub fn looks_like(text: &str) -> bool {
    let common: Vec<&str> = COMMON.split(' ').collect();
    let chunks: Vec<&str> = crate::text::head(text, 20_000).split_whitespace().collect();
    let hits = chunks.iter().filter(|c| common.contains(c)).count();
    hits >= 3 && hits as f64 / chunks.len() as f64 > 0.02
}

/// Is this font name one that hides Nepali under ASCII?
pub fn is_font(name: &str) -> bool {
    re!(r"(?i)preeti|kantipur|sagarmatha|himal|pcs\s*nepali|aakriti|ganess|navjeevan|shangrila|kanchan|fontasy")
        .is_match(name)
}
