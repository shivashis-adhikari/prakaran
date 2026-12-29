//! A library of six invented judgments and three invented laws, small enough to read.

use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use prakaran_engine::dates::Bs;
use prakaran_engine::decision::{Decision, Para};
use prakaran_engine::library::Library;
use prakaran_engine::schema::Part;
use prakaran_engine::write::{LawFile, SectionFile, Writer};

type Paras<'a> = &'a [(i64, &'a str)];

#[allow(clippy::too_many_arguments)]
fn decision(
    id: i64,
    number: i64,
    year: i64,
    bench: &'static str,
    sides: (&str, &str),
    note: (&str, i64),
    paras: Paras,
    subject: &str,
) -> Decision {
    let facts =
        Para {
            n: None, part: Part::Facts, text: "वादीले आफ्नो जग्गा प्रतिवादीले दर्ता गरेको भनी फिराद दिएको देखियो ।".into()
        };
    Decision {
        id,
        number: Some(number),
        year: Some(year),
        bench: Some(bench),
        subject: subject.into(),
        petitioner: sides.0.into(),
        respondent: sides.1.into(),
        volume: Some(60),
        month: "साउन".into(),
        issue: "4".into(),
        decided: Some(Bs { y: 2070, m: 3, d: 10 }),
        judges: vec!["माननीय न्यायाधीश श्री हरिप्रसाद ढुङ्गाना".into()],
        case_no: vec!["070-CI-0100".into()],
        headnotes: vec![(note.0.into(), Some(note.1))],
        paras: std::iter::once(facts)
            .chain(paras.iter().map(|(n, text)| Para { n: Some(*n), part: Part::Reasoning, text: (*text).into() }))
            .collect(),
        ..Decision::default()
    }
}

pub fn decisions() -> Vec<Decision> {
    vec![
        decision(
            1,
            7001,
            2060,
            "joint",
            ("काठमाडौँ जिल्ला बस्ने मोतीलाल बज्राचार्य", "ऐ. बस्ने सूर्यमान डङ्गोल"),
            ("दूषित दर्ता बदर गर्न हदम्यादको अभावले बाधा नपार्ने ।", 4),
            &[
                (3, "वादीले हदम्यादभित्र फिराद नगरेको भन्ने जिकिर प्रतिवादीले लिएको पाइन्छ ।"),
                (
                    4,
                    "अर्काको हकको जग्गा झुक्याई गरेको दूषित दर्ता बदर गर्न हदम्यादको अभावले बाधा पार्न सक्दैन । यस्तो दर्ताले हक सिर्जना गर्दैन ।",
                ),
            ],
            "दर्ता बदर",
        ),
        decision(
            2,
            7500,
            2062,
            "joint",
            ("ललितपुर जिल्ला बस्ने तुलसीराम खनाल", "ऐ. बस्ने गोविन्द पराजुली"),
            ("दूषित दर्ता बदर गर्न हदम्याद नाघेपछि नमिल्ने ।", 2),
            &[(2, "कानूनले तोकेको हदम्याद नाघेपछि दूषित दर्ता बदर गर्न मिल्दैन । हदम्याद बिनाको फिराद खारेज हुन्छ ।")],
            "दर्ता बदर",
        ),
        decision(
            3,
            8000,
            2066,
            "full",
            ("भक्तपुर जिल्ला बस्ने पूर्णिमा सुवाल", "ऐ. बस्ने नरेश कोजु"),
            ("दूषित दर्ता बदर गर्न हदम्याद बाधक नहुने ।", 5),
            &[
                (
                    4,
                    "यस अदालतको संयुक्त इजलासबाट मोतीलाल बज्राचार्य विरुद्ध सूर्यमान डङ्गोल (ने.का.प. २०६०, नि.नं. ७००१) मा प्रतिपादित सिद्धान्त मनासिब देखिन्छ ।",
                ),
                (
                    5,
                    "दूषित दर्ता बदर गर्न हदम्याद बाधक हुँदैन । तुलसीराम खनाल विरुद्ध गोविन्द पराजुली (ने.का.प. २०६२, नि.नं. ७५००) मा भएको व्याख्या अमान्य घोषित गरिएको छ ।",
                ),
            ],
            "दर्ता बदर",
        ),
        decision(
            4,
            8500,
            2069,
            "joint",
            ("कास्की जिल्ला बस्ने बिमला गौचन", "ऐ. बस्ने टेकनाथ बराल"),
            ("चेक अनादरको कसूरमा एक वर्षभित्र जाहेरी दिनुपर्ने ।", 3),
            &[
                (3, "बैङ्कमा रकम नभई चेक काटेमा चेक अनादर हुन्छ । त्यस्तो कसूरमा थाहा पाएको मितिले एक वर्षभित्र जाहेरी दिनुपर्छ ।"),
                (
                    4,
                    "मोतीलाल बज्राचार्य विरुद्ध सूर्यमान डङ्गोल (ने.का.प. २०६०, नि.नं. ७००१) मा प्रतिपादित सिद्धान्त प्रस्तुत मुद्दामा आकर्षित हुने देखिएन ।",
                ),
            ],
            "चेक अनादर",
        ),
        decision(
            5,
            9000,
            2071,
            "joint",
            ("मोरङ जिल्ला बस्ने जीवनाथ सुब्बा", "ऐ. बस्ने दीपेन्द्र लिम्बू"),
            ("करारको म्याद नाघेपछि क्षतिपूर्ति दाबी गर्न मिल्ने ।", 6),
            &[(
                6,
                "करारको दायित्व पूरा नगर्ने पक्षले अर्को पक्षलाई क्षतिपूर्ति तिर्नुपर्छ । करार ऐन, २०५६ को दफा ८३ ले यही व्यवस्था गरेको छ ।",
            )],
            "करार",
        ),
        decision(
            6,
            9400,
            2072,
            "joint",
            ("दाङ जिल्ला बस्ने झपट पुन", "ऐ. बस्ने लोकबहादुर वली"),
            ("सगोलको सम्पत्तिमा सबै अंशियारको समान हक हुने ।", 1),
            &[
                (1, "सगोलमा रहँदा आर्जन गरेको सम्पत्तिमा सबै अंशियारको समान हक हुन्छ ।"),
                (2, "Section 83 of the Contract Act was relied on. Section 84 of the Contract Act, 2056 applies."),
            ],
            "अंश",
        ),
    ]
}

pub fn law(title: &str, year: i64, sections: &[(&str, &str, &str)]) -> LawFile {
    let sections = sections
        .iter()
        .map(|(no, title, text)| SectionFile {
            no: (*no).into(),
            title: (*title).into(),
            chapter: String::new(),
            text: (*text).into(),
        })
        .collect();
    LawFile {
        title: title.into(),
        year: Some(year),
        kind: "act".into(),
        volume: "1".into(),
        page: String::new(),
        pdf: "x.pdf".into(),
        certain: 1.0,
        preamble: String::new(),
        sections,
        schedules: String::new(),
    }
}
fn laws() -> Vec<LawFile> {
    vec![
        law("पुरानो करार ऐन", 2023, &[("1", "नाम", "यस ऐनको नाम “पुरानो करार ऐन, २०२३” रहेको छ ।")]),
        law(
            "करार ऐन",
            2056,
            &[
                ("83", "क्षतिपूर्ति", "करार उल्लङ्घन भएमा मर्का पर्ने पक्षले क्षतिपूर्ति पाउनेछ ।"),
                ("89", "हदम्याद", "दफा ८३ बमोजिम क्षतिपूर्तिको लागि करार उल्लङ्घन भएको मितिले दुई वर्षभित्र नालिस गर्नु पर्नेछ ।"),
                ("90", "खारेजी", "पुरानो करार ऐन, २०२३ खारेज गरिएको छ ।"),
            ],
        ),
        law(
            "कर ऐन",
            2058,
            &[
                ("1", "कर निर्धारण", "कर अधिकृतले कर निर्धारण गर्नेछ ।"),
                ("2", "पुनः कर निर्धारण", "कर अधिकृतले पुनः कर निर्धारण गर्न सक्नेछ ।"),
                ("3", "कर निर्धारणको सूचना", "कर निर्धारणको सूचना दिनु पर्नेछ ।"),
                ("4", "कर निर्धारणको आधार", "कर निर्धारणको आधार खुलाउनु पर्नेछ ।"),
                ("5", "पुनरावेदन", "कर निर्धारणमा चित्त नबुझ्नेले कर न्यायाधिकरण ऐन, २०३१ बमोजिम पुनरावेदन दिन सक्नेछ ।"),
                ("6", "कर निर्धारणको अभिलेख", "कर निर्धारणको अभिलेख राख्नु पर्नेछ ।"),
                ("7", "कर निर्धारणको ढाँचा", "कर निर्धारणको ढाँचा तोकिए बमोजिम हुनेछ ।"),
            ],
        ),
        law("कर न्यायाधिकरण ऐन", 2031, &[("9", "म्याद", "न्यायाधिकरणमा पुनरावेदन निर्णय सुनिपाएको पैंतीस दिनभित्र दिनु पर्नेछ ।")]),
        law(
            "बैङ्किङ्ग कसूर ऐन",
            2064,
            &[
                ("3", "चेक अनादर", "खातामा रकम नभई चेक काट्न हुँदैन ।"),
                ("17", "हदम्याद", "यस ऐन अन्तर्गतको कसूरमा थाहा पाएको मितिले एक वर्षभित्र उजुर गर्नु पर्नेछ ।"),
            ],
        ),
    ]
}

/// A new folder each time.
pub fn folder() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "prakaran-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

pub fn build() -> PathBuf {
    let path = folder().join("library.db");
    let mut w = Writer::create(&path).unwrap();
    w.add_laws(laws()).unwrap();
    for d in decisions() {
        w.add_decision(d).unwrap();
    }
    w.finish().unwrap();
    path
}
pub static LIB: LazyLock<Library> = LazyLock::new(|| Library::open(&build()).unwrap());
