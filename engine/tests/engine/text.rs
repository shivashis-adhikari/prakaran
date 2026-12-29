use prakaran_engine::align::{Match, Op, locate};
use prakaran_engine::decision;
use prakaran_engine::format::short_party;
use prakaran_engine::laws::still_named;
use prakaran_engine::preeti::{from_unicode, looks_like, to_unicode};
use prakaran_engine::text::{fold, romanize, signs, skeleton, stem, terms, unit_slice, units};
use prakaran_engine::write::{field_of, judge_key};

#[test]
fn spellings_of_one_word() {
    for (a, b) in
        [("नजीर", "नजिर"), ("संबन्ध", "सम्बन्ध"), ("विरुद्ध", "विरूद्ध"), ("अन्तर्गत", "अंतर्गत"), ("वहस", "बहस"), ("पेश", "पेस")]
    {
        assert_eq!(fold(a), fold(b));
    }
    assert_ne!(fold("सम्मान"), fold("समान")); // respect is not equality
}

#[test]
fn case_endings() {
    for w in ["अदालतले", "अदालतको", "अदालतमा", "अदालतहरूबाट", "अदालतलाई"]
    {
        assert_eq!(stem(w), stem("अदालत"));
    }
    // these only look as if they had one
    for w in ["सीमा", "आमा"] {
        assert_eq!(stem(w), fold(w));
    }
}

#[test]
fn questions_lose_their_filler() {
    assert!(terms("विवाहित छोरीले अंश पाउने कि नपाउने?").contains(&stem("अंश")));
    assert!(terms("के यो हो").is_empty());
}

#[test]
fn romanised_words() {
    for (latin, nepali) in [
        ("jagga", "जग्गा"),
        ("khichola", "खिचोला"),
        ("kartavya", "कर्तव्य"),
        ("kartabya", "कर्तव्य"),
        ("najir", "नजिर"),
        ("utpreshan", "उत्प्रेषण"),
        ("ansha", "अंश"),
        ("bakaspatra", "बकसपत्र"),
        ("hadmyad", "हदम्याद"),
        ("nyaya", "न्याय"),
    ] {
        assert_eq!(skeleton(latin), skeleton(&romanize(nepali)), "{latin}");
    }
}

#[test]
fn preeti() {
    for (typed, text) in [
        ("g]kfn ;/sf/", "नेपाल सरकार"),
        ("sfg\"g", "कानून"),
        ("d'2f", "मुद्दा"),
        ("k|ltjfbL", "प्रतिवादी"),
        ("cbfntn]", "अदालतले"),
        ("ug{'kg]{", "गर्नुपर्ने"),
        ("wf/f !@", "धारा १२"),
        ("sfo{ljlw", "कार्यविधि"),
        ("km};nf", "फैसला"),
        ("lgj]bg", "निवेदन"),
        ("cfkm\"n]", "आफूले"),
        ("Joj:yf", "व्यवस्था"),
    ] {
        assert_eq!(to_unicode(typed), text);
    }
    for text in [
        "नेपाल सरकार",
        "प्रतिवादी",
        "गर्नुपर्ने",
        "मुलुकी देवानी संहिता, २०७४ को दफा ५",
        "फैसला",
        "कार्यविधि",
        "सर्वोच्च अदालत",
        "व्यक्ति",
        "क्रम",
        "निर्णय",
        "प्रमाण",
        "प्राणी",
        "गणना",
        "अन्वेषण",
    ] {
        let typed = from_unicode(text);
        assert!(!typed.contains(|c| ('ऀ'..='ॣ').contains(&c)), "{typed}");
        assert_eq!(to_unicode(&typed), text);
    }
    assert_eq!(to_unicode(&from_unicode("उप-सचिव \"नेपाल\": दफा ५")), "उप–सचिव “नेपाल”ः दफा ५");
    assert!(looks_like("g]kfn ;/sf/ jfbL / k|ltjfbL ePsf] d'2f sfg\"g tyf cbfnt"));
    assert!(!looks_like("The petitioner filed a writ before the court or the tribunal."));
}

#[test]
fn a_quotation_is_found_exactly_through_spelling_and_through_changed_words() {
    let judgment = "त्यस्तो ऐलानी जग्गाको दूषित दर्ता बदर गराउन हदम्याद बाधक हुन नसक्ने सम्बन्धमा समेत विवेचना भैसकेको छ ।";
    assert_eq!(locate("दूषित दर्ता बदर गराउन हदम्याद बाधक हुन नसक्ने", judgment).unwrap().kind, Match::Exact);
    assert_eq!(locate("दुषित दर्ता वदर गराउन हदम्याद बाधक हुन नसक्ने", judgment).unwrap().kind, Match::Spelling);
    let changed = locate("दूषित दर्ता बदर गराउन हदम्याद बाधक हुन सक्ने", judgment).unwrap();
    assert_eq!(changed.kind, Match::Changed);
    let other: Vec<_> = changed.diff.iter().filter(|d| d.op != Op::Same).map(|d| (d.op, d.text.trim())).collect();
    assert_eq!(other, [(Op::Added, "सक्ने"), (Op::Missing, "नसक्ने")]);
    assert!(locate("करारको परिपालना नगरेमा क्षतिपूर्ति दिनुपर्ने", judgment).is_none());
}

#[test]
fn what_a_party_is_called() {
    for (full, name) in [
        ("भक्तपुर जिल्ला वार्ड नं. १२ लाकोलाछे बस्ने नानीमाया सुवाल्नी", "नानीमाया सुवाल्नी"),
        ("हाल बानेश्वर डेरा गरी बस्ने वर्ष ५१ को गोपालप्रसाद गुरागाई", "गोपालप्रसाद गुरागाई"),
        ("रमाशंकर कोहारको जाहेरीले नेपाल सरकार", "नेपाल सरकार"),
        ("झापा जिल्ला, धरमपुर गा.वि.स. वडा नं. ५ बस्ने बमबहादुर बस्नेतसमेत", "बमबहादुर बस्नेतसमेत"),
    ] {
        assert_eq!(short_party(full), name);
    }
}

#[test]
fn parties_under_a_role_of_their_own() {
    let page = |versus: &str| {
        format!(
            "<h1 class=\"post-title\">निर्णय नं. ७३१० - अंश</h1><div id=\"faisala_detail\"><p>संयुक्त इजलास</p><p>मुद्दाः अंश ।</p>\
        <p>पुनरावेदक</p><p>वादीः जिल्ला बारा कलैया बस्ने रामप्रसाद साह</p><p>{versus}</p><p>प्रत्यर्थी</p><p>प्रतिवादीः ऐ.ऐ. बस्ने गीतादेवी साह</p>\
        <p>§ अंश नछुट्टिएको सम्पत्ति बन्डा गर्नुपर्ने ।</p><p>(प्र.नं. ३)</p><p>फैसला</p><p>न्या. राम थापा : तथ्य यस प्रकार छ ।</p></div>"
        )
    };
    for versus in ["विरुद्ध", "बिरुद्घ", "विरुद्द"] {
        let d = decision::parse(1, &page(versus));
        assert_eq!(
            (short_party(&d.petitioner).as_str(), short_party(&d.respondent).as_str()),
            ("रामप्रसाद साह", "गीतादेवी साह")
        );
    }
}

#[test]
fn case_numbers_and_judges_as_printed() {
    let page = |number: &str, judge: &str| {
        format!(
            "<h1 class=\"post-title\">निर्णय नं. ७३१० - अंश</h1><div id=\"faisala_detail\"><p>संयुक्त इजलास</p><p>{judge}</p><p>{number}</p><p>मुद्दाः अंश ।</p>\
        <p>पुनरावेदक वादीः बारा कलैया न.पं. वडा नं. ४ बस्ने रामप्रसाद साह</p><p>विरुद्ध</p><p>प्रत्यर्थी प्रतिवादीः गीतादेवी साह</p><p>फैसला</p><p>न्या. राम थापा : तथ्य यस प्रकार छ ।</p></div>"
        )
    };
    for (printed, read) in [
        ("सम्वत् २०४४ सालको रिट पुर्ण इजलास नम्बर ६५", "२०४४ सालको रिट पुर्ण इजलास नं. ६५"),
        ("सम्वत् २०४६ को रि.नं. १४३३", "२०४६ सालको रि. नं. १४३३"),
        ("संवत् २०६३ सालको रिट नं.–३४३८", "२०६३ सालको रिट नं. ३४३८"),
        ("सम्वत् २०४१ सालको रि.न. १८६१", "२०४१ सालको रि नं. १८६१"),
        ("दे.फु.नं. ६४", "दे.फु. नं. ६४"),
        ("०६८-CI–०१३२", "०६८-CI-०१३२"),
    ] {
        assert_eq!(decision::parse(1, &page(printed, "")).case_no, [read]);
    }
    for (printed, name) in [
        ("माननीय न्यायाधीश डा.आनन्दमोहन भट्टराई", "आनन्दमोहन भट्टराई"),
        ("माननीय न्यायाधीश । श्री मनोजकुमार शर्मा", "मनोजकुमार शर्मा"),
        ("माननीय न्यायाधीश श्रीकान्त पौडेल", "श्रीकान्त पौडेल"),
    ] {
        assert_eq!(decision::parse(1, &page("", printed)).judges, [name]);
    }
    assert_eq!(judge_key("डा. आनन्दमोहन भट्टराई"), judge_key("आनन्द मोहन भट्टराई"));
}

#[test]
fn kinds_of_case() {
    for (subject, number, field) in [
        ("करारबमोजिम रकम दिलाई पाऊँ", "०७०-CI-०६९०", "civil"),
        ("बन्दी–प्रत्यक्षीकरण", "", "writ"),
        ("रैकर लगत कट्टा", "", "civil"),
        ("आयकर", "०६४-CR-०५२९", "revenue"),
        ("सम्पत्ति शुद्धीकरण", "", "criminal"),
        ("भ्रष्टाचार", "२०५९ सालको रिट नं. २५८१", "writ"),
        ("जिउनी जग्गामा हक कायम", "", "civil"),
        ("बम विस्फोट", "", "criminal"),
        ("लेनदेन", "२०२३ सालको पहिलो रिभिजन नं. १", "civil"),
        ("बैंकिङ कसुर", "०७६-RB-०००१", "criminal"),
        ("नेपालको संविधानको धारा ८८(२) बमोजिम उत्प्रेषण", "", "writ"),
    ] {
        assert_eq!(field_of(subject, &[number.to_owned()]), field, "{subject}");
    }
}

/// Whether "संविधान" alone still means the one named a paragraph ago.
#[test]
fn an_old_constitution_is_forgotten() {
    let on = |y| Some(prakaran_engine::dates::Bs { y, m: 7, d: 1 });
    assert_eq!(still_named(Some(2019), on(2049)), Some(2019)); // the case began under it
    assert_eq!(still_named(Some(2019), on(2064)), None);
    assert_eq!(still_named(Some(2072), on(2080)), Some(2072));
}

/// The interface counts in UTF-16 units, the engine in bytes.
#[test]
fn offsets_for_the_interface() {
    let s = "क😀ख";
    assert_eq!(units(s, s.find('ख').unwrap()), 3);
    assert_eq!(unit_slice(s, 1, 3), "😀");
}

#[test]
fn misplaced_vowel_signs() {
    for (typed, meant) in [
        ("राष्टि्रय", "राष्ट्रिय"),
        ("धु्रव", "ध्रुव"),
        ("पू्र्ण", "पूर्ण"),
        ("समुदायकाे", "समुदायको"),
        ("संविधानकोे", "संविधानको"),
        ("पर्ने\u{25cc}े", "पर्ने"),
        ("आफंै", "आफैं"),
        ("मुद्दा ः अंश", "मुद्दा: अंश"),
        ("दुःख, प्रायः र कार्यान्वयन गर्नेः", "दुःख, प्रायः र कार्यान्वयन गर्नेः"),
    ] {
        assert_eq!(signs(typed), meant);
    }
}

#[test]
fn i_drawn_as_preeti_draws_it() {
    assert_eq!(signs("हकवालालार्इ"), "हकवालालाई");
}
