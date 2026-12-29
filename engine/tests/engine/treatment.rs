use prakaran_engine::cite::precedents;
use prakaran_engine::schema::Part;
use prakaran_engine::treatment::{Treatment, sentences, treatment};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    r#in: i64,
    before: String,
    cite: String,
    after: String,
    want: String,
}

/// Labelled by hand from reported judgments. `in` is the citing decision.
#[test]
fn labelled() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("treatment.json")).unwrap();
    let mut wrong = vec![];
    for c in cases {
        let text = format!("{}{}{}", c.before, c.cite, c.after);
        let (start, stop) = (c.before.len(), c.before.len() + c.cite.len());
        let later: Vec<_> = precedents(&text).iter().filter(|r| r.start >= stop).map(|r| (r.start, r.stop)).collect();
        let got = treatment(&text, start, stop, Part::Reasoning, &later).name();
        if got != c.want {
            wrong.push(format!("in {}: {got}, not {}: {}", c.r#in, c.want, c.after));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_a_party_argued_is_not_what_the_court_did() {
    let s = "ने.का.प. २०५२ नि.नं. ६०३२ मा प्रतिपादित सिद्धान्तसँग सहमत हुन नसकिने भन्ने पुनरावेदन जिकिर ।";
    assert_eq!(treatment(s, 0, s.find(" मा प्रतिपादित").unwrap(), Part::Facts, &[]), Treatment::Argued);
}

#[test]
fn a_date_does_not_end_a_sentence() {
    let s = "मिति २०७३।१।१२ मा फैसला भयो । सो फैसला उपर पुनरावेदन पर्यो ।";
    assert_eq!(
        sentences(s).into_iter().map(|(a, z)| s[a..z].trim()).collect::<Vec<_>>(),
        ["मिति २०७३।१।१२ मा फैसला भयो ।", "सो फैसला उपर पुनरावेदन पर्यो ।"]
    );
}

#[test]
fn overruled_by_case_number() {
    use prakaran_engine::treatment::overruled_cases;
    let cases = |s: &str| overruled_cases(s).into_iter().map(|c| c.1).collect::<Vec<_>>();
    // the number is in the sentence before
    assert_eq!(
        cases(
            "उक्त ०६८-CR-०९३१ को मुद्दामा प्रतिपादन भएको सिद्धान्तसँग सहमत हुन सकिएन । सो मुद्दामा प्रतिपादन भएको सिद्धान्तलाई अब कायम नरहने गरी निष्प्रभावी (Overrule) गरिएको छ ।"
        ),
        ["068CR0931"]
    );
    // this one did the overruling
    assert!(
        cases("उक्त मुद्दामा भएको निर्णयलाई ०७५-WF-०००४ को आदेशले अमान्य (Overrule) गरिसकेको हुँदा केही भनिरहन परेन ।").is_empty()
    );
    // rules that weren't struck down
    assert!(cases("२०४८ सालको रिट नं. २७३७ मा सिद्धान्त कायम भएकोले निजामती सेवा नियमावली, २०२१ लाई अमान्य घोषित गर्न मिल्ने नदेखिंदा रिट खारेज हुन्छ ।").is_empty());
}
