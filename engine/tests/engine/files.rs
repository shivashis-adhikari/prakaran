use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use prakaran_engine::Problem;
use prakaran_engine::draft::check;
use prakaran_engine::export;
use prakaran_engine::files::{Piece, is_damaged, pdf, plain, read_document};
use prakaran_engine::preeti::{from_unicode, to_unicode};
use prakaran_engine::research::{Line, research};
use zip::write::SimpleFileOptions;

use crate::fixture::{LIB, folder};

const SENTENCE: &str = "करारको दायित्व पूरा नगर्ने पक्षले अर्को पक्षलाई क्षतिपूर्ति तिर्नुपर्छ ।";

fn file(name: &str, data: &[u8]) -> PathBuf {
    let path = folder().join(name);
    std::fs::write(&path, data).unwrap();
    path
}
fn word(body: &str, styles: &str) -> PathBuf {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [
        ("word/document.xml", format!("<w:document><w:body>{body}</w:body></w:document>")),
        ("word/styles.xml", styles.to_owned()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    file("a.docx", &zip.finish().unwrap().into_inner())
}
fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn text_of(path: PathBuf) -> String {
    read_document(&path).unwrap().text
}

#[test]
fn a_word_file_typed_in_preeti() {
    let typed = from_unicode(SENTENCE);
    let half = typed.char_indices().nth(typed.chars().count() / 2).unwrap().0; // Word splits runs anywhere, even inside a syllable
    let run = |s: &str| {
        format!(
            r#"<w:r><w:rPr><w:rFonts w:ascii="Preeti" w:hAnsi="Preeti"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
            xml(s)
        )
    };
    assert_eq!(text_of(word(&format!("<w:p>{}{}</w:p>", run(&typed[..half]), run(&typed[half..])), "")), SENTENCE);
}

#[test]
fn preeti_set_by_a_paragraph_style_with_a_word_in_another_font() {
    let styles = r#"<w:styles><w:style w:type="paragraph" w:styleId="Base"><w:rPr><w:rFonts w:ascii="Preeti"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Body"><w:basedOn w:val="Base"/></w:style></w:styles>"#;
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Body"/></w:pPr><w:r><w:t>{}</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="Arial"/></w:rPr><w:t xml:space="preserve"> Court</w:t></w:r></w:p>"#,
        xml(&from_unicode("अदालत"))
    );
    assert_eq!(text_of(word(&body, styles)), "अदालत Court");
}

#[test]
fn tabs_breaks_and_escapes() {
    let text = text_of(word(
        "<w:p><w:r><w:t>क &amp; ख</w:t><w:tab/><w:t>ग</w:t></w:r></w:p><w:p><w:r><w:t>घ</w:t><w:br/><w:t>ङ</w:t></w:r></w:p>",
        "",
    ));
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["क", "&", "ख", "ग", "घ", "ङ"]);
}

#[test]
fn pasted_preeti_is_converted_and_english_is_not() {
    let nepali = "वादीले दाबी गरेको भनी नेपाल सरकारको तर्फबाट अदालतमा निवेदन गरेको देखिन्छ ।";
    let english = "The appellant relies on Decision No. 9000 of the Supreme Court of Nepal.";
    assert_eq!(plain(&from_unicode(nepali)).text, nepali);
    assert_eq!(plain(english).text, english);
    assert_eq!(to_unicode(&from_unicode("35% [क]")), "३५% (क)");
}

#[test]
fn files_it_cannot_read() {
    for (name, data, code) in [
        ("old.doc", "x", "doc"),
        ("photo.png", "x", "type"),
        ("empty.txt", "  \n ", "empty"),
        ("torn.docx", "PK not really", "broken"),
    ] {
        assert_eq!(read_document(&file(name, data.as_bytes())), Err(Problem(code)), "{name}");
    }
    assert_eq!(read_document(&folder().join("gone.docx")), Err(Problem("gone")));
}

#[test]
fn a_pdf_page() {
    let piece = |text: &str, font: &str, y: f64, end: bool| Piece { text: text.into(), font: font.into(), y, end };
    let page = vec![
        piece("NKP 2071, Decision ", "Helvetica", 720.0, false),
        piece("No. 9000 holds that", "Helvetica", 720.0, true),
        piece("damages are payable.", "Helvetica", 704.0, true),
        piece(&from_unicode("अदालत"), "ABCDEF+Preeti", 688.0, true),
    ];
    assert_eq!(pdf(&[page]).unwrap().text, "NKP 2071, Decision No. 9000 holds that damages are payable.\nअदालत");
}

#[test]
fn text_a_pdf_has_scrambled_is_reported() {
    assert!(!is_damaged(&SENTENCE.repeat(12)));
    assert!(is_damaged(&"करारक ो दायित्व पूर ा नगन ेर् पक्षल े अकार् े पक्षलाई क्षि तपूि त र्".repeat(12)));
}

#[test]
fn an_exported_answer_opens_again_and_passes_its_own_check() {
    let a = research(&LIB, "करार उल्लङ्घनमा क्षतिपूर्ति पाइन्छ?", None, &|_| (), &[], &AtomicBool::new(false)).unwrap();
    let text = text_of(file("answer.docx", &export::answer(&a).unwrap()));
    assert!(text.contains("निर्णय नं. ९०००"), "{text}");
    assert_eq!(check(&LIB, &text).counts.bad, 0);
}

#[test]
fn an_exported_answer_keeps_old_law_apart() {
    let mut a = research(&LIB, "करार उल्लङ्घनमा क्षतिपूर्ति पाइन्छ?", None, &|_| (), &[], &AtomicBool::new(false)).unwrap();
    let line = |text: &str, old| Line { text: text.into(), cites: vec![1], old };
    a.lines = vec![line("साविकको नियम ।", true), line("हालको नियम ।", false)];
    let text = text_of(file("old.docx", &export::answer(&a).unwrap()));
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}: {text}"));
    assert!(at("हालको नियम") < at("पुरानो कानून") && at("पुरानो कानून") < at("साविकको नियम"));
}

/// macOS writes Devanagari into a PDF in the order it's drawn.
#[test]
fn a_pdf_in_drawing_order() {
    let drawn = "िनणर्य: दूिषत दतार् बदर गनर् हदम्याद लाग्दैन भन्ने िसद्धान्त प्रितपादन भएको, व्यिक्तको कायर् आकिषर्त हुने ।";
    let typed = "निर्णय: दूषित दर्ता बदर गर्न हदम्याद लाग्दैन भन्ने सिद्धान्त प्रतिपादन भएको, व्यक्तिको कार्य आकर्षित हुने ।";
    let page = |s: &str| vec![Piece { text: s.to_owned(), font: String::new(), y: 1.0, end: true }];
    let doc = pdf(&[page(drawn)]).unwrap();
    assert_eq!((doc.text.as_str(), doc.damaged), (typed, false));
    assert_eq!(pdf(&[page(typed)]).unwrap().text, typed);
}

#[test]
fn self_closing_paragraphs_and_hansi_preeti_and_newlines_in_export() {
    let typed = from_unicode("अदालतको निर्णय");
    let body = format!(
        r#"<w:p w:rsidR="0001"/><w:p><w:r><w:rPr><w:rFonts w:hAnsi="Preeti"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
        xml(&typed)
    );
    assert_eq!(text_of(word(&body, "")), "अदालतको निर्णय");
    assert_eq!(to_unicode(&from_unicode("कर्फ्यू")), "कर्फ्यू");
    let mut a = research(&LIB, "करार उल्लङ्घनमा क्षतिपूर्ति पाइन्छ?", None, &|_| (), &[], &AtomicBool::new(false)).unwrap();
    a.lines = vec![Line {
        text: "पहिलो लाइन\nदोस्रो लाइन".into(), cites: vec![1], old: false
    }];
    let bytes = export::answer_in(&a, true, true).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut doc_xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut doc_xml).unwrap();
    assert!(doc_xml.contains("<w:br/>"), "expected line break in docx XML");
    assert!(doc_xml.contains("Decisions"), "expected English heading");
}
