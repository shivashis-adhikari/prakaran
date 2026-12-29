use prakaran_engine::cite::{LawScanner, precedents};

/// Every form here was copied from a real judgment.
#[test]
fn one_citation() {
    for (text, number, year, issue, page) in [
        ("ने.का.प.२०६३, अंक १०, नि.नं.६६६२", Some(6662), 2063, Some("10"), None),
        ("ने.का.प. २०६९, नि.नं. ८८२५, अङ्क ५", Some(8825), 2069, Some("5"), None),
        ("ने.का.प.०५७, अङ्क ४, नि.नं.६८८३, पृष्ठ २६८ मा प्रतिपादित", Some(6883), 2057, Some("4"), Some("268")),
        ("ने.का.प. २०५६ अङ्क ६ निर्णय नं. ६७३५) भन्ने सिद्धान्त", Some(6735), 2056, Some("6"), None),
        ("ने.का.प.२०५९, अङ्क १/२, पृष्ठ ८५, नि.नं. ७०६३ मा", Some(7063), 2059, Some("1/2"), Some("85")),
        ("ने.का.प.२०५७, अङ्क ४, पृष्ठ ३४९, नि.नं.६८९४, सिद्धान्तसमेतको", Some(6894), 2057, Some("4"), Some("349")),
        ("नेपाल कानून पत्रिका २०५२ नि.नं. ६०३२ पृष्ठ ५४२ मा", Some(6032), 2052, None, Some("542")),
        ("ने.का.प.२०४८ अङ्क १२ पृष्ठ ५९१", None, 2048, Some("12"), Some("591")),
        ("नेकाप २०७२, नि.नं.९४५२", Some(9452), 2072, None, None),
        ("ने.का.प. २०५१ भाग ३६ अंक ४ नि.न.४८९० पृष्ठ २२६", Some(4890), 2051, Some("4"), Some("226")),
        ("(नेकाप २०४१/४७७/२००५), ७ नं.फाँटवारी", Some(2005), 2041, None, Some("477")),
        ("ने.का.प. २०५९ अं.क ५, ६ नि. नं. ७०८७ पृष्ठ २५४", Some(7087), 2059, Some("5,6"), Some("254")),
        ("ने.का.प., २०७० पुस, नि.नं.९०५३, पृ.११६१", Some(9053), 2070, None, Some("1161")),
        ("NKP 2068, Issue 3, Decision No. 8531", Some(8531), 2068, Some("3"), None),
        ("ने.का.प.२०७५, असोज महिना, निर्णय नम्बर १००२१ मा", Some(10021), 2075, None, None),
        ("ने.का.प. २०६०, माघ, अङ्क १०, नि.नं. ७३०१", Some(7301), 2060, Some("10"), None),
        // and these are the ways people join the parts
        ("ने.का.प. २०६० को नि.नं. ७१६६", Some(7166), 2060, None, None),
        ("ने.का.प. २०६० मा प्रकाशित नि.नं. ७१६६", Some(7166), 2060, None, None),
        ("ने.का.प. २०६० सालको अङ्क १ को नि.नं. ७१६६", Some(7166), 2060, Some("1"), None),
        ("ने.का.प. २०६०, अङ्क १, निर्णय नं.: ७१६६", Some(7166), 2060, Some("1"), None),
        ("ने.का.प. २०६०, अङ्क १, निर्णय नंः ७१६६", Some(7166), 2060, Some("1"), None),
        ("ने.का.प. २०६०-अङ्क-१-नि.नं.-७१६६", Some(7166), 2060, Some("1"), None),
    ] {
        let all = precedents(text);
        let c = all.first().unwrap_or_else(|| panic!("nothing in {text}"));
        assert_eq!(
            (c.number, c.year, c.issue.as_deref(), c.page.as_deref()),
            (number, Some(year), issue, page),
            "{text}"
        );
    }
}

fn numbers(text: &str) -> Vec<i64> {
    precedents(text).iter().filter_map(|r| r.number).collect()
}

#[test]
fn several_in_one_breath() {
    assert_eq!(
        numbers("ने.का.प. २०७५, नि.नं. १०००६, ने.का.प. २०६९, नि.नं. ८८७७ तथा ने.का.प. २०७०, नि.नं. ८९६० मा प्रतिपादित"),
        [10006, 8877, 8960]
    );
    assert_eq!(numbers("प्रतिपादित नजिर (नि.नं. २८५६, १८०७) विपरीत"), [2856, 1807]);
}

#[test]
fn what_only_looks_like_one() {
    for text in ["मालपोत कार्यालयको निर्णय नं. ४५२ मिति २०६५।२।३ को निर्णय", "नेका प्रा.लि. बाट क्षतिपूर्तिबापत २,०४७"]
    {
        assert!(precedents(text).is_empty(), "{text}");
    }
}

#[test]
fn laws() {
    let scanner = LawScanner::new([
        "प्रमाण ऐन",
        "मुलुकी देवानी संहिता",
        "मुलुकी अपराध संहिता",
        "न्याय प्रशासन ऐन",
        "विनिमेय अधिकारपत्र ऐन",
        "उपयोग ऐन",
        "सम्बन्धी ऐन",
    ]);
    for (text, law, year, sections) in [
        ("प्रमाण ऐन, २०३१ को दफा ३ र ५४ बमोजिम", "प्रमाण ऐन", Some(2031), "3 54"),
        ("न्याय प्रशासन ऐन, २०७३ को दफा ११(२)(ख) बमोजिम", "न्याय प्रशासन ऐन", Some(2073), "11"),
        ("नेपालको संविधानको धारा ४६ र १३३(२)(३) बमोजिम", "नेपालको संविधान", None, "46 133"),
        ("मुलुकी ऐन, अंशबन्डाको १, ४, १८, २० र ३० नं. तथा", "मुलुकी ऐन, अंशबन्डा", Some(2020), "1 4 18 20 30"),
        ("अ.बं. १८० नं. बमोजिम", "मुलुकी ऐन, अदालती बन्दोबस्त", Some(2020), "180"),
        ("बिनिमेय अधिकारपत्र ऐन, २०३४ को दफा १०७क बमोजिम", "बिनिमेय अधिकारपत्र ऐन", Some(2034), "107क"),
        ("तथा जग्गा प्राप्ति ऐन, २०३४ को दफा ४", "जग्गा प्राप्ति ऐन", Some(2034), "4"),
        ("मानव बेचबिखन तथा (नियन्त्रण) ऐन, २०६४ को दफा ४", "मानव बेचबिखन तथा (नियन्त्रण) ऐन", Some(2064), "4"),
        ("समेतको प्रतिकूल रहेको न्याय प्रशासन ऐन, २०७३ को दफा ११", "न्याय प्रशासन ऐन", Some(2073), "11"),
        ("दफा ५४, प्रमाण ऐन, २०३१", "प्रमाण ऐन", Some(2031), "54"),
        ("भूउपयोग ऐन, २०७६ को दफा ४", "भूउपयोग ऐन", Some(2076), "4"),
        ("Article 133 of the Constitution of Nepal", "Constitution of Nepal", None, "133"),
        ("मुलुकी देवानी संहिता, २०७४ को दफा २०५ देखि २०८ सम्म", "मुलुकी देवानी संहिता", Some(2074), "205 206 207 208"),
    ] {
        let found: Vec<_> = scanner.scan(text).into_iter().map(|r| (r.law, r.year, r.sections.join(" "))).collect();
        assert_eq!(found, [(law.to_owned(), year, sections.to_owned())], "{text}");
    }
}

#[test]
fn acts_by_their_english_names() {
    let scanner = LawScanner::new([]);
    for (text, law, year, sections) in [
        ("under Section 54 of the Evidence Act, 2031, the burden", "प्रमाण ऐन", Some(2031), &["54"][..]),
        ("Evidence Act, 2031 Section 54", "प्रमाण ऐन", Some(2031), &["54"]),
        ("the Evidence Act, 2031 (1974), s. 25", "प्रमाण ऐन", Some(2031), &["25"]),
        (
            "National Civil (Code) Act, 2017, Sections 422, 423 and 425(2)",
            "मुलुकी देवानी संहिता",
            Some(2074),
            &["422", "423", "425"],
        ),
        ("Muluki Civil Code, 2074, Section 422", "मुलुकी देवानी संहिता", Some(2074), &["422"]),
        (
            "Sections 3A to 5 of the Banking Offence and Punishment Act",
            "बैङ्किङ्ग कसूर तथा सजाय ऐन",
            None,
            &["3क", "4", "5"],
        ),
        ("Companies Act, 2063", "कम्पनी ऐन", Some(2063), &[]),
        ("Labour Act 2048, Section 20", "श्रम ऐन", Some(2048), &["20"]),
    ] {
        let all = scanner.scan(text);
        let r = all.first().unwrap_or_else(|| panic!("nothing in {text}"));
        assert_eq!(
            (all.len(), r.law.as_str(), r.year, r.sections.iter().map(String::as_str).collect::<Vec<_>>()),
            (1, law, year, sections.to_vec()),
            "{text}"
        );
    }
    for text in [
        "The Evidence Act applies.",
        "an Act of 2031",
        "Section 54 of the contract",
        "Section 25 of the Indian Evidence Act, 1872",
        "Evidence Act, 1872, s. 25",
        "Section 9 of the Arbitration Act, 1996",
        "हाल बेलायतको Company Act, 2006 को दफा ९९४ मा",
    ] {
        assert!(scanner.scan(text).is_empty(), "{text}");
    }
}

#[test]
fn the_same_act_is_the_one_named_last() {
    let scanner = LawScanner::new([]);
    let read = |text: &str| {
        scanner.scan_draft(text).into_iter().map(|r| format!("{} {}", r.law, r.sections.join(","))).collect::<Vec<_>>()
    };
    assert_eq!(read("प्रमाण ऐन, २०३१ को दफा ५४ र सोही ऐनको दफा ३ र ४ बमोजिम"), ["प्रमाण ऐन 54", "प्रमाण ऐन 3,4"]);
    assert_eq!(
        read("प्रमाण ऐन, २०३१ को दफा ५४ र करार ऐन, २०५६ को दफा ८९ । सोही ऐनको दफा ८३ । उक्त ऐनको दफा ५ ।"),
        ["प्रमाण ऐन 54", "करार ऐन 89", "करार ऐन 83"]
    );
    assert_eq!(read("प्रमाण ऐन, २०३१ को दफा ५४ ।\n\nसोही ऐनको दफा ३ ।"), ["प्रमाण ऐन 54"]);
    assert_eq!(read("सोही ऐनको दफा ३ बमोजिम"), Vec::<String>::new());
}

#[test]
fn every_citation_keeps_its_own_year() {
    let read = |s: &str| precedents(s).iter().map(|p| (p.year.unwrap_or(0), p.number.unwrap_or(0))).collect::<Vec<_>>();
    assert_eq!(
        read("सर्वोच्च अदालतबाट ने.का.प. २०६५ (नि.नं. ७९१५), २०७० (नि.नं. ९०५४) र २०७१ (नि.नं. ९१५४) मा"),
        [(2065, 7915), (2070, 9054), (2071, 9154)]
    );
    assert_eq!(
        read("ने.का.प. २०६५, अङ्क १, नि.नं. ७९१५ मा र ऐ. २०७०, अङ्क ३, नि.नं. ९०५४ मा"),
        [(2065, 7915), (2070, 9054)]
    );
    assert_eq!(read("The Supreme Court in Decision No. 7915 (2065 BS) held"), [(2065, 7915)]);
    assert_eq!(read("ने.का.प. २0६5, नि.नं. 7९१५ मा"), [(2065, 7915)]);
    assert_eq!(read("ने.का.प. 2O65, नि.नं. 7915 मा"), [(2065, 7915)]);
    // the same law as before, not the same reporter
    assert_eq!(read("ने.का.प. २०६५, नि.नं. ७९१५ मा र ऐ. २०७४ को दफा १० मा"), [(2065, 7915)]);
}
