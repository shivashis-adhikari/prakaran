//! What a court did with a precedent it cited. Reads the words around the citation, so it can be wrong; callers always
//! show the sentence next to the label.
//!
//! A joint bench can't overrule. It says it disagrees and sends the point to a full bench, whose judgment starts by
//! repeating that. The repetition is "referred", whichever way the full bench then goes. "overruled" is kept for the few
//! judgments that say so outright.

use std::sync::LazyLock;

use regex::{Regex, RegexSet};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use serde::{Deserialize, Serialize};

use crate::schema::Part;
use crate::text::{Mark, ascii_digits, head, is_digit, look, re};

/// Worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Treatment {
    Overruled,
    Disagreed,
    Referred,
    Distinguished,
    Followed,
    Cited,
    Argued,
}

impl Treatment {
    pub const ALL: [Self; 7] = [
        Self::Overruled,
        Self::Disagreed,
        Self::Referred,
        Self::Distinguished,
        Self::Followed,
        Self::Cited,
        Self::Argued,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Overruled => "overruled",
            Self::Disagreed => "disagreed",
            Self::Referred => "referred",
            Self::Distinguished => "distinguished",
            Self::Followed => "followed",
            Self::Cited => "cited",
            Self::Argued => "argued",
        }
    }
    pub const fn is_bad(self) -> bool {
        matches!(self, Self::Overruled | Self::Disagreed)
    }
}
impl FromSql for Treatment {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let name = value.as_str()?;
        Self::ALL.into_iter().find(|t| t.name() == name).ok_or(FromSqlError::InvalidType)
    }
}

/// Where the sentence ending at `i` stops, if one does. A danda between digits is a date (२०७३।१।१२), not a full stop.
fn end_of_sentence(text: &str, i: usize, c: char, before: Option<char>) -> Option<usize> {
    let rest = &text[i..];
    let after_digit = before.is_some_and(is_digit);
    let spaces = |s: &str| s.len() - s.trim_start().len();
    if c == '\n' {
        if after_digit && digit_danda(rest) {
            return None;
        }
        return Some(i + rest.len() - rest.trim_start_matches('\n').len());
    }
    if matches!(c, '।' | '?') && !after_digit {
        let after = &rest[c.len_utf8()..];
        if !re!(r"^\s*[०-९0-9]{1,2}\s*[।/]").is_match(after) {
            let close = after.trim_start_matches(['"', '”', '\'', '’', ')']);
            if spaces(close) > 0 {
                return Some(text.len() - close.len() + spaces(close));
            }
        }
    }
    if after_digit && (c == '।' || c.is_whitespace()) && digit_danda(rest) {
        let after = &rest.trim_start()['।'.len_utf8()..];
        return Some(text.len() - after.len() + spaces(after));
    }
    None
}
/// "नि.नं. ८५२२ । तर …": spaced on the right, and not followed by another number.
fn digit_danda(rest: &str) -> bool {
    let Some(after) = rest.trim_start().strip_prefix('।') else { return false };
    after.starts_with(char::is_whitespace) && after.trim_start().chars().next().is_some_and(|c| !is_digit(c))
}

pub fn sentences(text: &str) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut before = None;
    for (i, c) in text.char_indices() {
        if i >= start
            && let Some(stop) = end_of_sentence(text, i, c, before)
        {
            if text[start..stop].chars().nth(1).is_some() {
                out.push((start, stop));
            }
            start = stop;
        }
        before = Some(c);
    }
    if start < text.len() {
        out.push((start, text.len()));
    }
    out
}

pub fn sentence_at(text: &str, at: usize) -> Mark {
    sentences(text).into_iter().find(|&(a, z)| at >= a && at < z).unwrap_or((0, text.len()))
}

const AUTHORITY: &str = "(?:नज[िी]र|सिद्धान्त|सिद्दान्त|रा?य|रु?ू?लि[ङं]ग?|व्याख्या|प्रतिपादन|दृष्टिकोण|मान्यता)";
const AGREE_NOT: &str =
    r"सहमत\s*(?:हुन|रहन)?\s*(?:न\s*सक|नभ|सकिएन|सकिन्न|सकेन|सक्ने\s*(?:देखि|भएन|अवस्था)|सकिने\s*(?:देखि|भएन|अवस्था)|नमिल|पाइएन)";
const RULING: &str = "(?:व्याख्या|नज[िी]र|सिद्[घध]ान्त|रु?ू?लि[ङं]्?ग?|निर्णयाधार)";
const NO: &str = r"(?:नहुने|नहुँदा|नभएको|नभई|हुने\s*(?:भएन|नभ|नदेखि|देखि(?:ए|ँदै|ंदै|न्)न|अवस्था\s*(?:न|भएन|देखि(?:ए|ँदै)न))|हुन\s*(?:न\s*सक|नआउ|सक्(?:ने|दै)\s*(?:देखि(?:ए|ँदै|ंदै)न|न|भएन|अवस्था\s*(?:न|देखि(?:ए|ँदै)न|भएन|रह(?:े|ँदै)न))|सकिने\s*(?:न|भएन|देखि(?:ए|ँदै)न)|सक्दैन|आउँदैन|आएन)|हुने\s*देखिन\s*आ(?:उँदैन|एन)|हुँदैन|हुन्न|भएन|नदेखि|देखि(?:ए|ँदै|ंदै)न)";
const HERE: &str = r"(?:^|[^\x{0900}-\x{097f}])(?:प्रस्तुत|हाल|यस|यो|यहाँ)\s[^।]{0,75}";
const NAMED: &str =
    r"(?:नज[िी]र[^\s।]{0,6}|(?:प्रतिपादित|उक्त|सो|उल्लिखित|उल्लेखित|उपर्युक्त)\s(?:कानूनी\s)?सिद्धान्त[^\s।]{0,6})";
const APPLIES: &str = "(?:आकर्षित|आकृष्ट|लागू|लागु|प्रास[ङं]्?गिक|सान्दर्भिक|मेल|मिल्दो)";

static DISAGREED: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
    format!(r"(?:^|{AUTHORITY})[^\s।]{{0,8}}\s*(?:समेत)?\s*(?:सँग|संग|सित|सङ्ग)\s*(?:(?:यो|यस|प्रस्तुत|यी)\s*)?(?:संयुक्त\s*|पूर्ण\s*)?(?:इजलास|ईजलास|ईजलाश|इजलाश|बेञ्च|बेंच|बेन्च|अदालत)?[^\s।]{{0,4}}\s*(?:पूर्णतः?\s*|पनि\s*)?{AGREE_NOT}"),
    format!(r"^[^।]{{0,12}}(?:सँग|संग)\s*(?:(?:यो|यस)\s*)?(?:इजलास\s*)?{AGREE_NOT}"),
    r"(?:नज[िी]र|सिद्धान्त|व्याख्या)[^।]{0,45}(?:कायम\s*(?:रहन|राख्न|राखिरहन)\s*(?:न?मिल्ने\s*(?:देखि|भएन)|नमिल|नसक|उपयुक्त\s*(?:न|देखि(?:ए|ँदै)न)|सक(?:ि|्)ने\s*(?:भएन|देखि(?:ए|ँदै)न))|परिमार्जन\s*(?:गर्|हु|भ)|परिवर्तन\s*(?:गर्न|भएको|हुने)|उल्ट(?:िने|िएको|ाइएको)|मान्यता\s*दिन\s*(?:नमिल|नसक)|अनु[सश]रण\s*गर्न\s*(?:नमिल|नसक|सकिएन|सकिने\s*(?:भएन|देखि(?:ए|ँदै)न)))".into(),
]).unwrap()
});

// Only a full or larger bench can do this, and when it does it says so, usually with the English word in brackets.
static OVERRULED: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSet::new([
        format!(r"{RULING}[^।]{{0,60}}अमान्य\s*(?:\([^)]*\)\s*)?(?:घोष|र\s*निष्प्रभावी|ठहर|हुने)"),
        format!(r"{RULING}[^\s।]{{0,8}}\s*(?:लाई\s*)?निष्क्रिय\s*(?:गरिदि|भएको|हुने)"),
        r"कायम\s*रहन\s*नसक[^।]{0,60}अमान्य\s*घोष(?:ित|णा)".into(),
        format!(r"{RULING}[^\s।]{{0,8}}\s*(?:लाई\s*)?अब\s*(?:उप्रान्त\s*)?कायम\s*(?:रहन\s*(?:सक्ने\s*भएन|सकेन|नसक)|नरह)"),
        r"ओभर\s*-?\s*रू?ु?ल".into(),
    ])
    .unwrap()
});

static DISTINGUISHED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
    format!(r"{HERE}{APPLIES}\s*(?:देखिन\s*(?:समेत\s*)?न|{NO}|नखा|खाने?\s*(?:न|देखि(?:ए|ँदै)न))"),
    format!(r"{NAMED}[^।]{{0,45}}{APPLIES}\s*(?:{NO}|नखा|न[^ै])"),
    r"(?:सान्दर्भिकता|सम्बद्धता)\s*(?:नहु|नरह|नदेखि|देखि(?:ए|ँदै)न)".into(),
    r"(?:तथ्य|प्रकृति|विषय\s?वस्तु|परिप्रेक्ष्य|परिस्थिति|पृष्ठभूमि)[^\s।]{0,6}\s*(?:(?:र|तथा|समेत|नै|पनि|प्रस्तुत|यस|मुद्दा\S*|विवाद\S*|प्रश्न|स्थिति|अवस्था|भन्दा|सँग|संग|देखि)\s*){0,6}(?:फरक|भिन्न|बेग्लै|वैगल|अलग)".into(),
    format!(r"(?:फरक|भिन्न|बेग्लै)\s*(?:तथ्य|प्रकृति|सन्दर्भ|परिप्रेक्ष्य|पृष्ठभूमि|विषय)[^।]{{0,60}}{NAMED}"),
].iter().map(|p| Regex::new(p).unwrap()).collect()
});

fn distinguished(s: &str) -> bool {
    DISTINGUISHED.iter().flat_map(|re| re.find_iter(s)).any(|m| {
        // an Act or a jurisdiction that isn't attracted, not the precedent
        let of_law = re!("ऐन|नियम|कानू?ु?न|दफा|धारा|महल|क्षेत्र").is_match(m.as_str())
            && !re!("नज[िी]र|सिद्धान्त|फैसला|मुद्दा").is_match(m.as_str());
        // "… भन्ने तर्क", "… भन्न मिल्दैन", "फरक छ वा छैन": said by someone else, denied, or only asked
        let said = re!(r"^[^\s।]{0,8}\s*(?:छ\s*(?:वा|कि)\s*छैन|[^।]{0,18}(?:भन्ने|भन्न\s*(?:न?मिल्दैन|नमिल|सकि)|निष्कर्ष))")
            .is_match(&s[m.end()..]);
        !of_law && !said
    })
}

/// "सहमत हुन नसकिने" is just as often said of an argument, or of the order that gave leave.
fn about_something_else(s: &str) -> bool {
    re!(r"(?:परिवर्तन|परिमार्जन)\s*(?:गर्न|गर्नु|हुन)[^।]{0,60}(?:देखि(?:ए|ँदै|ंदै)न|नपर्ने|नदेखि|भएन|रहेन|छैन|हुँदैन)|संयुक्त\s*इजलासबाट\s*मिति\s*[०-९।/.]+[^।]{0,40}(?:राय|फैसला|आदेश)[^\s।]{0,6}\s*(?:सँग|संग)").is_match(s)
        || re!(r"(?:जिकिर|बहस|कथन|तर्क|दा[बव]ी|निस्सा[^।]{0,30}|माग|अनुमति[^।]{0,30}|आधार|न्यायाधीश[^।]{0,40}राय|राय\s*बाझ)[^\s।]{0,8}\s*(?:सँग|संग|सित)[^।]{0,40}सहमत").is_match(s)
}
/// Another bench's words, or this one's when it was asked to take the case: "… सहमत हुन नसकेको भनी पूर्ण इजलासमा पठाइएको".
fn reported(s: &str) -> bool {
    re!(r"सहमत[^।]{0,30}(?:सकिएन|नसके|नसक्दा|नभए|नभएको)[^\s।]{0,8}\s*(?:भनी|भनि|भन्दै|भन्ने)|सहमत[^।]{0,260}(?:पठा(?:इए|उँदा|इ\s)|(?:पे[शस]|दर्ता)\s*(?:हुन\s*आए|हुँदा|हुंदा|भई|भै)|आदेश\s*भई|निस्सा\s*प्रदान|पे[शस]\s*गर्नु\s*[\x22”]?\s*(?:भन्ने|भनी|भनि))").is_match(s)
}
fn overruled(s: &str) -> bool {
    // rules struck down, or not, on the strength of the precedent
    if re!(r"(?:ऐन|नियमावली|विनियमावली|नियम|दफा|सूचना)[^।]{0,20}\s*लाई\s*(?:अमान्य|निष्क्रिय)|(?:अमान्य|निष्क्रिय)\s*(?:घोषित\s*)?गर्न\s*(?:न|मिल्ने\s*(?:न|देखि(?:ए|ँदै|ंदै)न)|पर्ने\s*(?:न|देखि(?:ए|ँदै|ंदै)न))").is_match(s) { return false; }
    (OVERRULED.is_match(s) || look!(r"(?i)(?<!prospective\s)over\s*-?\s*rul").is_match(s).unwrap_or(false))
        && !re!(r"हो\s*(?:वा|कि)\s*होइन|पुनरावलोकन|निस्सा").is_match(s)
}
/// Cases a sentence overrules by their number in the court's register: most aren't in the reporter, so they're named that way.
/// The number can be in the sentence before: "… ०६८-CR-०९३१ को मुद्दामा … सहमत हुन सकिएन । सो मुद्दामा प्रतिपादन भएको सिद्धान्तलाई …".
pub fn overruled_cases(text: &str) -> Vec<(Mark, String)> {
    let all = sentences(text);
    let named = |i: usize| -> Vec<(Mark, String)> {
        let (a, z) = all[i];
        re!(r"[०0][०-९0-9]{2}\s*[–-]\s*(?:[A-Z]{2}|ण्फ्)\s*[–-]\s*[०-९0-9]{3,4}|(?:२०|20)[०-९0-9]{2}\s*सालको\s*[^\s।०-९]{1,6}(?:\.?\s*[^\s।०-९]{1,6}){0,3}\s*नं\.?\s*[०-९0-9]{1,5}")
            .find_iter(&text[a..z])
            // "… लाई ०७५-WF-०००४ को आदेशले अमान्य गरिसकेको": that one did the overruling
            .filter(|m| !re!(r"^\s*(?:को|मा)?\s*(?:भएको\s*)?(?:मुद्दा\S*\s*)?(?:पूर्ण\s*इजलास\S*\s*)?(?:आदेश|फैसला|निर्णय|मुद्दा)?(?:ले|बाट)\s").is_match(&text[a + m.end()..z]))
            .map(|m| ((a + m.start(), a + m.end()), case_key(m.as_str()))).collect()
    };
    let mut out: Vec<(Mark, String)> = Vec::new();
    for i in 0..all.len() {
        let s = unquoted(&text[all[i].0..all[i].1]);
        if !overruled(&s) {
            continue;
        }
        let mut found = named(i);
        if found.is_empty() && i > 0 && re!(r"^\s*(?:सो|उक्त|त्यो|ती|उल्लिखित)\s").is_match(&s)
        {
            found = named(i - 1);
        }
        for f in found {
            if !out.contains(&f) {
                out.push(f);
            }
        }
    }
    out
}
/// A case number whichever digits, dashes and spaces it's written with.
pub fn case_key(s: &str) -> String {
    ascii_digits(s).replace("ण्फ्", "NF").chars().filter(|c| c.is_alphanumeric()).collect()
}

fn followed(s: &str) -> bool {
    // a full bench that turns down the doubt a joint bench raised about it
    let stands =
        re!(r"संयुक्त\s*इजलास(?:को|बाट|ले)(?:[^।]|।[०-९]){0,60}राय\S{0,3}\s*(?:सँग|संग)\s*सहमत\s*हुन\s*सकिएन").is_match(s);
    stands || re!(r"(?:आकर्षित|लागू|लागु)\s*नहुने\s*भन्(?:न\s*(?:मिल्दैन|नमिल|सकि)|ने\s*कुनै\s*कारण\s*(?:छैन|देखि))|(?:आकर्षित|लागू|लागु|सान्दर्भिक|प्रास[ङं]्?गिक)\s*(?:नै\s*)?(?:हुने|हुन्छ|हुन\s*(?:आउने|सक्ने)|देखिन्छ|भएको)|अनु[सश]रण\s*(?:गर्|गरी|हु)|अवलम्[बव]न\s*(?:गर्|गरी|हु)|(?:नज[िी]र|सिद्धान्त)[^।]{0,30}(?:आधार(?:मा|लाई|बाट)?|अनुसार|बमोजिम|अनुरूप|अनुकूल|परिप्रेक्ष्यमा|मार्गनिर्देश|सम्मान)|सिद्धान्त\s*(?:समेत\s*)?(?:स्थापित|प्रतिपादन|प्रतिपादित|कायम)\s*(?:भ|हु|गर|रह)").is_match(s)
}

/// What the earlier judgment said is not what this one says about it. Nor is a question: "आकर्षित हुने हो वा होइन".
fn unquoted(s: &str) -> String {
    let s = re!("(^|[\\s(])[“\"‘][^”\"’]{12,}(?:[”\"’]|$)").replace_all(s, "${1}… ");
    re!(r"\S+\s+(?:हुने\s*(?:हो\s*)?|हुन्छ\s*|छ\s*)(?:वा|कि|अथवा)\s*(?:होइन|नहुने|हुँदैन|हुंदैन|छैन)")
        .replace_all(&s, "…")
        .into_owned()
}
/// Counsel's reliance on it, told in the middle of the court's own reasoning.
fn counsel(before: &str, after: &str) -> bool {
    re!(r"(?:अधिवक्ता|कानू?ु?न\s*व्यवसायी)[^\s।]{0,8}ले\s").is_match(before)
        && re!(r"(?:भनी|भनि|भन्ने|भन्दै|भनेर)[^।]{0,60}(?:बहस|जिकिर|तर्क|उल्लेख)|बहस\s*(?:गर्नु|प्रस्तुत|को\s*क्रम)").is_match(after)
}

/// `nexts`: where the citations after this one start and stop. Words after another citation are about that one.
pub fn treatment(text: &str, start: usize, stop: usize, part: Part, nexts: &[Mark]) -> Treatment {
    if matches!(part, Part::Facts | Part::Head) {
        return Treatment::Argued;
    }
    let all = sentences(text);
    let Some(i) = all.iter().position(|&(a, z)| start >= a && start < z) else { return Treatment::Cited };
    let mut end = all[i].1;
    // a passage quoted from it can have full stops of its own; what the court makes of it comes after
    if let Some(open) = text.get(stop..end).and_then(|t| t.rfind('“'))
        && !text[stop + open..end].contains('”')
        && let Some(close) = head(&text[stop + open..], 1500).find('”')
    {
        end = all.iter().find(|&&(a, z)| stop + open + close >= a && stop + open + close < z).map_or(end, |s| s.1);
    }
    let (mut from, mut to) = (stop, end);
    for &(a, z) in nexts {
        if a < from || a >= to {
            continue;
        }
        // "नि.नं. २६३४ र ने.का.प. २०४७ मा प्रकाशित नि.नं. ४२०८": what is said afterwards is said of both
        let listed = re!(r"^[)\s]*(?:र|तथा|एवं)\s[^।]{3,140}(?:वि\.|विरु?ू?द्ध)[^।]{3,140}(?:मुद्दा|रिट)[^।]{0,12}[(]$").is_match(&text[from..a]) || re!("^[\\s,()“”\"]*(?:मा\\s*(?:प्रकाशित|प्रतिपादित)?\\s*(?:भएको|भएका)?)?[\\s,()]*(?:(?:र|तथा|एवं|एवम्|वा)\\s*)?[\\s,()]*$").is_match(&text[from..a]);
        if listed { from = z } else { to = a }
    }
    let after = unquoted(text.get(from..to).unwrap_or(""));
    // the next sentence counts only when it plainly talks about what was just cited
    let next =
        all.iter().find(|s| s.0 >= end).filter(|_| to == end).map(|&(a, z)| unquoted(&text[a..z])).unwrap_or_default();
    let points_back = re!(r"^\s*(?:तर\s*)?(?:(?:उक्त|उपर्युक्त|उल्ले?खित|उल्लिखित|सो|यो|यी|ती|त्यो|त्यस्तो|यस्तो|माथि\s*उल्ले?खित|माथि\s*उल्लिखित)\s)[^।]{0,60}(?:नज[िी]र|सिद्धान्त|फैसला|आदेश|मुद्दा|व्याख्या)").is_match(&next);
    let about = if points_back { next.as_str() } else { "" };

    for s in [after.as_str(), about] {
        if overruled(s) {
            return Treatment::Overruled;
        }
        if DISAGREED.is_match(s) && !about_something_else(s) {
            return if reported(s) { Treatment::Referred } else { Treatment::Disagreed };
        }
    }
    if distinguished(head(&after, 420)) || distinguished(about) {
        return Treatment::Distinguished;
    }
    if counsel(&text[all[i].0..start], &after) {
        return Treatment::Argued;
    }
    if followed(head(&after, 320)) || followed(about) {
        return Treatment::Followed;
    }
    Treatment::Cited
}
