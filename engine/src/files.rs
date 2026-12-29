//! Text out of the documents lawyers have: .docx, .pdf and plain text, in Unicode or Preeti.
//!
//! PDFs are opened by pdf.js in the interface, which sends the pieces of text it found here to be put together.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;

use regex::Captures;
use serde::Deserialize;

use crate::Problem;
use crate::preeti;
use crate::text::{clean, has_nepali, is_digit, look, re, signs};

#[derive(Debug, PartialEq, Eq)]
pub struct Doc {
    pub text: String,
    /// A PDF whose text can't be trusted.
    pub damaged: bool,
}

const MOST: u64 = 60 << 20;
/// Unpacked. A real brief is a few hundred KB; anything near this is a zip bomb.
const MOST_UNPACKED: u64 = 80 << 20;

pub fn read(path: &Path) -> Result<Vec<u8>, Problem> {
    if std::fs::metadata(path)?.len() > MOST {
        return Err(Problem("size"));
    }
    Ok(std::fs::read(path)?)
}

/// Anything but a PDF.
pub fn read_document(path: &Path) -> Result<Doc, Problem> {
    let kind = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let doc = match kind.as_str() {
        "docx" => docx(&read(path)?)?,
        "txt" | "md" => plain(&decode(&read(path)?)),
        "doc" => return Err(Problem("doc")),
        _ => return Err(Problem("type")),
    };
    not_empty(doc)
}
fn not_empty(doc: Doc) -> Result<Doc, Problem> {
    if doc.text.is_empty() { Err(Problem("empty")) } else { Ok(doc) }
}
fn decode(data: &[u8]) -> String {
    match data {
        [0xff, 0xfe, rest @ ..] => {
            String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>())
        }
        _ => String::from_utf8_lossy(data).into_owned(),
    }
}

/// Pasted text or a .txt file.
pub fn plain(text: &str) -> Doc {
    Doc { text: if preeti::looks_like(text) { tidy(&preeti::to_unicode(text)) } else { tidy(text) }, damaged: false }
}
fn tidy(s: &str) -> String {
    let s = signs(&clean(&s.replace("\r\n", "\n").replace('\r', "\n")));
    re!(r"\n{3,}").replace_all(&s, "\n\n").trim().to_owned()
}

struct Run {
    text: String,
    preeti: bool,
}
/// A syllable can be split across two runs, so neighbours are joined before converting.
fn join(runs: &[Run]) -> String {
    runs.chunk_by(|a, b| a.preeti == b.preeti)
        .map(|same| {
            let text: String = same.iter().map(|r| r.text.as_str()).collect();
            if same[0].preeti { preeti::to_unicode(&text) } else { text }
        })
        .collect()
}

// --- docx ---

fn unescape(s: &str) -> String {
    re!("(?i)&(?:#x([0-9a-f]+)|#([0-9]+)|([a-z]+));")
        .replace_all(s, |c: &Captures| {
            let coded = |n: Option<u32>| n.and_then(char::from_u32).map(String::from);
            let known = match (c.get(1), c.get(2), c.get(3).map(|m| m.as_str())) {
                (Some(hex), ..) => coded(u32::from_str_radix(hex.as_str(), 16).ok()),
                (_, Some(dec), _) => coded(dec.as_str().parse().ok()),
                (.., Some("amp")) => Some("&".into()),
                (.., Some("lt")) => Some("<".into()),
                (.., Some("gt")) => Some(">".into()),
                (.., Some("quot")) => Some("\"".into()),
                (.., Some("apos")) => Some("'".into()),
                _ => None,
            };
            known.unwrap_or_else(|| c[0].to_owned())
        })
        .into_owned()
}

fn docx(data: &[u8]) -> Result<Doc, Problem> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| Problem("broken"))?;
    let mut left = MOST_UNPACKED;
    let mut file = |name: &str| -> Result<Option<String>, Problem> {
        let Ok(mut f) = zip.by_name(name) else { return Ok(None) };
        let mut out = Vec::new();
        f.by_ref().take(left + 1).read_to_end(&mut out).map_err(|_| Problem("broken"))?;
        left = left.checked_sub(out.len() as u64).ok_or(Problem("size"))?;
        Ok(Some(String::from_utf8_lossy(&out).into_owned()))
    };
    let mut xml = file("word/document.xml")?.ok_or(Problem("broken"))?;
    // A text box sits inside the paragraph it's anchored to, and again in a copy for old versions of Word.
    let mut boxes = Vec::new();
    if xml.contains("<w:txbxContent") {
        xml = re!(r"(?s)<mc:Fallback>.*?</mc:Fallback>").replace_all(&xml, "").into_owned();
        let inside = re!(r"(?s)<w:txbxContent>(.*?)</w:txbxContent>");
        boxes.extend(inside.captures_iter(&xml).map(|c| c[1].to_owned()));
        xml = inside.replace_all(&xml, "").into_owned();
    }
    let fonts = fonts_by_style(&file("word/styles.xml")?.unwrap_or_default());
    let mut converted = false;
    let mut parts = paragraphs(&xml, &fonts, &mut converted);
    for b in &boxes {
        parts.extend(paragraphs(b, &fonts, &mut converted));
    }
    for extra in ["word/footnotes.xml", "word/endnotes.xml"] {
        if let Some(notes) = file(extra)? {
            parts.extend(paragraphs(&notes, &fonts, &mut converted).into_iter().filter(|p| !p.trim().is_empty()));
        }
    }
    let mut text = parts.join("\n");
    if !converted && preeti::looks_like(&text) {
        text = preeti::to_unicode(&text);
    } // typed in Preeti, font name lost
    Ok(Doc { text: tidy(&text), damaged: false })
}

fn paragraphs(xml: &str, fonts: &HashMap<String, String>, converted: &mut bool) -> Vec<String> {
    let first = |re: &regex::Regex, s: &str| re.captures(s).map(|c| c[1].to_owned());
    let rfont = re!(r#"<w:rFonts[^>]*w:(?:ascii|hAnsi|cs)="([^"]+)""#);
    re!(r"(?s)<w:p(?:\s[^>]*)?(?:/>|>.*?</w:p>)")
        .find_iter(xml)
        .map(|p| {
            let p = p.as_str();
            if p.ends_with("/>") {
                return String::new();
            }
            let style = first(re!(r#"<w:pStyle w:val="([^"]+)""#), p).unwrap_or_default();
            let base = fonts.get(&style).or_else(|| fonts.get(""));
            let mut runs: Vec<Run> = Vec::new();
            for r in re!(r"(?s)<w:r(?:\s[^>]*)?(?:/>|>.*?</w:r>)").find_iter(p) {
                let r = r.as_str();
                if r.ends_with("/>") {
                    continue;
                }
                let own =
                    first(rfont, r).or_else(|| fonts.get(&first(re!(r#"<w:rStyle w:val="([^"]+)""#), r)?).cloned());
                let mut text = String::new();
                for c in re!(r"<w:t(?: [^>]*)?>([^<]*)</w:t>|<w:(tab|br|cr|noBreakHyphen)(?-u:\b)").captures_iter(r) {
                    match (c.get(1), c.get(2).map(|m| m.as_str())) {
                        (Some(t), _) => text += &unescape(t.as_str()),
                        (_, Some("tab")) => text.push('\t'),
                        (_, Some("noBreakHyphen")) => text.push('-'),
                        _ => text.push('\n'),
                    }
                }
                let preeti = own.as_ref().or(base).is_some_and(|f| preeti::is_font(f)) && !has_nepali(&text);
                *converted |= preeti && !text.trim().is_empty();
                // a footnote mark typed by hand: "नि.नं. ७९१५" and a raised १ isn't 79151
                if r.contains(r#"<w:vertAlign w:val="superscript""#) && text.chars().all(is_digit) {
                    text.insert(0, ' ');
                }
                if !text.trim().is_empty() || !text.is_empty() && !runs.is_empty() {
                    runs.push(Run { text, preeti });
                }
            }
            join(&runs)
        })
        .collect()
}

/// The font each paragraph style ends up with. The default is under "".
fn fonts_by_style(xml: &str) -> HashMap<String, String> {
    let first = |re: &regex::Regex, s: &str| re.captures(s).map(|c| c[1].to_owned());
    let rfont = re!(r#"<w:rFonts[^>]*w:(?:ascii|hAnsi|cs)="([^"]+)""#);
    let base = re!(r"(?s)<w:docDefaults>.*?</w:docDefaults>").find(xml).and_then(|m| first(rfont, m.as_str()));
    let mut font: HashMap<String, String> = HashMap::new();
    let mut parent: HashMap<String, String> = HashMap::new();
    let mut default = None;
    for s in re!(r"(?s)<w:style .*?</w:style>").find_iter(xml) {
        let s = s.as_str();
        let Some(id) = first(re!(r#"w:styleId="([^"]+)""#), s) else { continue };
        let own = first(rfont, s);
        if (s.contains("w:default=\"1\"") || s.contains("w:default=\"true\"")) && s.contains("w:type=\"paragraph\"") {
            default = own.clone();
        }
        if let Some(up) = first(re!(r#"<w:basedOn w:val="([^"]+)""#), s) {
            parent.insert(id.clone(), up);
        }
        if let Some(own) = own {
            font.insert(id, own);
        }
    }
    let mut out = font.clone();
    for id in parent.keys() {
        let mut at = Some(id);
        for _ in 0..12 {
            at = at.filter(|x| !font.contains_key(*x)).and_then(|x| parent.get(x)).or(at);
        }
        if let Some(f) = at.and_then(|x| font.get(x)) {
            out.insert(id.clone(), f.clone());
        }
    }
    if let Some(f) = default.or(base) {
        out.insert(String::new(), f);
    }
    out
}

// --- pdf ---

/// A piece of text as pdf.js gives it: where it stands on the page, and in what font.
#[derive(Debug, Deserialize)]
pub struct Piece {
    pub text: String,
    pub font: String,
    pub y: f64,
    /// The last on its line.
    pub end: bool,
}

pub fn pdf(pages: &[Vec<Piece>]) -> Result<Doc, Problem> {
    let mut sheets: Vec<Vec<String>> = Vec::new();
    let mut converted = false;
    for page in pages {
        let mut lines: Vec<(f64, Vec<Run>)> = Vec::new();
        let mut open = false;
        for p in page {
            let preeti = preeti::is_font(&p.font) && !has_nepali(&p.text);
            converted |= preeti && !p.text.trim().is_empty();
            let run = Run { text: p.text.clone(), preeti };
            match lines.last_mut() {
                Some((y, runs)) if open && (*y - p.y).abs() < 4.0 => runs.push(run),
                _ => lines.push((p.y, vec![run])),
            }
            open = !p.end;
        }
        sheets.push(
            lines.iter().map(|(_, runs)| join(runs).trim_end().to_owned()).filter(|l| !l.trim().is_empty()).collect(),
        );
    }
    trim_pages(&mut sheets);
    let out: Vec<String> = sheets.concat();
    // PDF lines stop at the margin. A line that doesn't end a sentence runs on into the next.
    let text = out.join("\n");
    let text = look!(r"([^\n।:?.])\n(?=\S)(?!\s*(?:\(?[०-९0-9क-ह]{1,3}[).।]|[•§*-]\s))")
        .replace_all(&text, "${1} ")
        .into_owned();
    let text = if !converted && preeti::looks_like(&text) { preeti::to_unicode(&text) } else { text };
    let text = if is_drawn(&text) { typed(&text) } else { text };
    not_empty(Doc { damaged: is_damaged(&text), text: tidy(&text) })
}

/// Page numbers, and what stands at the head or foot of every page. Left in, they'd cut a sentence that runs over the page.
fn trim_pages(pages: &mut [Vec<String>]) {
    let number = |l: &str| {
        re!(r"(?i)^[\s–—-]*(?:(?:पृष्ठ|पाना|page)\s*(?:नं\.?)?)?[\s:–—-]*[०-९0-9]{1,4}\s*(?:(?:/|of|मध्ये|को)\s*[०-९0-9]{1,4})?[\s–—-]*$").is_match(l)
    };
    let plain = |l: &str| re!("[०-९0-9]+").replace_all(l.trim(), "#").into_owned();
    for foot in [false, true] {
        for _ in 0..3 {
            let edge = |p: &Vec<String>| if foot { p.last() } else { p.first() }.cloned();
            let edges: Vec<Option<String>> = pages.iter().map(edge).collect();
            let often = |l: &str| {
                pages.len() > 2 && edges.iter().flatten().filter(|e| plain(e) == plain(l)).count() * 2 > pages.len()
                    || pages.len() == 2
                        && !l.trim().is_empty()
                        && edges.iter().flatten().filter(|e| plain(e) == plain(l)).count() == 2
            };
            let gone: Vec<bool> = edges.iter().map(|e| e.as_deref().is_some_and(|l| number(l) || often(l))).collect();
            if !gone.contains(&true) {
                break;
            }
            for (p, _) in pages.iter_mut().zip(gone).filter(|x| x.1) {
                if foot {
                    p.pop();
                } else {
                    p.remove(0);
                }
            }
        }
    }
}

/// Some programs, macOS among them, put letters into a PDF in the order they're drawn: "िनणर्य" for निर्णय.
/// ि never starts a word or follows another vowel sign, so a text where it often does is one of those.
fn is_drawn(text: &str) -> bool {
    let first = re!(r"(?:^|[^\p{L}\p{M}]|[ा-ौ])ि\p{L}").find_iter(text).count();
    let letters = text.chars().filter(|c| crate::text::is_consonant(*c)).count();
    first > 2 && first as f64 / letters as f64 > 0.004
}
/// Back to the order they're typed: ि after its consonants, र् before them.
fn typed(text: &str) -> String {
    let text = re!(r"ि((?:[क-ह]\x{093c}?्)*[क-ह]\x{093c}?)").replace_all(text, "${1}ि");
    re!(r"((?:[क-ह]\x{093c}?्)*[क-ह]\x{093c}?)([ा-ौ]*[ंँ]?)र्").replace_all(&text, "र्${1}${2}").into_owned()
}

/// Vowel signs with nothing to sit on: the usual sign that Word wrote the wrong characters into a PDF.
pub fn is_damaged(text: &str) -> bool {
    let loose = re!(r"(?:^|[\s\x{093e}-\x{094c}])[\x{093e}-\x{094d}]").find_iter(text).count();
    let letters = text.chars().filter(|c| crate::text::is_consonant(*c)).count();
    letters > 200 && loose as f64 / letters as f64 > 0.004
}
