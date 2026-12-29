//! Finds citations in Nepali legal writing: NKP precedents, Acts and their sections, and the Constitution.

use std::collections::HashMap;
use std::sync::LazyLock;

use fancy_regex::{Captures, Regex as Look};
use regex::{Regex, RegexBuilder};

use crate::laws::{is_constitution, law_key};
use crate::text::{Mark, ascii_digits, head, is_digit, is_nepali, look, loose, number, re, tail};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Precedent {
    pub start: usize,
    pub stop: usize,
    /// निर्णय नं.
    pub number: Option<i64>,
    pub year: Option<i64>,
    /// अङ्क
    pub issue: Option<String>,
    /// भाग
    pub volume: Option<i64>,
    pub page: Option<String>,
    /// प्रकरण
    pub pin: Option<i64>,
}
impl Precedent {
    pub fn first_page(&self) -> Option<i64> {
        leading_number(self.page.as_deref()?).filter(|n| *n > 0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LawRef {
    pub start: usize,
    pub stop: usize,
    /// Title as written, without the year.
    pub law: String,
    pub year: Option<i64>,
    /// "12", "12क", with any sub-section dropped.
    pub sections: Vec<String>,
}

pub fn leading_number(s: &str) -> Option<i64> {
    s[..s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len())].parse().ok()
}
/// ०५७ and २०५७ are the same year.
fn full_year(s: &str) -> Option<i64> {
    match number(&s.replace(['O', 'o'], "0"))? {
        y @ 0..100 => Some(2000 + y),
        y @ 2000..2200 => Some(y),
        _ => None,
    }
}
fn caught<'t>(re: &Look, s: &'t str) -> Option<Captures<'t, str>> {
    re.captures(s).ok().flatten()
}
fn starts_with_digit(s: &str) -> bool {
    s.starts_with(is_digit)
}

const N: &str = "[०-९0-9]";
/// २०६५, ०६५, 2065. Typists mix the two kinds of digit, and hit O for 0.
const Y: &str = "[२2][०0Oo][०-९0-9Oo]{2}|[०0][०-९0-9]{2}";
const NUMBER: &str = r"(?:नि(?:र्णय)?\s*\.?\s*(?:नं|न|नम्बर|नम्वर|संख्या)[\s.:ः–-]*|(?:ni\.?\s?na\.?|Dec(?:ision|\.)?\s*(?:Nos?\.?|Numbers?))[\s:]*|D\.?\s?N\.?)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    Number,
    Issue,
    Volume,
    Page,
    Pin,
    Year,
    /// A month or the kind of bench. Says nothing about which decision it is.
    Skip,
}

/// What may follow "ने.का.प.", in any order.
static PIECES: LazyLock<Vec<(Piece, Look)>> = LazyLock::new(|| {
    [
        (Piece::Number, format!(r"(?i)^{NUMBER}\s*({N}{{1,7}})(?!{N})")),
        (Piece::Issue, format!(r"(?i)^(?:अङ्क|अंक|अँक|अं\.?\s?क\.?|संख्या|Issue|No\.)\s*[-–:]?\s*({N}{{1,2}}(?:\s*[/,–-]\s*{N}{{1,2}}(?!{N}))?)")),
        (Piece::Volume, format!(r"(?i)^(?:भाग|Vol(?:ume|\.)?)\s*[-–:]?\s*({N}{{1,3}})")),
        (Piece::Page, format!(r"(?i)^(?:पृष्ठ|पृष्ट|पेज|पाना|पृ\s*\.?|p(?:age|p)?\.?)\s*(?:नं\.?|संख्या|सं\.?)?\s*[-–:]?\s*({N}{{1,4}}(?:\s*(?:[-–]|देखि)\s*{N}{{1,4}}(?:\s*सम्म)?)?)")),
        (Piece::Pin, format!(r"(?i)^(?:प्रकरण|प्र\.|अनुच्छेद|para(?:graph)?s?\.?)\s*(?:नं\.?|नम्बर|संख्या)?\s*[-–:]?\s*({N}{{1,3}})")),
        (Piece::Year, format!(r"^(?:(?:वि\s*\.?\s*सं\s*\.?|सं?वत्|सम्वत्)\s*)?({Y})(?!{N})\s*(?:सालको|साल|(?i:B\.?\s?S\.?))?")),
        (Piece::Skip, r"^(?:वैशाख|बैशाख|जेष्ठ|ज्येष्ठ|जेठ|आषाढ|असार|श्रावण|साउन|भाद्र|भदौ|आश्विन|असोज|कार्तिक|कात्तिक|मार्ग|मंसिर|मङ्सिर|पौष|पौस|पुस|माघ|फाल्गुण|फाल्गुन|फागुन|चैत्र|चैत)(?:\s*महिना)?|^(?:विशेषाङ्क|विशेषांक|पूर्ण\s*इजलास|संयुक्त\s*इजलास)".into()),
    ].into_iter().map(|(p, s)| (p, Look::new(&s).unwrap())).collect()
});

pub fn precedents(text: &str) -> Vec<Precedent> {
    let reporter = re!(
        r"(?i)(?:ने\s*\.?\s*का\s*\.?\s*प\s*\.?|नेकाप\.?|नेपाल\s*(?:कानून|कानुन|कानूुन)\s*पत्रिका|(?-u:\b)N\.?\s?K\.?\s?P\.?|Ne\.\s?Ka\.\s?Pa\.|Nepal Law Reporter|Nepal Ka?n[ou]+n Patrika)"
    );
    let mut out: Vec<Precedent> = Vec::new();
    let mut from = 0;
    while let Some(m) = reporter.find_at(text, from) {
        from = m.end();
        let Some((mut r, mut i)) = after_reporter(text, m.start(), m.end()) else { continue };
        // the number may come before the reporter: निर्णय नं. ७८८० (ने.का.प. २०६५)
        if r.number.is_none() {
            static BEFORE: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(&format!(r"(?i){NUMBER}\s*({N}{{1,5}})[\s,;(–-]*$")).unwrap());
            if let Some(c) = BEFORE.captures(tail(&text[..r.start], 40)) {
                r.number = number(&c[1]);
                r.start -= c[0].len();
            }
        }
        r.stop = i;
        out.push(r.clone());
        // "नि.नं. २८५६, १८०७ र १९०२"
        if r.number.is_some() {
            i = more(text, i, &r, &mut out);
        }
        from = from.max(i);
    }

    // A bare number counts only where the words around it are about precedent. Offices number their decisions too.
    static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i){NUMBER}\s*({N}{{2,5}})")).unwrap());
    let mut from = 0;
    while let Some(c) = BARE.captures_at(text, from) {
        let (start, stop) = (c.get(0).unwrap().start(), c.get(0).unwrap().end());
        let rest = &text[stop..];
        if starts_with_digit(rest) || re!(r"^\s*[/।.-]\s*[०-९0-9]").is_match(rest) {
            from = start + text[start..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        from = stop;
        if out.iter().any(|r| start < r.stop && r.start < stop) {
            continue;
        }
        let around = &text[start - tail(&text[..start], 90).len()..stop + head(rest, 90).len()];
        // "२०५० सालको नि.नं. ७९१५", "नि.नं. ७९१५ (२०५०)"
        static YEARS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
            [
                format!(r"({Y})\s*(?:साल)?(?:को|मा)?[\s,]*(?:प्रकाशित\s*)?$"),
                format!(r"^\s*[(\[]\s*({Y})\s*(?i:B\.?\s?S\.?)?\s*[)\]]"),
            ]
            .map(|s| Regex::new(&s).unwrap())
        });
        let before = YEARS[0].captures(tail(&text[..start], 30));
        let after = YEARS[1].captures(rest);
        if !re!(r"(?i)नज[िी]र|सिद्धान्त|सर्वोच्च|प्रतिपादित|इजलास|precedent|Supreme").is_match(around)
        {
            continue;
        }
        let year = before.or(after).and_then(|c| full_year(&c[1]));
        let pin = re!(r"^[\s,()]*(?:को)?\s*(?:प्रकरण|प्र\.)\s*(?:नं\.?|नम्बर)?\s*([०-९0-9]{1,3})")
            .captures(head(rest, 40))
            .and_then(|c| number(&c[1]));
        let r = Precedent { start, stop, number: number(&c[1]), year, pin, ..Default::default() };
        out.push(r.clone());
        more(text, stop, &r, &mut out);
    }
    out.sort_by_key(|r| r.start);
    out
}

/// Reads year, number, issue and the rest after the reporter's name. Returns the citation and where it ends.
fn after_reporter(text: &str, start: usize, stop: usize) -> Option<(Precedent, usize)> {
    let mut r = Precedent { start, stop, ..Default::default() };
    let mut i = stop;
    'scan: loop {
        let mut j = text.len()
            - text[i..]
                .trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, ',' | ';' | '.' | '।' | '(' | ')' | '[' | ']' | '–' | '-' | ':')
                })
                .len();
        // "ने.का.प. २०६० मा प्रकाशित नि.नं. …", "२०६० सालको अङ्क १ को नि.नं. …"
        let joined = (r.year.is_some() || r.number.is_some()).then(|| re!(r"^(?:(?:को|का|मा)[\s,]+)?(?:(?:फैसला|निर्णय|आदेश)को\s+)?(?:(?:प्रकाशित|प्रतिपादित|उल्लिखित|उल्लेखित|मुद्रित)\s+(?:(?:भएको|रहेको)\s+)?)?").find(&text[j..])).flatten().map_or(0, |m| m.end());
        j += joined;
        for (piece, re) in PIECES.iter() {
            if joined > 0 && *piece == Piece::Year {
                continue;
            }
            let Some(c) = caught(re, &text[j..]) else { continue };
            let value = c.get(1).map_or("", |m| m.as_str());
            // "नि.नं." at the head of a column, and the first row's serial number
            if *piece == Piece::Number && value.chars().nth(2).is_none() && c[0].contains('\n') {
                continue;
            }
            let taken = match piece {
                Piece::Number => r.number.is_some(),
                Piece::Issue => r.issue.is_some(),
                Piece::Volume => r.volume.is_some(),
                Piece::Page => r.page.is_some(),
                Piece::Pin => r.pin.is_some(),
                Piece::Year => r.year.is_some(),
                Piece::Skip => false,
            };
            if taken {
                break 'scan;
            } // a second year or number starts another citation
            let tight = || Some(ascii_digits(value).split_whitespace().collect::<String>());
            match piece {
                Piece::Number => r.number = number(value),
                Piece::Issue => r.issue = tight(),
                Piece::Volume => r.volume = number(value),
                Piece::Page => r.page = tight(),
                Piece::Pin => r.pin = number(value),
                Piece::Year => r.year = full_year(value),
                Piece::Skip => {}
            }
            i = j + c.get(0).unwrap().end();
            continue 'scan;
        }
        break;
    }
    if i == stop {
        return None;
    }
    // नेकाप २०४१/४७७/२००५ is year/page/number
    if let Some(c) = caught(
        look!(r"^[\s,(]*(२०[०-९0-9]{2}|०[०-९0-9]{2})\s*/\s*([०-९0-9]{1,4})\s*/\s*([०-९0-9]{3,5})(?![०-९0-9])"),
        &text[stop..],
    ) {
        r.year = full_year(&c[1]);
        r.page = Some(ascii_digits(&c[2]));
        r.number = number(&c[3]);
        r.issue = None;
        i = stop + c.get(0).unwrap().end();
    }
    // ने.का.प. २०६५/१/नि.नं. ७९१५ is year/issue/number
    if r.number.is_none()
        && let Some(c) = caught(&SLASHED, &text[stop..])
    {
        r.year = full_year(&c[1]);
        r.issue = Some(ascii_digits(&c[2]));
        r.number = number(&c[3]);
        i = stop + c.get(0).unwrap().end();
    }
    (r.year.is_some() || r.number.is_some()).then_some((r, i))
}
static SLASHED: LazyLock<Look> = LazyLock::new(|| {
    Look::new(&format!(
        r"(?i)^[\s,(]*(२०{N}{{2}}|0?20[0-9]{{2}}|०{N}{{2}})\s*/\s*({N}{{1,2}})\s*/\s*{NUMBER}\s*({N}{{1,5}})(?!{N})"
    ))
    .unwrap()
});

/// More numbers after the first: ", १८०७ र १९०२".
fn more(text: &str, mut i: usize, first: &Precedent, out: &mut Vec<Precedent>) -> usize {
    let next = look!(
        r"^\s*(?:,|र|तथा|एवं|and|&)\s*([०-९0-9]{3,5})(?![०-९0-9]|\s*[/।.-]\s*[०-९0-9]|\s*(?:साल|रु|रू|जना|दिन|वर्ष|महिना|प्रतिशत|सय|हजार|लाख|करोड|वटा|पटक|बिगाहा|रोपनी|पृष्ठ))"
    );
    loop {
        // "ने.का.प. २०६५, नि.नं. ७९१५ र २०७०, नि.नं. ९०५४": the reporter is named once, or again as "ऐ."
        let gap = re!(r"^[\s)\]]*(?:मा\s+)?(?:[,;]\s*)?(?:(?:र|तथा|एवं|and|&)\s+)?(?:ऐ\s*\.\s*)?")
            .find(&text[i..])
            .map_or(0, |m| m.end());
        if gap > 0
            && re!(r"^(?:[२2][०0Oo]|[०0])[०-९0-9Oo]{2}").is_match(&text[i + gap..])
            && let Some((r, to)) = after_reporter(text, i + gap, i + gap)
            && r.year.is_some()
            && r.number.is_some()
        {
            i = to;
            out.push(Precedent { stop: to, ..r });
            continue;
        }
        let Some(c) = caught(next, &text[i..]) else { break };
        let m = c.get(1).unwrap();
        let value = number(m.as_str());
        if value.is_some_and(|v| v < 1000) && first.number.is_some_and(|n| n > 2000) {
            break;
        } // a page, or a sum
        if value.is_some_and(|v| (2000..2090).contains(&v)) {
            break;
        } // a year
        out.push(Precedent {
            start: i + m.start(),
            stop: i + m.end(),
            number: value,
            volume: first.volume,
            ..Default::default()
        });
        i += m.end();
    }
    i
}

// --- laws ---

const YEAR: &str = r"(?:\s*[,،]?\s*\(?(२०[०-९0-9]{2}|20[0-9]{2}|०[०-९0-9]{2})(?![०-९0-9])\)?(?:\s*साल)?)";
/// With what may close a title in quotation marks or bold.
const OF: &str = "(?:[”\"’»*]*\\s*(?:को|का|मा))";
const UNIT: &str = r"(?:दफा|धारा|नियम)(?:हरू|हरु)?(?:\s*(?:नं\.?|नम्बर))?";
static LIST: LazyLock<String> = LazyLock::new(|| {
    let one = format!(r"{N}{{1,3}}(?!{N})(?:\s?(?!र)[क-ह]{{1,2}}(?:{N}{{1,2}}|(?![\x{{0900}}-\x{{097f}}])))?"); // दफा १०७क, २४घ१; र alone means "and"
    let sub = r"(?:\s*को\s*उपदफा)?(?:\s*\(\s*[^()\s]{1,4}\s*\))*";
    format!(
        r"{one}{sub}(?:\s*(?:,|र|तथा|वा|एवं|देखि|and|-|–)\s*(?:{UNIT}\s*)?{one}(?!\s*(?:साल|वर्ष|दिन|महिना|लाख|हजार|जना|प्रतिशत|रु|रू)){sub})*"
    )
});

/// Chapters of the old Muluki Ain, cited by paragraph: "अंशबन्डाको ३० नं."
const CHAPTERS: &str = "अदालती बन्दोबस्त|अ.बं.|अ. बं.|अंशबन्डा|अंशबण्डा|अंश बण्डा|अपुताली|लेनदेन व्यवहार|दान बकस|दान बक्स|रजिष्ट्रेशन|रजिस्ट्रेशन|जग्गा मिच्ने|जग्गा पजनी|\
    जग्गा आवाद गर्ने|ज्यानसम्बन्धी|ज्यान सम्बन्धी|जबरजस्ती करणी|जवरजस्ती करणी|आशय करणी|लोग्ने स्वास्नी|स्त्री अंश धन|दण्ड सजाय|किर्ते कागज|ठगी|चोरी|कुटपिट|लुटपिट|धर्मपुत्र|\
    विहावरी|बिहावरी|साहु आसामी|साहू आसामी|घर बनाउने|गुठी|नासो धरौट|जीउ मास्ने बेच्ने|हाडनाता करणी|बेइज्जती|गाली बेइज्जती|आगो लगाउने|अड्डाखाना|अड्डा वा कारपर्दाज|कल्याणधन|ज्याला मजुरी";
static CHAPTER: LazyLock<(Regex, Look)> = LazyLock::new(|| {
    let names = CHAPTERS.split('|').map(loose).collect::<Vec<_>>().join("|");
    let rest = r"(?:को\s*महल)?(?:को|का)?\s*(?:दफा\s*)?";
    (
        Regex::new(&format!("(?:{names}){rest}{N}")).unwrap(),
        Look::new(&format!(
            r"(?:मुलुकी\s*ऐन{YEAR}?\s*(?:को)?\s*[,]?\s*)?({names}){rest}({})\.?\s*(?:नं\.?|नम्बर|न\.)",
            *LIST
        ))
        .unwrap(),
    )
});

/// What may follow a title: year, a note in brackets, and the sections. Groups: year, sections.
static AFTER_TITLE: LazyLock<Look> = LazyLock::new(|| {
    Look::new(&format!(r"^{YEAR}?\s*(?:\([^)]{{3,40}}\))?\s*{OF}?\s*(?:{UNIT}\s*({}))?", *LIST)).unwrap()
});
static AFTER_CONSTITUTION: LazyLock<Look> = LazyLock::new(|| {
    Look::new(&format!(r"^{YEAR}?\s*{OF}?[\s,]*(?:(?:{UNIT}|Article|Art\.)\s*({}))?", *LIST)).unwrap()
});
static AFTER_YEAR: LazyLock<Look> =
    LazyLock::new(|| Look::new(&format!(r"^\s*(?:\([^)]{{3,40}}\))?\s*{OF}?\s*{UNIT}\s*({})", *LIST)).unwrap());

/// भू.सं. ऐन, नि.से. ऐन and the like.
static SHORTENED: LazyLock<Look> = LazyLock::new(|| {
    Look::new(&format!(r"(?<![\x{{0900}}-\x{{097f}}])((?:[क-ह][\x{{093e}}-\x{{094d}}\x{{0902}}क-ह]{{0,3}}\.\s?){{2,3}})ऐन{YEAR}(?:\s*{OF}?\s*{UNIT}\s*({}))?", *LIST)).unwrap()
});
fn spelled_out(short: &str) -> Option<&'static str> {
    [
        (re!(r"^भू\.?\s*स"), "भूमि सम्बन्धी ऐन"),
        (re!(r"^नि\.?\s*से"), "निजामती सेवा ऐन"),
        (re!(r"^न्या\.?\s*प्र"), "न्याय प्रशासन ऐन"),
        (re!(r"^भ्र\.?\s*नि"), "भ्रष्टाचार निवारण ऐन"),
        (re!(r"^स\.?\s*मु"), "सरकारी मुद्दा सम्बन्धी ऐन"),
        (re!(r"^प्र\.?\s*सु"), "न्याय प्रशासन सुधार ऐन"),
        (re!(r"^प्रमा\."), "प्रमाण ऐन"),
        (re!(r"^मा\.?\s*पो"), "मालपोत ऐन"),
        (re!(r"^ला\.?\s*औ"), "लागू औषध (नियन्त्रण) ऐन"),
    ]
    .into_iter()
    .find(|(re, _)| re.is_match(short))
    .map(|(_, full)| full)
}

/// Finds laws by the titles it's given, and by anything that ends in ऐन, संहिता or नियमावली with a year after it.
pub struct LawScanner {
    known: Option<Regex>,
    keys: std::collections::HashSet<String>,
}

impl LawScanner {
    pub fn new<'a>(titles: impl IntoIterator<Item = &'a str>) -> Self {
        let mut titles: Vec<&str> =
            titles.into_iter().filter(|t| t.chars().nth(5).is_some() && !is_constitution(t) && begins(t)).collect();
        titles.sort_by_key(|t| std::cmp::Reverse(t.chars().count()));
        let mut seen = std::collections::HashSet::new();
        titles.retain(|t| seen.insert(*t));
        // "देवानी संहिता" for मुलुकी देवानी संहिता
        let all = titles
            .iter()
            .map(|t| match t.strip_prefix("मुलुकी ") {
                Some(t) if t.ends_with("संहिता") => format!(r"(?:मुलुकी\s*)?{}", loose(t)),
                _ => loose(t),
            })
            .collect::<Vec<_>>()
            .join("|");
        Self {
            keys: titles.iter().map(|t| law_key(t)).collect(),
            known: (!titles.is_empty())
                .then(|| RegexBuilder::new(&all).size_limit(1 << 28).dfa_size_limit(1 << 26).build().unwrap()),
        }
    }

    pub fn scan(&self, text: &str) -> Vec<LawRef> {
        let mut out = Found { text, refs: Vec::new() };
        constitutions(&mut out);
        shortened(&mut out);
        if let Some(known) = &self.known {
            let mut from = 0;
            while let Some(m) = known.find_at(text, from) {
                from = m.end();
                if text[..m.start()].ends_with(|c| matches!(c, '\u{0900}'..='\u{0963}')) {
                    continue;
                } // भूउपयोग ऐन isn't an उपयोग ऐन
                let Some(c) = caught(&AFTER_TITLE, &text[m.end()..]) else { continue };
                from += c.get(0).unwrap().end();
                if c.get(1).is_none() && c.get(2).is_none() {
                    continue;
                }
                let (lead, list) = section_ahead(text, m.start(), c.get(2).map(|l| l.as_str()));
                out.add((m.start() - lead, from), m.as_str(), c.get(1).map(|y| y.as_str()), list);
            }
        }
        chapters(&mut out);
        in_english(&mut out);
        titled(&mut out, &self.keys);
        out.refs.sort_by_key(|r| r.start);
        out.refs
    }

    /// And "सोही ऐनको दफा ९९", which is the Act named last. "उक्त ऐन" may be an earlier one, so for that only one can have been named.
    pub fn scan_draft(&self, text: &str) -> Vec<LawRef> {
        static SAME: LazyLock<Look> = LazyLock::new(|| {
            Look::new(&format!(r"(?<![\x{{0900}}-\x{{097f}}])(सोही|ऐ\.|उही|उक्त|सो|उल्लिखित)\s+(ऐन|संहिता|नियमावली|संविधान){OF}?\s*{UNIT}\s*({})", *LIST)).unwrap()
        });
        let mut refs = self.scan(text);
        let plain = refs.len();
        for c in SAME.captures_iter(text).flatten() {
            let m = c.get(0).unwrap();
            if refs[..plain].iter().any(|r| m.start() < r.stop && r.start < m.end()) {
                continue;
            }
            let kind = |r: &&LawRef| match &c[2] {
                "ऐन" => !r.law.contains("नियम") && !is_constitution(&r.law),
                k => r.law.contains(k),
            };
            let near = tail(&text[..m.start()], 700);
            let near = m.start() - near[near.rfind("\n\n").map_or(0, |i| i + 2)..].len();
            let mut named = refs[..plain].iter().filter(|r| r.start >= near && r.stop <= m.start()).filter(kind);
            let Some(last) = named.next_back().map(|r| (r.law.clone(), r.year)) else { continue };
            if !matches!(&c[1], "सोही" | "ऐ." | "उही") && named.any(|r| r.law != last.0) {
                continue;
            }
            refs.push(LawRef { start: m.start(), stop: m.end(), law: last.0, year: last.1, sections: sections(&c[3]) });
        }
        refs.sort_by_key(|r| r.start);
        refs
    }
}

/// Without the letter it has in a list: "(क) बिक्री कर ऐन".
fn unlettered(title: &str) -> &str {
    &title[re!(r"^(?:\s*\([^)\s]{1,4}\)\s*)+").find(title).map_or(0, |m| m.end())..]
}

struct Found<'t> {
    text: &'t str,
    refs: Vec<LawRef>,
}
impl Found<'_> {
    fn add(&mut self, (start, stop): Mark, law: &str, year: Option<&str>, list: Option<&str>) {
        let raw = &self.text[start..stop];
        let stop = start + re!(r"[\s,]*(?:को|का|मा)?\s*$").find(raw).map_or(raw.len(), |m| m.start());
        if self.refs.iter().any(|r| start < r.stop && r.start < stop) {
            return;
        }
        let law = unlettered(law).split_whitespace().collect::<Vec<_>>().join(" ");
        self.refs.push(LawRef {
            start,
            stop,
            law,
            year: year.and_then(full_year),
            sections: list.map(sections).unwrap_or_default(),
        });
    }
}

fn constitutions(out: &mut Found) {
    let text = out.text;
    let name = re!(
        r"(?:नेपालको\s*)?अन्तरिम\s*संविधान|नेपाल\s*अधिराज्यको\s*संविधान|नेपालको\s*(?:अन्तरिम\s*शासन\s*विधान|संविधान)|संविधान|Constitution(?:\s+of\s+Nepal)?"
    );
    let mut from = 0;
    while let Some(m) = name.find_at(text, from) {
        // the end of a longer word, such as असंविधान, or an Act about the Constituent Assembly (संविधान सभा ... ऐन)
        if m.as_str().starts_with(['स', 'अ']) && text[..m.start()].chars().next_back().is_some_and(is_nepali) {
            from = m.start() + 'स'.len_utf8();
            continue;
        }
        if re!(r"^\s*सभा").is_match(&text[m.end()..]) {
            from = m.end();
            continue;
        }
        from = m.end();
        if m.as_str().starts_with('C')
            && let Some(c) = re!(r"(?i)(?:Article|Art\.)\s*([0-9]{1,3})(?:\([0-9a-z]\))*\s+of\s+the\s+$")
                .captures(tail(&text[..m.start()], 40))
        {
            out.add((m.start() - c[0].len(), m.end()), m.as_str(), None, Some(&c[1]));
            continue;
        }
        let Some(c) = caught(&AFTER_CONSTITUTION, &text[m.end()..]) else { continue };
        from += c.get(0).unwrap().end();
        if c.get(1).is_some() || c.get(2).is_some() {
            out.add((m.start(), from), m.as_str(), c.get(1).map(|y| y.as_str()), c.get(2).map(|l| l.as_str()));
        }
    }
}

/// The English names of an Act, its title here and its year.
pub fn english_acts() -> impl Iterator<Item = (std::str::Split<'static, char>, &'static str, i64)> {
    include_str!("../data/acts.txt").lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut part = l.split('|');
        Some((part.next()?.split('/'), part.next()?, part.next()?.parse().ok()?))
    })
}
/// An Act's title and year, by its English name.
type Titles = HashMap<&'static str, (&'static str, i64)>;
static ENGLISH: LazyLock<(Regex, Titles)> = LazyLock::new(|| {
    let names: Titles =
        english_acts().flat_map(|(names, title, year)| names.map(move |n| (n, (title, year)))).collect();
    let mut all: Vec<String> = names.keys().map(|n| regex::escape(n).replace(' ', r"\s+")).collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.len()));
    (Regex::new(&format!(r"(?i)\b(?:(?:Muluki|National|Nepal)\s+)*({})\b", all.join("|"))).unwrap(), names)
});
const SECTIONS: &str = r"\b(?:Sections?|Secs?\.?|Ss?\.)\s*([0-9]{1,3}[A-Za-z]?\b(?:\s*\([0-9A-Za-z]{1,4}\))*(?:(?:\s*,\s*(?:and\s)?|\s*(?:&|-|–)\s*|\s+(?:and|or|to)\s+)(?:Sections?\s*)?[0-9]{1,3}[A-Za-z]?\b(?:\s*\([0-9A-Za-z]{1,4}\))*)*)";

static BEFORE_ENGLISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i){SECTIONS}\s+(?:of|under|in)\s+(?:the\s+)?$")).unwrap());
static AFTER_ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^(?:[\s,]*\(?((?:19|20)[0-9]{{2}})\b(?:\s*(?:B\.?S\.?|A\.?D\.?))?\)?(?:\s*\((?:19|20)[0-9]{{2}}[^)]{{0,6}}\))?)?(?:[\s,(]*{SECTIONS})?")).unwrap()
});

/// "Section 54 of the Evidence Act, 2031", "National Civil (Code) Act, 2017 (2074), s. 422"
fn in_english(out: &mut Found) {
    let text = out.text;
    let (names, titles) = &*ENGLISH;
    for c in names.captures_iter(text) {
        let m = c.get(0).unwrap();
        let (title, bs) = titles[c[1].to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ").as_str()];
        let a = AFTER_ENGLISH.captures(&text[m.end()..]).unwrap();
        let near = tail(&text[..m.start()], 120);
        // the Indian Evidence Act, 1872; the Arbitration Act 1996 of England
        if re!(r"(?i)\b(?:Indian?|India's|English|British|U\.?K\.?|American|Pakistani?|Bangladeshi?|Malaysian?|Singapore|Australian?|Canadian?|French|German|Swiss|Federal|Uniform|Model|भारतीय|भारतको|बेलायतको|बेलायती|अमेरिकाको|अमेरिकी|पाकिस्तानको|सिङ्गापुरको)\s+$").is_match(near)
            || re!(r"^[\s,(]*(?:1[0-8][0-9]{2}\b|(?:[0-9]{4}\)?[\s,]*)?(?:of|in)\s+(?:India|England|the U|Pakistan|Bangladesh|Singapore|Malaysia|Australia|Canada))").is_match(&text[m.end()..]) { continue; }
        let b = BEFORE_ENGLISH.captures(near);
        let list = b.as_ref().and_then(|b| b.get(1)).or(a.get(2)).map(|l| in_nepali_letters(l.as_str()));
        // Translations give the year in A.D. as often as not
        let year = a
            .get(1)
            .and_then(|y| y.as_str().parse::<i64>().ok())
            .map(|y| if y + 57 == bs || y + 56 == bs { bs } else { y }.to_string());
        if list.is_none() && year.is_none() || year.as_deref().is_some_and(|y| y.starts_with("19")) {
            continue;
        }
        let start = m.start() - b.as_ref().map_or(0, |b| b[0].len());
        out.add((start, m.end() + a[0].len()), title, year.as_deref(), list.as_deref());
    }
}

/// दफा १०७क is "Section 107A" in translation, and "to" is देखि.
fn in_nepali_letters(list: &str) -> String {
    let list = re!(r"\([^()]*\)").replace_all(list, "");
    let list = re!(r"(?i)\s+to\s+").replace_all(&list, " देखि ").into_owned();
    re!(r"([0-9])([A-Za-z])\b")
        .replace_all(&list, |c: &regex::Captures| {
            format!(
                "{}{}",
                &c[1],
                "कखगघङचछजझञटठडढणतथदधनपफबभमय"
                    .chars()
                    .nth((c[2].to_ascii_uppercase().as_bytes()[0] - b'A') as usize)
                    .unwrap()
            )
        })
        .into_owned()
}

fn shortened(out: &mut Found) {
    let text = out.text;
    if !re!(r"\.\s?ऐन").is_match(text) {
        return;
    }
    for c in SHORTENED.captures_iter(text).flatten() {
        let m = c.get(0).unwrap();
        if let Some(full) = spelled_out(&c[1]) {
            out.add((m.start(), m.end()), full, c.get(2).map(|y| y.as_str()), c.get(3).map(|l| l.as_str()));
        }
    }
}

fn chapters(out: &mut Found) {
    let text = out.text;
    let (likely, exact) = &*CHAPTER;
    if !likely.is_match(text) {
        return;
    }
    for c in exact.captures_iter(text).flatten() {
        let m = c.get(0).unwrap();
        let name = re!(r"^अ\.\s?[बव]\S*$").replace(&c[2], "अदालती बन्दोबस्त").into_owned();
        out.add(
            (m.start(), m.end()),
            &format!("मुलुकी ऐन, {name}"),
            Some(c.get(1).map_or("२०२०", |y| y.as_str())),
            c.get(3).map(|l| l.as_str()),
        );
    }
}

/// False for the tail of a title: "सम्बन्धी ऐन", "(नियन्त्रण) ऐन".
fn begins(title: &str) -> bool {
    !re!(r"^(?:\(|[^\s(]*\)|सम[््]?[बव]न्ध|विषयक\s)").is_match(title)
}

/// "दफा ५४, प्रमाण ऐन, २०३१": how far before the title the section starts, and the section, unless one follows.
fn section_ahead<'t>(text: &'t str, start: usize, after: Option<&'t str>) -> (usize, Option<&'t str>) {
    static AHEAD: LazyLock<Look> = LazyLock::new(|| Look::new(&format!(r"{UNIT}\s*({})\s*,\s*$", *LIST)).unwrap());
    if after.is_some() {
        return (0, after);
    }
    match caught(&AHEAD, tail(&text[..start], 40)) {
        Some(c) => (c.get(0).unwrap().as_str().len(), c.get(1).map(|l| l.as_str())),
        None => (0, None),
    }
}

/// Anything called an ऐन, संहिता and so on, with a year. The title is whatever follows the last joining word.
fn titled(out: &mut Found, keys: &std::collections::HashSet<String>) {
    let text = out.text;
    let kind =
        re!(r"(ऐन|संहिता|नियमावली|विनियमावली|अध्यादेश|नियम|आदेश)\s*[,،]?\s*\(?(२०[०-९0-9]{2}|20[0-9]{2}|०[०-९0-9]{2})");
    let in_title = |c: char| matches!(c, '\u{0900}'..='\u{0963}' | '(' | ')');
    let in_gap = |c: char| c.is_whitespace() || c == ',';
    let mut from = 0; // where the last one ended
    let mut at = 0;
    while let Some(c) = kind.captures_at(text, at) {
        let (word, year) = (c.get(1).unwrap(), c.get(2).unwrap());
        if starts_with_digit(&text[year.end()..]) {
            at = word.start() + 'ऐ'.len_utf8();
            continue;
        }
        // up to nine words before it
        let back = |to: usize, ok: &dyn Fn(char) -> bool| from + text[from..to].trim_end_matches(ok).len();
        let mut start = back(word.start(), &in_title);
        for _ in 0..9 {
            let gap = back(start, &in_gap);
            let before = back(gap, &in_title);
            if gap == start || before == gap {
                break;
            }
            start = before;
        }
        let mut stop = year.end() + usize::from(text[year.end()..].starts_with(')'));
        let list = caught(&AFTER_YEAR, &text[stop..]);
        if let Some(l) = &list {
            stop += l.get(0).unwrap().end();
        }
        (from, at) = (stop, stop);

        let name = &text[start..word.end()];
        const JOIN: &str =
            "(?:र|तथा|एवं|भनी|भन्ने|गरी|हुँदा|अनुसार|बमोजिम|साबिक|साविक|तत्कालीन|प्रचलित|यसै|सो|उक्त|हाल|वा|भएको|गरेको|को)";
        static CUT: LazyLock<Look> =
            LazyLock::new(|| Look::new(&format!(r"(?:^|\s){JOIN}\s+(?!.*\s{JOIN}\s)")).unwrap());
        // "अपराध र सजाय" inside brackets doesn't end one title and start another
        let whole = if name.contains(')') { name.find('(').unwrap_or(name.len()) } else { name.len() };
        let skip = match CUT.find(&name[..whole]).ok().flatten() {
            Some(m) => m.start() + re!(r"^\s*\S+\s+").find(&name[m.start()..]).map_or(0, |m| m.end()),
            None => re!(r"^[\s)]*(?:फैसलाउपर\s+|उपर\s+)?").find(name).map_or(0, |m| m.end()),
        };
        // a title with one of those words in it, if there's a law called that
        // … or what follows the words of the sentence: "समेतको प्रतिकूल रहेको लागू औषध नियन्त्रण ऐन"
        let ended = re!(r"(?:को|का|की|मा|ले|लाई|बाट|ने|मात्र|नगरी|गरेमा)\s+$");
        let skip = name
            .char_indices()
            .filter(|&(i, _)| {
                i == 0 || name[..i].ends_with(char::is_whitespace) && (i < skip || ended.is_match(&name[..i]))
            })
            .map(|c| c.0)
            .find(|&i| keys.contains(&law_key(&name[i..])))
            .unwrap_or_else(|| {
                // cut too far: "मानव बेचबिखन तथा (नियन्त्रण) ऐन" goes back to the joining word before
                let earlier: Vec<usize> =
                    re!(&format!(r"(?:^|\s){JOIN}\s+")).find_iter(&name[..skip]).map(|m| m.end()).collect();
                let mut at = skip;
                while at > 0 && !begins(&name[at..]) {
                    at = earlier.iter().copied().filter(|&e| e < at).max().unwrap_or(0);
                }
                at
            });
        let title = &name[skip..];
        if !title.contains(char::is_whitespace) || !begins(unlettered(title)) {
            continue;
        }
        let (lead, list) = section_ahead(text, start + skip, list.as_ref().and_then(|l| l.get(1)).map(|l| l.as_str()));
        out.add((start + skip - lead, stop), title, Some(year.as_str()), list);
    }
}

fn sections(list: &str) -> Vec<String> {
    let flat = ascii_digits(&re!(r"\([^()]*\)").replace_all(list, ""));
    let one = look!(r"([0-9]{1,3})\s?((?!र)[क-ह]{1,2}(?:[0-9]{1,2}|(?![\x{0900}-\x{097f}])))?");
    let mut out: Vec<String> = Vec::new();
    let mut last = 0;
    for c in one.captures_iter(flat.as_str()).flatten() {
        let (m, digits, letter) = (c.get(0).unwrap(), &c[1], c.get(2).map_or("", |l| l.as_str()));
        // "दफा १० देखि १४"
        if let Some(from) = out.last().and_then(|s| leading_number(s))
            && letter.is_empty()
            && re!("देखि|–|-").is_match(&flat[last..m.start()])
        {
            out.extend((from + 1..digits.parse().unwrap()).take(39).map(|n| n.to_string()));
        }
        out.push(format!("{digits}{letter}"));
        last = m.end();
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.clone()));
    out
}
