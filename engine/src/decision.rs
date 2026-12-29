//! Reads a decision page from nkp.gov.np into its parts.

use regex::Captures;

use crate::dates::Bs;
use crate::repair::{is_damaged, repair, repair_punctuation};
use crate::schema::Part;
use crate::text::{ascii_digits, clean, head, len, look, number, re, regex, signs, untitled};

#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    /// प्रकरण number
    pub n: Option<i64>,
    pub part: Part,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub id: i64,
    pub number: Option<i64>,
    pub subject: String,
    pub volume: Option<i64>,
    pub year: Option<i64>,
    pub month: String,
    pub issue: String,
    pub decided: Option<Bs>,
    /// single, joint, full, larger, constitutional or special
    pub bench: Option<&'static str>,
    pub judges: Vec<String>,
    pub case_no: Vec<String>,
    pub petitioner: String,
    pub respondent: String,
    /// Text, and the paragraph it's drawn from.
    pub headnotes: Vec<(String, Option<i64>)>,
    pub relied: Vec<String>,
    pub laws: Vec<String>,
    pub lower: Vec<String>,
    pub paras: Vec<Para>,
    pub repaired: bool,
}

fn lines_of(html: &str) -> Vec<String> {
    let s = re!(r"(?is)<!--.*?-->|<style.*?</style>|<script.*?</script>|<xml.*?</xml>|<title.*?</title>")
        .replace_all(html, " ");
    let s = re!(r"\s*\n\s*").replace_all(&s, " ");
    let s = re!(r"(?i)<br\s*/?>|</(?:p|div|h[0-9]|li|tr|table)>").replace_all(&s, "\n");
    let s = re!("<[^>]*>").replace_all(&s, "");
    let char_of = |n: Option<u32>| n.and_then(char::from_u32).map(String::from).unwrap_or_default();
    let s = re!("&#([0-9]+);").replace_all(&s, |c: &Captures| char_of(c[1].parse().ok()));
    let s = re!("(?i)&#x([0-9a-f]+);").replace_all(&s, |c: &Captures| char_of(u32::from_str_radix(&c[1], 16).ok()));
    let s = re!("&([A-Za-z0-9_]+);").replace_all(&s, |c: &Captures| {
        match &c[1] {
            "nbsp" => " ",
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "ldquo" => "“",
            "rdquo" => "”",
            "lsquo" => "‘",
            "rsquo" => "’",
            "ndash" => "–",
            "mdash" => "—",
            "middot" => "·",
            "sect" => "§",
            "hellip" => "…",
            "zwj" | "zwnj" | "shy" | "not" => "",
            "ensp" | "emsp" | "thinsp" => " ",
            "frac12" => "½",
            "frac14" => "¼",
            "frac34" => "¾",
            "times" => "×",
            "deg" => "°",
            "bull" => "•",
            "rarr" => "→",
            "raquo" => "»",
            "aelig" => "“",
            "sbquo" | "cedil" => ",",
            "divide" | "frasl" => "/",
            "dagger" => ";",
            "yen" => "¥",
            "laquo" => "«",
            "Ccedil" => "Ç",
            "OElig" => "Œ",
            "pound" => "£",
            "reg" => "®",
            "lsaquo" => "‹",
            "rsaquo" => "›",
            "eacute" => "é",
            "agrave" => "à",
            "iacute" => "í",
            "uuml" => "✓",
            "curren" => "¤",
            "micro" | "infin" => "%",
            "oelig" => "त्र्",
            "Ograve" => "ू",
            "Ocirc" => "क्ष",
            "Iuml" => "फ्",
            "acute" => "em",
            "Uacute" => "’",
            "AElig" => "”",
            "Oslash" => "",
            _ => return c[0].to_owned(),
        }
        .to_owned()
    });
    // what an old Nepali font had in these places: दोहो¥याउने, रजिष्टे«शन, गिरÇतार, महŒव
    let s = re!(r"([\x{0900}-\x{097f}])¥(?:र्)?").replace_all(&s, "${1}र्");
    let s = re!(r"([क-ह])([ा-ौ]?)«")
        .replace_all(&s, "${1}्र${2}")
        .replace('Ç', "फ्")
        .replace('Œ', "त्त्")
        .replace(" ¤", " ।")
        .replace('¤', "ँ");
    // and what Word's Symbol and Wingdings leave behind
    let s = re!(r"[\x{F000}-\x{F0FF}]").replace_all(&s, |c: &Captures| match c[0].chars().next().unwrap() as u32 {
        0xF000 => "फ्",
        0xF020 | 0xF0A7 => " ",
        0xF02B => "+",
        0xF02C => ",",
        0xF02F => "/",
        0xF03D => "=",
        0xF098 => "‘",
        0xF099 => "’",
        0xF0AE => "→",
        0xF0B4 => "×",
        _ => "□",
    });
    let noise = re!(r"mso-|^Normal 0 false|^(?:X-NONE|EN-US|NE|SA|false|Normal|0|/\*.*)$");
    s.split('\n').map(|l| clean(l).trim().to_owned()).filter(|l| !l.is_empty() && !noise.is_match(l)).collect()
}

fn bench_of(line: &str) -> Option<&'static str> {
    [
        (re!("संवैधानिक इजलास"), "constitutional"),
        (re!(r"(?:बृहत्?|वृहत्?|बृहद्?|वृहद्?)\s*पूर्ण"), "larger"),
        (re!(r"पूर्ण\s*इजलास|फुल\s*(?:बेञ्च|बेन्च)|पूर्ण\s*बेञ्च"), "full"),
        (re!(r"विशेष\s*इजलास|स्पेशल\s*बेञ्च"), "special"),
        (re!("संयुक्त|सयुंक्त|सयुक्त|डिभि?[जज़]न|डिविजन"), "joint"),
        (re!(r"एकल|एक\s*न्यायाधीश|सिंगल|सिङ्गल|सिंगिल"), "single"),
    ]
    .into_iter()
    .find(|(re, _)| re.is_match(line))
    .map(|(_, name)| name)
}

const PIN: &str =
    r"\(?\s*(?:प्रकरण|प्र|प्रकरण\s*नं|प्र\.नं)[\s.:–-]*(?:नं|न|नम्बर)?[\s.:–-]*([०-९0-9]{1,3})[^)]{0,30}\)?\s*[।.]?\s*$";
fn is_versus(l: &str) -> bool {
    re!(r"^\s*(?:वि|बि)(?:रु|रू)द्[धघदव]\s*[:।]?\s*$").is_match(l)
} // and its common misprints
fn is_opinion(l: &str) -> bool {
    re!(r"^(?:यस अदालतको\s*)?(?:फैसला|फैेसला|आदेश|निर्णय|राय)\s*[:ः।-]*$").is_match(l)
}
fn is_reasoning(l: &str) -> bool {
    re!(r"^(?:ठहर|आदेश|निर्णय|विवेचना|फैसला)(?:\s*(?:खण्ड|तर्फ))?\s*[:ः।-]*$").is_match(l)
}
fn is_facts(l: &str) -> bool {
    re!(r"^तथ्य(?:\s*खण्ड)?\s*[:ः।-]*$").is_match(l)
}
fn is_separate(l: &str) -> bool {
    re!(r"(?:फरक|छुट्टै|भिन्न|पृथक)\s*राय|(?:फरक|छुट्टै)\s*मत").is_match(l)
}
/// "माननीय न्यायाधीश श्री …को राय" over an opinion of one's own.
fn is_own_opinion(l: &str) -> bool {
    len(l) < 120 && re!(r"^(?:(?:सम्माननीय|माननीय|मा)\s*\.?\s*)?(?:का\s*\.?\s*मु\s*\.?\s*)?(?:प्र(?:धान)?\s*\.?\s*)?(?:न्यायाध[िी][शस]|न्या)\s*\.?[^।:]{3,90}को\s*(?:\S+\s*)?राय\s*[:ः।–-]*$").is_match(l)
}
/// "न्या. श्री …:" opens an opinion.
fn is_author(l: &str) -> bool {
    re!(r"^(?:स\.?\s*)?(?:का\.?\s*मु\.?\s*)?(?:प्र\s*\.?\s*)?न्या\s*\.?\s*(?:डा\s*\.?\s*)?(?:श्री\s*)?[^:ः]{3,60}\s*[:ः]")
        .is_match(l)
}
/// The usual words where a judgment without headings turns from the arguments to its own view.
fn is_turn(l: &str) -> bool {
    re!(r"(?:निर्णय|इन्साफ|ठहर|आदेश)\s*(?:तर्फ|तिर)\s*(?:विचार|हेर्दा)|निर्णय\s*(?:दिनु|दिनुपर्ने|गर्नु|गर्नुपर्ने)|विचार\s*गर्दा|विचार\s*गरी\s*(?:हेर्दा|हेरेमा)|(?:ठहर|फैसला|इन्साफ)\s*गर्नु\s*पर्ने|बहस\s*(?:जिकिर\s*)?सुनी").is_match(l)
}
fn is_signature(l: &str) -> bool {
    re!(r"^(?:उक्त रायमा (?:म |हामी )?सहमत|इति\s*(?:संवत्|सम्वत्|मिति)|इजलास अधिकृत|कम्प्युटर|उक्त रायमा सहमति)").is_match(l)
}
fn is_party(l: &str) -> bool {
    re!(r"^[§\s]*(?:रिट\s*[/\s]?)?(?:पुनरावेद|निवेद|निवदे|वादी|उजुर|प्रत्य|विपक्ष|बिपक्ष|प्रतिवाद|रेस्पो|पक्ष|अप[िी]लाट)")
        .is_match(l)
}

fn is_sentence(l: &str) -> bool {
    re!(r"(?:ने|ने छ|ैन|छ|हुन्छ|सक्ने|पर्ने|हो|होइन)\s*[।.]\s*$").is_match(l)
}

/// The role alone, with the name on the next line.
fn is_role(l: &str) -> bool {
    re!(r"^[§\s]*(?:(?:रिट|पुनरावेद[कि]\S*|निवेद[कि]\S*|वादी|प्रतिवादी|प्रत्यर्थी\S*|प्रत्यार्थी|विपक्षी?|बिपक्षी?|रेस्पोण्डेण्ट)[\s/]*)+[:ः।.–-]*$").is_match(l)
}

/// A number of one or more, or nothing.
fn some_number(s: &str) -> Option<i64> {
    number(s).filter(|n| *n != 0)
}
fn group(re: &regex::Regex, s: &str) -> String {
    re.captures(s).map(|c| c[1].to_owned()).unwrap_or_default()
}

pub fn parse(id: i64, html: &str) -> Decision {
    let title = clean(&re!("<[^>]+>").replace_all(&group(re!(r#"(?s)<h1 class="post-title">(.*?)</h1>"#), html), ""))
        .trim()
        .to_owned();
    let field = |label: &str| clean(&group(&regex(&format!(r"{label}:\s*<strong>([^<]*)<")), html)).trim().to_owned();
    let body = html.find("id=\"faisala_detail").unwrap_or(0);
    let mut lines = lines_of(&html[html[body..].find('>').map_or(0, |i| body + i + 1)..]);

    let damaged = is_damaged(&lines.join("\n"));
    let mut repaired = damaged;
    for l in &mut lines {
        let fixed = signs(&if damaged { repair(&repair_punctuation(l)) } else { repair(l) });
        repaired |= fixed != *l;
        *l = fixed;
    }

    let subject = re!("^[^-–]*[-–]\\s*").replace(&title, "");
    let mut d = Decision {
        id,
        number: some_number(&group(re!(r"नं\s*[.:]?\s*([०-९0-9]+)"), &title)),
        subject: re!(r"\s*[।.:]+\s*$").replace(&subject, "").split_whitespace().collect::<Vec<_>>().join(" "),
        volume: some_number(&field("भाग")),
        year: some_number(&field("साल")),
        month: field("महिना"),
        issue: ascii_digits(&field("अंक")),
        decided: Bs::parse(&group(re!(r"फैसला मिति\s*:([^<]*)"), html)),
        repaired,
        ..Default::default()
    };
    if d.year.is_none_or(|y| !(2010..=2150).contains(&y)) {
        d.year = lines
            .first()
            .and_then(|l| some_number(&group(re!(r"का\s*\.?\s*प\s*\.?\s*(२०[०-९]{2})"), l)))
            .or(d.decided.map(|x| x.y));
    }

    // The opinion starts at a line that says only फैसला or आदेश, normally followed by the author's name.
    let next = |i: usize| lines.get(i + 1).map_or("", String::as_str);
    let find = |from: usize, ok: &dyn Fn(usize, &str) -> bool| (from..lines.len()).find(|&i| ok(i, &lines[i]));
    let start = find(5, &|i, l| is_opinion(l) && (is_author(next(i)) || is_facts(next(i))))
        .or_else(|| find(7, &|_, l| is_author(l) && len(l) > 120).map(|i| i - 1))
        .or_else(|| find(7, &|_, l| is_opinion(l)))
        .or_else(|| find(0, &|_, l| re!(r"^[२2]\s*[.।)]").is_match(l)).and_then(|i| i.checked_sub(2)))
        .unwrap_or(lines.len().min(12));

    read_head(&mut d, &lines[..start]);
    read_opinion(&mut d, &lines[start..]);
    if d.bench.is_none() && d.judges.len() == 2 {
        d.bench = Some("joint");
    }
    if d.judges.is_empty() {
        d.judges.extend(d.paras.iter().take(2).find_map(|p| re!(r"^(?:स\.?\s*)?(?:का\.?\s*मु\.?\s*)?(?:प्र\s*\.?\s*)?न्या\s*\.?\s*(?:श्री\s*)?([^:ः।०-९]{5,45}?)\s*[:ः]").captures(&p.text)).map(|c| c[1].to_owned()));
    }
    // "प्रकरण नं. २३०" of 25 paragraphs is 23 with its full stop read as a zero
    let last = d.paras.iter().filter_map(|p| p.n).max().unwrap_or(0);
    for (_, pin) in &mut d.headnotes {
        *pin = pin.map(|p| if p > last && p % 10 == 0 && p / 10 <= last { p / 10 } else { p });
    }
    d
}

fn unbullet(l: &str) -> String {
    re!(r"^\s*(?:[§•·Ø*▪►-]|\(?[०-९0-9]{1,2}[).।])\s*").replace(l, "").into_owned()
}
fn unlabelled(l: &str) -> String {
    let mut s = l.to_owned();
    if is_party(l) {
        s = re!(r"^[^:ः]{0,60}?(?:\s*[:ः]\s*-?|\sM\s)\s*").replace(&s, "").into_owned();
        s = re!(r"^(?:निवेदक|विपक्षी|पुनरावेदक|प्रत्यर्थी|वादी|प्रतिवादी)[\s–-]+").replace(&s, "").into_owned();
    }
    s.trim_end_matches(|c: char| c.is_whitespace() || c == '।').trim().to_owned()
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Caption,
    Petitioner,
    Respondent,
    Notes,
    Relied,
    Laws,
    Lower,
}

fn read_head(d: &mut Decision, lines: &[String]) {
    let mut mode = Mode::Caption;
    let mut note: Vec<String> = Vec::new();
    let close = |d: &mut Decision, note: &mut Vec<String>, pin: Option<i64>| {
        let text = unbullet(&note.join(" ")).trim().to_owned();
        if len(&text) > 25 {
            d.headnotes.push((text, pin));
        }
        note.clear();
    };
    let says_something = |l: &str| !re!(r"^[^:ः]{0,24}[:ः]\s*-?\s*").replace(&unbullet(l), "").trim().is_empty();

    // The parties are the lines either side of विरूद्ध, whatever they are labelled.
    if let Some(versus) = lines.iter().position(|l| is_versus(l)).filter(|i| *i > 0) {
        let mut first = versus - 1;
        while first > 0 && versus - first < 4 && !is_party(&lines[first]) {
            first -= 1;
        }
        if !is_party(&lines[first]) {
            first = versus - 1;
        }
        if is_role(&lines[first]) {
            if first + 1 < versus { first += 1 } else { first = first.saturating_sub(1) }
        }
        if !lines[first].contains("न्यायाधीश") {
            d.petitioner = unlabelled(&lines[first]);
        }
        d.respondent =
            lines[versus + 1..].iter().take(3).find(|l| !is_role(l)).map(|l| unlabelled(l)).unwrap_or_default();
    }

    for l in lines {
        if d.bench.is_none() && len(l) < 60 {
            d.bench = bench_of(l);
        }
        if re!("^अ[वब]लम्[बव]ित\\s*नज[िी]र").is_match(l) {
            if !note.is_empty() {
                close(d, &mut note, None);
            }
            mode = Mode::Relied;
            let rest = re!(r"^अ[वब]लम्[बव]ित\s*नज[िी]र(?:हरू|हरु)?\s*[:ः]?\s*-?").replace(l, "").trim().to_owned();
            if len(&rest) > 3 {
                d.relied.push(rest);
            } // "M" and "×" stand for none
            continue;
        }
        if re!(r"^सम्[बव](?:द्ध|न्धित)\s*(?:कानून|कानुन|ऐन)").is_match(l)
        {
            mode = Mode::Laws;
            let rest =
                re!(r"^सम्[बव](?:द्ध|न्धित)\s*(?:कानून|कानुन|ऐन)(?:हरू|हरु)?\s*[:ः]?\s*-?").replace(l, "").trim().to_owned();
            if !rest.is_empty() {
                d.laws.push(rest);
            }
            continue;
        }
        if re!(r"तहमा\s*(?:फैसला|निर्णय|आदेश)\s*गर्ने|^(?:शुरू|सुरू|शुरु|सुरु)\s*(?:फैसला|निर्णय)\s*गर्ने").is_match(l)
        {
            if !note.is_empty() {
                close(d, &mut note, None);
            }
            mode = Mode::Lower;
            continue;
        }
        let pinned = re!(PIN);
        if re!(r"(?:तर्फ|पक्ष)\s*(?:बाट|वाट)\s*(?:बहस[^:ः]{0,20})?[:ः]").is_match(l)
            && len(l) < 1200
            && !pinned.is_match(l)
        {
            if !note.is_empty() {
                close(d, &mut note, None);
            }
            continue;
        }
        let counsel =
            re!(r"^(?:\S+\s*)?(?:विद्वान्?|वरिष्ठ)\s*(?:वरिष्ठ\s*)?(?:सह|उप|नायव\s*महा)?\s*(?:अधिवक्ता|न्यायाधिवक्ता)");
        let for_side = re!(r"^.{0,60}?(?:त[र्]*फ\s*[बव]ाट|वि[^\s]{0,2}द्[वध]*[ा]?न्?)\s.{0,40}?अधिवक्ता");
        if !matches!(mode, Mode::Relied | Mode::Laws)
            && len(l) < 300
            && (counsel.is_match(l) || for_side.is_match(l) && !is_sentence(l) && !pinned.is_match(l))
        {
            if !note.is_empty() {
                close(d, &mut note, None);
            }
            continue;
        }
        match mode {
            Mode::Relied => {
                if says_something(l) && len(unbullet(l).trim()) > 3 {
                    d.relied.push(unbullet(l).trim().to_owned());
                }
                continue;
            }
            Mode::Laws
                if re!("न्यायाधी[शस]|गर्ने|अदालत").is_match(l)
                    && !re!("ऐन|नियम|दफा|धारा|महल|[बव]न्दो[बव]स्त|संहिता|संविधान|नं").is_match(l) =>
            {
                mode = Mode::Lower;
                d.lower.push(l.clone());
                continue;
            }
            Mode::Laws => {
                if says_something(l) {
                    d.laws.push(unbullet(l).trim().to_owned());
                }
                continue;
            }
            // the headnotes can come after the courts below
            Mode::Lower
                if !re!("न्यायाधी[शस]").is_match(l)
                    && (l.starts_with('§') || pinned.is_match(l) || len(l) > 60 && is_sentence(l)) =>
            {
                mode = Mode::Notes
            }
            Mode::Lower => {
                d.lower.push(l.clone());
                continue;
            }
            _ => {}
        }

        if mode == Mode::Caption
            && re!("न्यायाधी[शस]").is_match(l)
            && re!(r"^(?:सम्मान|मान|मा\.|प्रधान|का\.?\s?मु|न्याया)").is_match(l)
            && !l.contains("इजलास")
        {
            let name = re!("न्यायाधी[शस]").split(l).last().unwrap_or("");
            let name = re!(r"\s*\(.*$").replace(untitled(name), "");
            let name = name.trim_end_matches(['।', '.', ',', ' ']);
            if !name.is_empty() && len(name) < 50 && !re!("[०-९0-9]").is_match(name) {
                d.judges.push(name.to_owned());
            }
            continue;
        }
        if matches!(mode, Mode::Caption | Mode::Petitioner | Mode::Respondent) {
            for m in re!(r"[०-९0-9]{2,3}\s*[-–—]\s*[A-Z]{1,3}\s*[-–—]\s*[०-९0-9]{3,5}").find_iter(l) {
                d.case_no.push(re!(r"\s*[-–—]\s*").replace_all(m.as_str(), "-").into_owned());
            }
            if d.case_no.is_empty() {
                d.case_no = registered(l);
            }
            // "२०४४ सालको रिट पूर्ण इजलास नम्बर ६५", "२०४६ को रि.नं. १४३३", and before that only "दे.फु.नं. ६४"
            if d.case_no.is_empty() && let Some(c) = re!(r"(२०[०-९]{2}|०[०-९]{2})\s*(?:साल\s*(?:क[ोा])?|सलको|को)\s*([^०-९]{2,40}?)\s*(?:नं|नम्[बव]र|[\s.]न)[\s.…:ः।–—-]*([०-९]{1,6}(?:\s*/\s*[०-९]+)?)").captures(l)
                && !re!("वडा|वार्ड|प्रकरण|दफा").is_match(&c[2]) {
                d.case_no.push(format!("{} सालको {} नं. {}", &c[1], c[2].trim(), &c[3]));
            } else if d.case_no.is_empty() && len(l) < 40 && let Some(c) = re!(r"^((?:(?:दे|फौ|डि|रि|मु|वि)\s*\.|रिट?\s|फौज्?दारी\s)[^०-९]{0,20}?)\s*(?:नं|नम्[बव]र|[\s.]न)[\s.…:ः।–—-]*([०-९]{1,6}(?:।[०-९]+)?)").captures(l) {
                d.case_no.push(format!("{} नं. {}", c[1].trim(), &c[2]));
            }
        }
        if is_versus(l) {
            if d.respondent.is_empty() {
                mode = Mode::Respondent;
            }
            continue;
        }
        let party = re!(r"^(?:§\s*)?(पुनरावेदक|निवेदक|वादी|रिट निवेदक|उजुरवाला|प्रत्यर्थी|विपक्षी?|प्रतिवादी|प्रत्यार्थी|बिपक्षी|रेस्पोण्डेण्ट|पक्ष)[^:ः]{0,40}[:ः]\s*-?\s*(.*)$").captures(l);
        if let Some(c) = party.filter(|_| note.is_empty() && d.headnotes.is_empty()) {
            let second = re!("^(?:प्रत्य|विपक्ष|बिपक्ष|रेस्पो)").is_match(&c[1])
                || (mode == Mode::Respondent && d.respondent.is_empty());
            let name = c[2].trim().to_owned();
            if second && mode != Mode::Caption {
                mode = Mode::Respondent;
                if d.respondent.is_empty() {
                    d.respondent = name;
                }
            } else {
                mode = Mode::Petitioner;
                if d.petitioner.is_empty() {
                    d.petitioner = name;
                }
            }
            continue;
        }
        if mode == Mode::Caption {
            continue;
        }
        if len(l) < 60
            && let Some(c) = re!(&format!("^{PIN}")).captures(l)
        {
            close(d, &mut note, number(&c[1]));
            mode = Mode::Notes;
            continue;
        }
        if let Some(c) = pinned.captures(l) {
            note.push(pinned.replace(l, "").trim().to_owned());
            close(d, &mut note, number(&c[1]));
            mode = Mode::Notes;
            continue;
        }
        let fresh = re!(r"^\s*(?:§|\([०-९]+\))").is_match(l);
        if mode == Mode::Notes || fresh || is_sentence(l) {
            if fresh && !note.is_empty() {
                close(d, &mut note, None);
            }
            note.push(l.clone());
            mode = Mode::Notes;
        }
    }
    if !note.is_empty() {
        close(d, &mut note, None);
    }
}

fn read_opinion(d: &mut Decision, lines: &[String]) {
    let mut part = Part::Facts;
    let mut expected = 2;
    let mut headed = false;
    for l in lines {
        if d.paras.is_empty() && is_opinion(l) {
            continue;
        }
        if is_facts(l) {
            part = Part::Facts;
            continue;
        }
        // "… भएको / फैसला ।" is a sentence broken in two, not a heading
        if l.ends_with('।')
            && is_reasoning(l)
            && let Some(p) = d.paras.last_mut().filter(|p| !p.text.ends_with(['।', '?', ':', 'ः', '.', '-', '–']))
        {
            p.text.push(' ');
            p.text.push_str(l);
            continue;
        }
        if !d.paras.is_empty() && is_reasoning(l) {
            (part, headed, expected) = (Part::Reasoning, true, 1);
            continue;
        }
        if is_signature(l) {
            part = Part::Close;
        }
        // an opinion of one's own can follow the others' signatures
        if d.paras.len() > 3 && (is_own_opinion(l) || part != Part::Close && is_author(l) && is_separate(head(l, 400)))
        {
            part = Part::Separate;
        }
        let mut n = None;
        let mut text = l.as_str();
        if let Some(c) = look!(r"^\(?\s*([०-९0-9]{1,3})\s*[.।)]\s*(?![०-९0-9])").captures(l.as_str()).ok().flatten()
        {
            let value = number(&c[1]).unwrap_or(0);
            // a real paragraph number continues the count; "५. " inside a list of exhibits usually doesn't
            if (expected..=expected + 2).contains(&value) || (value == 1 && (headed || d.paras.is_empty())) {
                n = Some(value);
                expected = value + 1;
                text = l[c[0].len()..].trim();
            }
        }
        if d.paras.is_empty() {
            n = Some(1);
        }
        if !headed && part == Part::Facts && n.is_some() && d.paras.len() > 2 && is_turn(l) {
            part = Part::Reasoning;
        }
        if !text.is_empty() {
            d.paras.push(Para { n, part, text: text.to_owned() });
        }
    }
    // Without headings, the last word on where the reasoning starts is the headnotes: they summarise it.
    if !headed
        && !d.paras.iter().any(|p| p.part == Part::Reasoning)
        && let Some(first) = d.headnotes.iter().filter_map(|h| h.1).min()
    {
        let mut on = false;
        for p in &mut d.paras {
            on |= p.n.is_some_and(|n| n >= first);
            if on && p.part == Part::Facts {
                p.part = Part::Reasoning;
            }
        }
    }
    if !headed
        && !d.paras.iter().any(|p| p.part == Part::Reasoning)
        && let Some(at) = d.paras.iter().skip(1).position(|p| p.part == Part::Facts && is_turn(&p.text))
    {
        for p in &mut d.paras[at + 1..] {
            if p.part == Part::Facts {
                p.part = Part::Reasoning;
            }
        }
    }
}

/// Case numbers whose code isn't in plain capitals between two dashes: "२०६५ सालको CI–०६३५", "०६९-wo-०७९३",
/// and what an old font leaves of ०७६-WO-०८०५: "०७६(ध्इ(०८०५", or elsewhere "०७७-वो-०२३७".
fn registered(line: &str) -> Vec<String> {
    const GARBLED: [(&str, &str); 14] = [
        ("ध्इ", "WO"),
        ("वो", "WO"),
        ("Wॐ", "WO"),
        ("ऋक्ष्", "CI"),
        ("कि", "CI"),
        ("ची", "CI"),
        ("ऋच्", "CR"),
        ("क्र्", "CR"),
        ("च्र्", "CR"),
        ("ध्ँ", "WF"),
        ("व्फ्", "WF"),
        ("न्फ्", "NF"),
        ("ध्ज्", "WH"),
        ("च्द्य", "RB"),
    ];
    let line = GARBLED.iter().fold(line.to_owned(), |l, (bad, code)| {
        l.replace(&format!("({bad}("), &format!("-{code}-")).replace(&format!("-{bad}-"), &format!("-{code}-"))
    });
    re!(r"(?i)(?:२०|20)?([०-९0-9]{3})(?:\s*साल)?(?:\s*को)?(?:[^०-९0-9A-Z]{0,24})(WO|CI|CR|WS|WF|WH|MS|NF|RC|DF|NE|RB|CF|FN|RF|RE|AP)\)?[\s.–—-]*([०-९0-9]{3,5})")
        .captures_iter(&line).map(|c| format!("{}-{}-{}", &c[1], c[2].to_uppercase(), &c[3])).collect()
}
