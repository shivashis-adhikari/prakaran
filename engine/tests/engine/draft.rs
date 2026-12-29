use prakaran_engine::draft::{Code, Level, check};
use serde_json::json;

use crate::fixture::LIB;

fn codes(text: &str) -> Vec<Code> {
    check(&LIB, text).items.iter().flat_map(|i| i.findings.iter().map(|f| f.code)).collect()
}

#[test]
fn a_correct_citation_raises_nothing() {
    let r = check(&LIB, "मोतीलाल बज्राचार्य विरुद्ध सूर्यमान डङ्गोल (ने.का.प. २०६०, नि.नं. ७००१) मा यही सिद्धान्त छ ।");
    assert_eq!(r.items[0].card.as_ref().unwrap().number, Some(7001));
    assert_eq!(r.items[0].findings.iter().map(|f| f.code).collect::<Vec<_>>(), [Code::Distinguished]);
}

#[test]
fn mistakes() {
    for (what, text, code) in [
        ("a number that isn't there", "ने.का.प. २०६२, नि.नं. ७५०१ मा यस्तै छ ।", Code::Missing),
        ("a number from another decade", "ने.का.प. २०४०, नि.नं. ८९९९ मा यस्तै छ ।", Code::NumberYear),
        ("the wrong year", "ने.का.प. २०६५, नि.नं. ९००० मा यस्तै छ ।", Code::Year),
        ("the wrong names", "घनश्याम ओझा विरुद्ध कमला बस्नेत (ने.का.प. २०७१, नि.नं. ९०००) मा यस्तै छ ।", Code::Parties),
        ("a paragraph past the end", "ने.का.प. २०७१, नि.नं. ९०००, प्रकरण नं. ४० मा यस्तै छ ।", Code::Pin),
        ("an overruled decision", "ने.का.प. २०६२, नि.नं. ७५०० मा यस्तै छ ।", Code::Overruled),
        ("words turned round", "“दूषित दर्ता बदर गर्न हदम्याद बाधक हुन्छ” (ने.का.प. २०६६, नि.नं. ८०००) ।", Code::QuoteChanged),
        (
            "words from another judgment",
            "“बैङ्कमा रकम नभई चेक काटेमा चेक अनादर हुन्छ” (ने.का.प. २०७१, नि.नं. ९०००) ।",
            Code::QuoteElsewhere,
        ),
        (
            "words from nowhere",
            "“बालबालिकाको सर्वोत्तम हितलाई सधैँ प्राथमिकता दिनुपर्छ” (ने.का.प. २०७१, नि.नं. ९०००) ।",
            Code::QuoteMissing,
        ),
        (
            "words from the facts, not the holding",
            "“वादीले आफ्नो जग्गा प्रतिवादीले दर्ता गरेको भनी फिराद दिएको” (ने.का.प. २०७१, नि.नं. ९०००) ।",
            Code::QuoteArgument,
        ),
        ("a repealed Act", "पुरानो करार ऐन, २०२३ बमोजिम हुन्छ ।", Code::LawRepealed),
        ("an Act with the wrong year", "करार ऐन, २०५४ बमोजिम हुन्छ ।", Code::LawYear),
        ("a section past the end", "करार ऐन, २०५६ को दफा ९९ बमोजिम हुन्छ ।", Code::SectionMissing),
    ] {
        assert!(codes(text).contains(&code), "{what}: {:?}", codes(text));
    }
}

#[test]
fn a_true_quotation_is_matched_to_its_paragraph() {
    let r = check(&LIB, "“सगोलमा रहँदा आर्जन गरेको सम्पत्तिमा सबै अंशियारको समान हक हुन्छ” (ने.का.प. २०७२, नि.नं. ९४००) ।");
    assert_eq!(r.items[0].level, Level::Ok);
    assert_eq!(r.items[0].findings.len(), 1);
    assert_eq!(
        (r.items[0].findings[0].code, &r.items[0].findings[0].values),
        (Code::QuoteExact, &json!({ "number": 9400, "pin": 1 }))
    );
}

#[test]
fn a_claim_with_no_quotation_is_shown_the_nearest_passage() {
    let r = check(&LIB, "करारको दायित्व पूरा नगर्ने पक्षले क्षतिपूर्ति तिर्नुपर्छ (ने.का.प. २०७१, नि.नं. ९०००) ।");
    assert!(r.items[0].support.as_ref().unwrap().text.contains("क्षतिपूर्ति तिर्नुपर्छ"));
}

#[test]
fn names_beside_a_citation() {
    let says = |text: &str| {
        check(&LIB, text).items[0]
            .findings
            .iter()
            .filter(|f| f.code == Code::Parties)
            .map(|f| (f.level, f.values["number"].as_i64()))
            .collect::<Vec<_>>()
    };
    for right in [
        "सुब्बा विरुद्ध लिम्बू (ने.का.प. २०७१, नि.नं. ९०००) ।",
        "यस सम्बन्धमा जीवनाथ सुब्बा वि. दिपेन्द्र लिम्बु, ने.का.प. २०७१, नि.नं. ९००० ।",
        "ने.का.प. २०७१, नि.नं. ९००० (जीवनाथ सुब्बा वि. दीपेन्द्र लिम्बू) ।",
        "ने.का.प. २०७१, नि.नं. ९०००, जीवनाथ सुब्बा वि. दीपेन्द्र लिम्बू; ने.का.प. २०७२, नि.नं. ९४००, झपट पुन वि. लोकबहादुर वली ।",
        "यो कानून विरुद्ध हुने भनी ने.का.प. २०७१, नि.नं. ९००० मा छ ।",
    ] {
        assert_eq!(says(right), [], "{right}");
    }
    assert_eq!(says("ने.का.प. २०७१, नि.नं. ९००० (घनश्याम ओझा वि. कमला बस्नेत) ।"), [(Level::Warn, None)]);
    assert_eq!(says("जीवनाथ सुब्बा विरुद्ध कमला बस्नेत (ने.का.प. २०७१, नि.नं. ९०००) ।"), [(Level::Note, None)]);
    // 7001 mistyped as 7500, with the right names
    assert_eq!(says("मोतीलाल बज्राचार्य विरुद्ध सूर्यमान डङ्गोल (ने.का.प. २०६२, नि.नं. ७५००) ।"), [(Level::Warn, None)]);
    assert_eq!(says("मोतीलाल बज्राचार्य विरुद्ध सूर्यमान डङ्गोल (ने.का.प. २०६०, नि.नं. ७५००) ।"), [(Level::Warn, Some(7001))]);
}

#[test]
fn quotations_as_people_type_them() {
    let first = |text: &str| {
        codes(text).into_iter().find(|c| {
            matches!(
                c,
                Code::QuoteExact | Code::QuoteSpelling | Code::QuoteChanged | Code::QuoteMissing | Code::QuoteElsewhere
            )
        })
    };
    for (text, code) in [
        ("“बैङ्कमा रकम नभई चेक काटेमा … एक वर्षभित्र जाहेरी दिनुपर्छ” (ने.का.प. २०६९, नि.नं. ८५००) ।", Some(Code::QuoteExact)),
        (
            "“करारको दायित्व पूरा नगर्ने पक्षले अर्को पक्षलाई क्षतिपूर्ति तिर्नु पर्छ” (ने.का.प. २०७१, नि.नं. ९०००) ।",
            Some(Code::QuoteSpelling),
        ),
        (
            "“क्षतिपूर्ति तिर्नुपर्छ । करार ऐन, 2056 को दफा 83 ले यही व्यवस्था गरेको” (ने.का.प. २०७१, नि.नं. ९०००) ।",
            Some(Code::QuoteExact),
        ),
        ("ने.का.प. २०७१, नि.नं. ९००० मा सिद्धान्त छ । प्रतिवादीले बयानमा “मैले वादीलाई कहिल्यै कुटपिट गरेको छैन” भनेको छ ।", None),
        (
            "ने.का.प. २०७२, नि.नं. ९४०० मा “सगोलमा रहँदा आर्जन गरेको सम्पत्तिमा सबै अंशियारको समान हक हुन्छ” भनी र ने.का.प. २०७१, नि.नं. ९००० मा अर्को कुरा छ ।",
            Some(Code::QuoteExact),
        ),
        // each beside its own citation, but the other's words
        (
            "ने.का.प. २०७१, नि.नं. ९००० मा “सगोलमा रहँदा आर्जन गरेको सम्पत्तिमा सबै अंशियारको समान हक हुन्छ” भनी र ने.का.प. २०७२, नि.नं. ९४०० मा “करारको दायित्व पूरा नगर्ने पक्षले अर्को पक्षलाई क्षतिपूर्ति तिर्नुपर्छ” भनिएको छ ।",
            Some(Code::QuoteElsewhere),
        ),
        (
            "„सगोलमा रहँदा आर्जन गरेको सम्पत्तिमा सबै अंशियारको समान हक हुन्छ“ (ने.का.प. २०७२, नि.नं. ९४००) ।",
            Some(Code::QuoteExact),
        ),
        ("“यस्तो दर्ताले हक सिर्जना गर्दछ” (ने.का.प. २०६०, नि.नं. ७००१) ।", Some(Code::QuoteChanged)),
    ] {
        assert_eq!(first(text), code, "{text}");
    }
    assert_eq!(
        codes("करार ऐन, २०५६ को दफा ८३ मा “बालबालिकाको सर्वोत्तम हितलाई सधैँ प्राथमिकता दिनुपर्छ” भन्ने व्यवस्था छ ।"),
        [Code::QuoteMissing]
    );
}

#[test]
fn names_in_an_english_draft_are_compared_too() {
    for (names, wrong) in [
        ("Jivanath Subba v. Dipendra Limbu", false),
        ("Jeewanath Subba vs. Deependra Limboo", false),
        ("Jiwan Nath Subba v. Government of Nepal", false),
        ("Ministry of Finance v. Nepal Bank Ltd.", false),
        ("Basanti Devi v. Ram Prasad", true),
        ("Basanti Devi v. Government of Nepal", true),
        ("In Jivanath Subba v. Ram Prasad", true),
    ] {
        for text in [
            format!("See {names}, NKP 2071, Decision No. 9000."),
            format!("NKP 2071, Decision No. 9000 ({names}) says so."),
        ] {
            assert_eq!(codes(&text).contains(&Code::Parties), wrong, "{text}");
        }
    }
}

#[test]
fn constitution_acts_and_repealed_laws_and_direct_question() {
    use prakaran_engine::cite::LawScanner;
    use prakaran_engine::laws::{LawIndex, LawRow};
    // Constituent Assembly Acts must be scanned as Acts, not swallowed as the Constitution.
    let scanner = LawScanner::new(["संविधान सभा सदस्य निर्वाचन ऐन"]);
    let refs = scanner.scan("संविधान सभा सदस्य निर्वाचन ऐन, २०७० को दफा ५ बमोजिम");
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].law, "संविधान सभा सदस्य निर्वाचन ऐन");
    assert_eq!(refs[0].year, Some(2070));
    // Officially repealed laws with <5 uses must still be recognised as real (and therefore flagged LawRepealed, not LawYear).
    let idx = LawIndex::new([
        LawRow {
            id: 1,
            title: "राष्ट्रिय महिला आयोग ऐन".into(),
            year: Some(2074),
            text: true,
            repealed: false,
            uses: 10,
        },
        LawRow {
            id: 2, title: "राष्ट्रिय महिला आयोग ऐन".into(), year: Some(2063), text: false, repealed: true, uses: 1
        },
    ]);
    let r =
        prakaran_engine::cite::LawRef {
            law: "राष्ट्रिय महिला आयोग ऐन".into(), year: Some(2063), ..Default::default()
        };
    assert_eq!(idx.checked(&r).map(|l| l.id), Some(2));
    // A research question mentioning an NKP citation must NOT be hijacked as a direct jump.
    assert!(LIB.direct("ने.का.प. २०७१, नि.नं. ९००० को सिद्धान्त हालको संहितामा लागू हुन्छ?").is_empty());
    assert_eq!(LIB.direct("ने.का.प. २०७१, नि.नं. ९०००").len(), 1);
}
