//! Nepali text: digits, spelling, word endings, and matching what people type to what judgments say.
//!
//! Offsets are bytes everywhere in the engine. The interface counts UTF-16 units, so anything sent to it goes
//! through [`units`] first.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// A regex compiled on first use.
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($pattern).unwrap());
        &*RE
    }};
}
/// The same with lookaround. Slower, so only for text already known to be worth a closer look.
macro_rules! look {
    ($pattern:expr) => {{
        static RE: std::sync::LazyLock<fancy_regex::Regex> =
            std::sync::LazyLock::new(|| fancy_regex::Regex::new($pattern).unwrap());
        &*RE
    }};
}
pub(crate) use {look, re};

pub type Mark = (usize, usize);

pub fn units(text: &str, at: usize) -> usize {
    // every byte that starts a character is one unit, and a four-byte character is two
    text.as_bytes()[..at].iter().map(|b| usize::from((*b as i8) >= -0x40) + usize::from(*b >= 0xf0)).sum()
}
pub fn unit_marks(text: &str, marks: &[Mark]) -> Vec<Mark> {
    marks.iter().map(|&(a, z)| (units(text, a), units(text, z))).collect()
}
/// The other way: a slice given in UTF-16 units.
pub fn unit_slice(text: &str, from: usize, to: usize) -> &str {
    let byte = |n: usize| {
        let mut seen = 0;
        text.char_indices()
            .find(|(_, c)| {
                let here = seen >= n;
                seen += c.len_utf16();
                here
            })
            .map_or(text.len(), |(i, _)| i)
    };
    &text[byte(from)..byte(to)]
}

/// A judge's name without what is printed before it: "। श्री", "प्रा.डा.".
pub fn untitled(name: &str) -> &str {
    let titles = re!(r"^(?:[^\p{L}\p{M}]+|(?:प्रा|डा|प्रो|गु|सु|प्र|गो|द|स|[बव]ा)\.|(?:श्री|डा)\s)+").find(name);
    &name[titles.map_or(0, |m| m.end())..]
}

/// The first `n` characters.
pub fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}
/// The last `n` characters.
pub fn tail(s: &str, n: usize) -> &str {
    if n == 0 {
        return "";
    }
    s.char_indices().rev().nth(n - 1).map_or(s, |(i, _)| &s[i..])
}
pub fn len(s: &str) -> usize {
    s.chars().count()
}

pub const fn is_nepali(c: char) -> bool {
    matches!(c, '\u{0900}'..='\u{097f}')
}
pub const fn is_nepali_digit(c: char) -> bool {
    matches!(c, '०'..='९')
}
pub const fn is_digit(c: char) -> bool {
    is_nepali_digit(c) || c.is_ascii_digit()
}
pub const fn is_consonant(c: char) -> bool {
    matches!(c, 'क'..='ह')
}
pub fn has_nepali(s: &str) -> bool {
    s.chars().any(is_nepali)
}

pub fn nepali_digits(s: impl ToString) -> String {
    s.to_string()
        .chars()
        .map(|c| if c.is_ascii_digit() { char::from_u32('०' as u32 + c as u32 - '0' as u32).unwrap() } else { c })
        .collect()
}
pub fn ascii_digits(s: &str) -> String {
    s.chars().map(|c| if is_nepali_digit(c) { (b'0' + (c as u32 - '०' as u32) as u8) as char } else { c }).collect()
}
pub fn number(s: &str) -> Option<i64> {
    ascii_digits(s).parse().ok()
}

/// Invisible joiners and stray spacing go; the letters stay exactly as written.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    let mut put = |c: char| match c {
        '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'
        | '\u{2066}'..='\u{2069}'
        | '\u{fe0f}'
        | '\u{feff}'
        | '\u{00ad}' => {}
        ' ' | '\t' | '\u{00a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{3000}' => {
            if !space {
                out.push(' ');
            }
            space = true;
        }
        _ => {
            out.push(c);
            space = false;
        }
    };
    if is_nfc_quick(s.chars()) == IsNormalized::Yes {
        s.chars().for_each(&mut put)
    } else {
        s.nfc().for_each(&mut put)
    }
    out
}

/// Vowel signs stored in the wrong order or twice, which look right or nearly so but can't be found: राष्टि्रय, समुदायकाे, पर्ने◌े.
/// Also a visarga typed as a colon.
pub fn signs(s: &str) -> String {
    let s = &s.replace("र्इ", "ई"); // इ and a hook, as Preeti draws it
    let vowel = |c: char| matches!(c, 'ा'..='ौ');
    let mut out = String::with_capacity(s.len());
    let mut last = '\n';
    let mut before = '\n';
    let mut rest = s.chars().peekable();
    while let Some(c) = rest.next() {
        let joined = match (last, c) {
            (_, '\u{25cc}') => continue,
            (a, b) if a == b && (vowel(b) || matches!(b, 'ं' | 'ँ' | 'ः')) => continue,
            ('ो', 'े') | ('ौ', 'ै') => continue,
            ('ा', 'े' | 'ो') => Some("ो"),
            ('ा', 'ै' | 'ौ') => Some("ौ"),
            _ => None,
        };
        if let Some(sign) = joined {
            out.pop();
            out.push_str(sign);
        } else if matches!(last, 'ं' | 'ँ') && vowel(c) {
            out.pop();
            out.extend([c, last]);
            before = c;
            continue;
        } else if c == 'र' && last == '्' && vowel(before) {
            if rest.peek() == Some(&'्') {
                // पू्र्ण has one sign too many
                out.pop();
                out.push(c);
                last = c;
                continue;
            }
            out.truncate(out.len() - '्'.len_utf8() - before.len_utf8());
            out.extend(['्', 'र', before]);
            last = before;
            before = 'र';
            continue;
        } else if c == 'ः' && !matches!(last, 'ऀ'..='ॣ') {
            if last == ' ' {
                out.pop();
            }
            out.push(':');
        } else {
            out.push(c);
        }
        before = last;
        last = out.chars().next_back().unwrap_or('\n');
    }
    out
}

/// Runs of Nepali letters, Nepali digits, Latin letters or ASCII digits.
pub fn tokens(s: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    const fn kind(c: char) -> u8 {
        match c {
            '०'..='९' => 2,
            '\u{0900}'..='\u{0963}' | '\u{0970}'..='\u{097f}' => 1,
            'a'..='z' | 'A'..='Z' => 3,
            '0'..='9' => 4,
            _ => 0,
        }
    }
    let mut chars = s.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = chars.find(|(_, c)| kind(*c) != 0)?;
        let mut stop = start + first.len_utf8();
        while let Some((i, c)) = chars.next_if(|(_, c)| kind(*c) == kind(first)) {
            stop = i + c.len_utf8();
        }
        Some(start..stop)
    })
}
pub fn words(s: &str) -> impl Iterator<Item = &str> + '_ {
    tokens(s).map(|r| &s[r])
}

/// One spelling for the many in use. Courts write नजिर and नजीर, सम्बन्ध and संबन्ध, विरुद्ध and विरूद्ध, and decades of
/// typists have treated ब/व and श/ष/स as interchangeable.
pub fn fold(word: &str) -> String {
    const HALANT: char = '्';
    let raw: Vec<char> = word.nfd().filter(|c| !matches!(c, '\u{093c}' | '\u{200b}'..='\u{200d}')).collect();

    let mut a = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let c = raw[i];
        // सम्बन्ध = संबन्ध, अङ्क = अंक. Not before another nasal or य र ल: सम्मान is not समान, न्याय has one spelling.
        let nasal = matches!(c, 'ङ' | 'ञ' | 'ण' | 'न' | 'म') && raw.get(i + 1) == Some(&HALANT)
            && raw.get(i + 2).is_some_and(|n| matches!(n, 'क'..='घ' | 'च'..='झ' | 'ट'..='ढ' | 'त'..='ध' | 'प'..='भ' | 'व' | 'श' | 'ष' | 'स' | 'ह'));
        if nasal {
            a.push('ं');
            i += 2;
            continue;
        }
        a.push(match c {
            'ँ' => 'ं',
            'ी' => 'ि',
            'ू' => 'ु',
            'ई' => 'इ',
            'ऊ' => 'उ',
            'श' | 'ष' => 'स',
            'व' => 'ब',
            _ => c,
        });
        i += 1;
    }

    let mut out = String::with_capacity(word.len());
    let mut i = 0;
    while i < a.len() {
        match a[i..] {
            ['र', HALANT, x, HALANT, y, ..] if x == y && is_consonant(x) => {
                out.extend(['र', HALANT]);
                i += 4;
            } // कर्म्म = कर्म
            ['य', 'ि', ..] => {
                out.push('इ');
                i += 2;
            }
            ['य', 'े', ..] => {
                out.push('ए');
                i += 2;
            }
            ['ः', ..] => i += 1,
            _ => {
                out.push(a[i]);
                i += 1;
            }
        }
    }
    if out.ends_with(HALANT) {
        out.pop();
    }
    out
}

/// Case markers and particles written onto the noun, longest first.
static ENDINGS: LazyLock<Vec<(String, usize)>> = LazyLock::new(|| {
    "हरुबाट हरुलाइ हरुसंग हरुको हरुका हरुकि हरुले हरुमा हरु लगायतका लगायत समेतको समेतका समेतले समेतलाइ समेत संबंधि बमोजिम द्बारा उपर तर्फ भित्र लाइ बाट संग सित को का कि ले मा"
        .split(' ').map(|e| { let f = fold(e); let n = len(&f); (f, n) }).collect()
});
static KEEP: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "सजाय जग्गा हदम्याद मुलुकि सरकार अधिकार नमुना क्षमा सिमा बिमा आमा रामा इजाजत".split(' ').map(fold).collect()
});

/// Fold, then drop case endings: अदालतले, अदालतको and अदालतहरूबाट all become अदालत.
pub fn stem(word: &str) -> String {
    match word.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => return word.to_ascii_lowercase(),
        Some(c) if is_digit(c) => return ascii_digits(word),
        _ => {}
    }
    let mut w = fold(word);
    let mut left = len(&w);
    for _ in 0..3 {
        if KEEP.contains(&w) {
            break;
        }
        let Some((end, n)) = ENDINGS.iter().find(|(e, n)| left >= n + 3 && w.ends_with(e.as_str())) else { break };
        w.truncate(w.len() - end.len());
        left -= n;
    }
    w
}

static STOP: LazyLock<HashSet<String>> = LazyLock::new(|| {
    "र वा कि तथा एवं पनि नै छ हो हुन हुने भएको भई भन्ने भनी भन्‍ने गर्ने गरी गरेको गर्न गर्दा गरिएको देखिने देखिन्छ रहेको रहने यो यस सो त्यो त्यस उक्त \
     निज निजको म हामी हाम्रो मेरो जो जुन कुन कुनै के कसरी कति कहिले किन कहाँ लागि अनि तर यदि भने सबै अन्य आफ्नो आफू हाल मिति श्री नं सम्बन्धमा सम्बन्धी \
     बारे हुन्छ सक्ने सक्छ पर्ने पर्छ पाउने पाउँछ नपाउने पाउँदैन नसक्ने सक्दैन नहुने हुँदैन नमिल्ने नपर्ने भएमा भएपछि नभई नभएको मिल्ने मिल्छ लाग्ने लाग्छ छैन होइन भए छन् थियो एक दुई यी ती हुँदा भएका गरेका बमोजिम समेत अनुसार द्वारा माथि \
     the a an of to in on for and or is are was be can may does do did by with without under from at as it that this what when who how if any not no has have had"
        .split_whitespace().map(stem).collect()
});

/// The words worth searching for, stemmed, in order, without repeats.
pub fn terms(s: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    words(&clean(s)).map(stem).filter(|w| len(w) > 1 && !STOP.contains(w) && seen.insert(w.clone())).collect()
}

/// Every token of a text, stemmed. This is what the search index holds: FTS5 only has to split on spaces.
pub fn indexable(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in words(&clean(s)) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&stem(w));
    }
    out
}

/// Stems with a space on either side, so that a phrase can be looked for with `contains`.
pub fn padded(stems: impl IntoIterator<Item = String>) -> String {
    let mut out = String::from(" ");
    for s in stems {
        out.push_str(&s);
        out.push(' ');
    }
    out
}
pub fn has_phrase(padded: &str, phrase: &[String]) -> bool {
    padded.contains(&format!(" {} ", phrase.join(" ")))
}

// --- romanized Nepali ---

fn latin(c: char) -> &'static str {
    match c {
        'क' => "k",
        'ख' => "kh",
        'ग' => "g",
        'घ' => "gh",
        'च' => "ch",
        'छ' => "chh",
        'ज' => "j",
        'झ' => "jh",
        'ट' | 'त' => "t",
        'ठ' | 'थ' => "th",
        'ड' | 'द' => "d",
        'ढ' | 'ध' => "dh",
        'ङ' | 'ञ' | 'ण' | 'न' | 'ं' | 'ँ' => "n",
        'प' => "p",
        'फ' => "ph",
        'ब' | 'व' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' => "y",
        'र' => "r",
        'ल' => "l",
        'श' | 'ष' | 'स' => "s",
        'ह' => "h",
        'अ' | 'आ' | 'ा' => "a",
        'इ' | 'ई' | 'ि' | 'ी' => "i",
        'उ' | 'ऊ' | 'ु' | 'ू' => "u",
        'ऋ' | 'ृ' => "ri",
        'ए' | 'े' => "e",
        'ऐ' | 'ै' => "ai",
        'ओ' | 'ो' => "o",
        'औ' | 'ौ' => "au",
        _ => "",
    }
}

pub fn romanize(word: &str) -> String {
    let chars: Vec<char> = fold(word).replace("क्स", "क्ष").replace("ज्ं", "ज्ञ").chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        out.push_str(latin(c));
        let vowel_follows = chars.get(i + 1).is_some_and(|n| matches!(n, '्' | 'ा'..='ौ'));
        if is_consonant(c) && !vowel_follows {
            out.push('a');
        }
    }
    if out.ends_with('a') {
        out.pop();
    }
    out
}

/// What survives any way of spelling a word in Latin letters: roughly its consonants.
pub fn skeleton(word: &str) -> String {
    let s: String = word.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    let s = re!("ksh|x").replace_all(&s, "ks");
    let s = re!("jny?|gy|gny").replace_all(&s, "g"); // ज्ञान: gyan, jnana
    let s = re!("sinha?").replace_all(&s, "sing"); // सिंह is written Singh
    let s = re!("chh?")
        .replace_all(&s, "c")
        .replace("sh", "s")
        .replace("ph", "p")
        .replace('f', "p")
        .replace(['v', 'w'], "b")
        .replace('z', "j")
        .replace('q', "k");
    let s = re!("([kgjtdb])h").replace_all(&s, "$1").replace('m', "n");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
            continue;
        }
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// A pattern that accepts the usual spelling variants of a title.
pub fn loose(title: &str) -> String {
    let s = regex::escape(title);
    let s = re!("[िी]").replace_all(&s, "[िी]");
    let s = re!("[ुू]").replace_all(&s, "[ुू]");
    let s = re!("[शषस]").replace_all(&s, "[शषस]");
    let s = re!("[बव]").replace_all(&s, "[बव]");
    let s = look!(r"(?:ङ्|ञ्|ण्|न्|म्|ं)(?=[क-ह\[])").replace_all(&s, "(?:ङ्|ञ्|ण्|न्|म्|ं)");
    re!(r"\s+").replace_all(&s, r"[\s-]*").into_owned()
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}
