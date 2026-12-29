//! Word documents: a list of authorities for a matter, a research answer, a draft report.

use std::io::{Cursor, Write};

use indexmap::IndexMap;
use zip::write::SimpleFileOptions;

use crate::Problem;
use crate::draft::{Code, Level, Report};
use crate::format::{citation, citation_en, law_name, reference, reference_en};
use crate::laws::is_constitution;
use crate::library::{Card, Library, unit_of};
use crate::research::Answer;
use crate::schema::Part;
use crate::text::{nepali_digits, unit_slice};
use crate::user::{Matter, Saved};

/// Name, then the bold words at the start, then the text.
type Block = (&'static str, String, String);

fn block(style: &'static str, text: impl Into<String>) -> Block {
    (style, String::new(), text.into())
}
fn led(style: &'static str, lead: impl Into<String>, text: impl Into<String>) -> Block {
    (style, lead.into(), text.into())
}

fn escape(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
/// Kalimati is what Nepali courts accept.
const FONT: &str = r#"<w:rFonts w:ascii="Kalimati" w:hAnsi="Kalimati" w:cs="Kalimati" w:eastAsia="Kalimati"/>"#;

fn styles() -> String {
    let size = |half: u32| format!(r#"<w:sz w:val="{half}"/><w:szCs w:val="{half}"/>"#);
    let bold = |half| format!("<w:b/><w:bCs/>{}", size(half));
    let style = |id: &str, extra: &str, para: &str, run: &str| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"{extra}><w:name w:val="{id}"/><w:pPr>{para}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#
        )
    };
    format!(
        r#"<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr>{FONT}{}<w:lang w:val="ne-NP" w:bidi="ne-NP"/></w:rPr></w:rPrDefault></w:docDefaults>{}{}{}{}{}</w:styles>"#,
        size(22),
        style("normal", r#" w:default="1""#, r#"<w:spacing w:after="120" w:line="300" w:lineRule="auto"/>"#, ""),
        style("title", "", r#"<w:spacing w:after="240"/>"#, &bold(32)),
        style("heading", "", r#"<w:keepNext/><w:spacing w:before="280" w:after="120"/>"#, &bold(25)),
        style("quote", "", r#"<w:spacing w:after="120" w:line="290" w:lineRule="auto"/><w:ind w:left="480"/>"#, ""),
        style(
            "list",
            "",
            r#"<w:spacing w:after="100" w:line="290" w:lineRule="auto"/><w:ind w:left="420" w:hanging="420"/>"#,
            ""
        ),
    )
}

fn docx(blocks: &[Block]) -> Result<Vec<u8>, Problem> {
    let run = |props: &str, text: &str| {
        let inner = text
            .split('\n')
            .map(|part| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(part)))
            .collect::<Vec<_>>()
            .join("<w:br/>");
        format!("<w:r>{props}{inner}</w:r>")
    };
    let body: String = blocks
        .iter()
        .map(|(style, lead, text)| {
            let lead =
                if lead.is_empty() { String::new() } else { run("<w:rPr><w:b/><w:bCs/></w:rPr>", &format!("{lead} ")) };
            format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{lead}{}</w:p>"#, run("", text))
        })
        .collect();
    const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
    const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let relation = |kind: &str, target: &str| {
        format!(
            r#"<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="rId1" Type="{OFFICE}/{kind}" Target="{target}"/></Relationships>"#
        )
    };
    let files = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{WORD}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{WORD}.styles+xml"/></Types>"#
            ),
        ),
        ("_rels/.rels", relation("officeDocument", "word/document.xml")),
        ("word/_rels/document.xml.rels", relation("styles", "styles.xml")),
        ("word/styles.xml", styles()),
        (
            "word/document.xml",
            format!(
                r#"<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1300" w:right="1300" w:bottom="1300" w:left="1500" w:header="700" w:footer="700" w:gutter="0"/></w:sectPr></w:body></w:document>"#
            ),
        ),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(name, SimpleFileOptions::default()).map_err(|_| Problem("other"))?;
        zip.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n")?;
        zip.write_all(content.as_bytes())?;
    }
    Ok(zip.finish().map_err(|_| Problem("other"))?.into_inner())
}

fn cite_card(c: &Card, pin: Option<i64>, en_cite: bool) -> String {
    if en_cite { citation_en(c, pin) } else { citation(c, pin) }
}
fn ref_card(c: &Card, en_cite: bool) -> String {
    if en_cite { reference_en(c) } else { reference(c) }
}
fn section_label(title: &str, no: &str, english: bool) -> String {
    if english {
        format!("{} {no}", if is_constitution(title) { "art." } else { "s." })
    } else {
        format!("{} {}", unit_of(title), nepali_digits(no))
    }
}

pub fn authorities(lib: &Library, matter: &Matter, items: &[Saved]) -> Result<Vec<u8>, Problem> {
    authorities_in(lib, matter, items, false, false)
}

pub fn authorities_in(
    lib: &Library,
    matter: &Matter,
    items: &[Saved],
    english: bool,
    en_cite: bool,
) -> Result<Vec<u8>, Problem> {
    let mut out = vec![block("title", &matter.name)];
    if !matter.note.trim().is_empty() {
        out.push(block("normal", matter.note.trim()));
    }
    let quote = |out: &mut Vec<Block>, lead: String, s: &Saved| {
        if !s.item.text.is_empty() {
            out.push(led("quote", lead, &s.item.text));
        }
        if !s.item.note.is_empty() {
            out.push(block("quote", &s.item.note));
        }
    };

    let mut decisions: IndexMap<i64, Vec<&Saved>> = IndexMap::new();
    for s in items.iter().filter(|s| s.item.kind == "decision") {
        decisions.entry(s.item.id).or_default().push(s);
    }
    let mut decisions: Vec<_> = decisions.into_iter().filter_map(|(id, list)| Some((lib.card(id)?, list))).collect();
    decisions.sort_by_key(|d| d.0.year);
    if !decisions.is_empty() {
        out.push(block("heading", if english { "Decisions" } else { "नजिर" }));
    }
    for (i, (card, list)) in decisions.into_iter().enumerate() {
        let num = if english { format!("{}.", i + 1) } else { format!("{}.", nepali_digits(i + 1)) };
        out.push(led("list", num, cite_card(card, None, en_cite)));
        for s in list {
            let lead = if s.item.place.is_empty() {
                String::new()
            } else if english {
                format!("para {}:", s.item.place)
            } else {
                format!("प्रकरण नं. {}:", nepali_digits(&s.item.place))
            };
            quote(&mut out, lead, s);
        }
    }

    let sections: Vec<_> =
        items.iter().filter(|s| s.item.kind == "section").filter_map(|s| Some((lib.law(s.item.id)?.card, s))).collect();
    if !sections.is_empty() {
        out.push(block("heading", if english { "Laws" } else { "कानून" }));
    }
    for (i, (law, s)) in sections.into_iter().enumerate() {
        let num = if english { format!("{}.", i + 1) } else { format!("{}.", nepali_digits(i + 1)) };
        out.push(led(
            "list",
            num,
            format!("{}, {}", law_name(&law.title, law.year), section_label(&law.title, &s.item.place, english)),
        ));
        quote(&mut out, String::new(), s);
    }
    docx(&out)
}

pub fn answer(a: &Answer) -> Result<Vec<u8>, Problem> {
    answer_in(a, false, false)
}

pub fn answer_in(a: &Answer, english: bool, en_cite: bool) -> Result<Vec<u8>, Problem> {
    let label = |n: usize| if english { format!("[{n}]") } else { format!("[{}]", nepali_digits(n)) };
    let mut out = vec![block("title", &a.question)];
    let say = |old| {
        a.lines
            .iter()
            .filter(move |l| l.old == old)
            .map(|l| block("normal", format!("{} {}", l.text, l.cites.iter().map(|n| label(*n)).collect::<String>())))
    };
    if a.indirect {
        out.push(block(
            "normal",
            if english {
                "These sources don't answer the question directly."
            } else {
                "यी स्रोतले प्रश्नको सीधा उत्तर दिँदैनन् ।"
            },
        ));
    }
    out.extend(say(false));
    if a.lines.iter().any(|l| l.old) {
        out.push(block("heading", if english { "Old law" } else { "पुरानो कानून" }));
    }
    out.extend(say(true));
    if !a.statutes.is_empty() {
        out.push(block("heading", if english { "Laws" } else { "कानून" }));
    }
    for s in &a.statutes {
        out.push(led(
            "list",
            label(s.n),
            format!("{}, {}: {}", law_name(&s.title, s.year), section_label(&s.title, &s.no, english), s.heading),
        ));
        out.push(block("quote", &s.text));
    }
    if !a.excerpts.is_empty() {
        out.push(block("heading", if english { "Decisions" } else { "नजिर" }));
    }
    for e in &a.excerpts {
        let sep = if e.slot == Part::Separate {
            if english { " (Separate opinion)" } else { " (छुट्टै राय)" }
        } else {
            ""
        };
        out.push(led("list", label(e.n), cite_card(&e.card, e.pin, en_cite) + sep));
        out.push(block("quote", format!("“{}”", e.text)));
        if let Some(o) = &e.old {
            out.push(led(
                "quote",
                if english { "Old law:" } else { "पुरानो कानून:" },
                format!(
                    "{}{}",
                    law_name(&o.title, o.year),
                    o.no.as_ref().map(|n| format!(", {}", section_label(&o.title, n, english))).unwrap_or_default()
                ),
            ));
        }
        if let Some(b) = &e.bad {
            out.push(led(
                "quote",
                if english { "See:" } else { "हेर्नुहोस्:" },
                format!("{}: “{}”", ref_card(&b.card, en_cite), b.sentence),
            ));
        }
    }
    docx(&out)
}

pub fn report(title: &str, r: &Report, wording: &[Vec<String>]) -> Result<Vec<u8>, Problem> {
    report_in(title, r, wording, false, false)
}

/// `wording[item][finding]`: the findings as the interface words them, in its language.
pub fn report_in(
    title: &str,
    r: &Report,
    wording: &[Vec<String>],
    english: bool,
    en_cite: bool,
) -> Result<Vec<u8>, Problem> {
    let mut out = vec![block("title", title)];
    if r.damaged {
        out.push(block(
            "normal",
            if english {
                "The text in this PDF is scrambled, so citations may be missing below."
            } else {
                "PDF को पाठ बिग्रिएकोले केही उद्धरण जाँच नभएका हुन सक्छन् ।"
            },
        ));
    }
    for (i, item) in r.items.iter().enumerate().filter(|(_, i)| i.level != Level::Ok) {
        let name = item.text.trim();
        out.push(block(
            "heading",
            item.card.as_ref().map_or_else(|| name.to_owned(), |c| format!("{name} ({})", cite_card(c, None, en_cite))),
        ));
        for (k, f) in item.findings.iter().enumerate().filter(|(_, f)| f.level != Level::Ok) {
            out.push(block("normal", wording.get(i).and_then(|w| w.get(k)).map_or("", String::as_str)));
            if let Some(by) = &f.by {
                out.push(block("quote", format!("“{}” ({})", by.sentence, ref_card(&by.card, en_cite))));
            } else if let Some(s) = f.source.as_ref().filter(|_| f.code != Code::QuoteExact) {
                out.push(block("quote", format!("“{}”", unit_slice(&s.text, s.found.start, s.found.stop))));
            }
        }
    }
    docx(&out)
}
