use std::sync::{Arc, Mutex};
use std::time::Duration;

use prakaran_engine::Problem;
use prakaran_engine::app::App;
use prakaran_engine::decision::Para;
use prakaran_engine::library::{Filters, Library};
use prakaran_engine::limits;
use prakaran_engine::schema::Part;
use prakaran_engine::treatment::Treatment;
use prakaran_engine::update::update;
use prakaran_engine::write::{Writer, judge_key};
use serde_json::{Value, json};

use crate::fixture::{LIB, build, decisions, folder, law};

fn found(q: &str) -> Vec<Option<i64>> {
    LIB.search(q, &Filters::default(), 0, 10).hits.iter().map(|h| h.card.number).collect()
}

#[test]
fn search() {
    for (q, first) in [("चेक अनादर", 8500), ("hadmyad", 7001), ("क्षतिपूर्ती", 9000), ("नि.नं. ७५००", 7500)]
    {
        assert_eq!(found(q).first(), Some(&Some(first)), "{q}");
    }
    assert!(found("अन्तरिक्ष यान").is_empty());
    for q in [
        "7500",
        "NKP 2062 no 7500",
        "NKP 2062 No. 7500",
        "ने.का.प. २०६२, नि.नं. ७५००",
        "ni.na. 7500",
        "decision no. 7500",
    ] {
        assert_eq!(LIB.direct(q), [2], "{q}");
    }
}

#[test]
fn how_later_benches_treated_it() {
    let by = |id| LIB.cited_by(id).iter().map(|c| (c.card.number, c.treatment)).collect::<Vec<_>>();
    assert_eq!(by(2), [(Some(8000), Treatment::Overruled)]);
    assert_eq!(by(1), [(Some(8500), Treatment::Distinguished), (Some(8000), Treatment::Cited)]);
}

#[test]
fn an_update_adds_what_is_new() {
    let from = build();
    let to = folder().join("library.db");
    let page = |n: i64| {
        format!(
            "<div id=\"faisala_detail \"><p>निर्णय नं. {n} - चेक अनादर</p><p>भाग: ६३ साल: २०७८ महिना: साउन अंक: ४</p><p>सर्वोच्च अदालत, संयुक्त इजलास</p><p>पुनरावेदक वादी : हरिमान राई</p><p>विरुद्ध</p><p>प्रत्यर्थी प्रतिवादी : सीता तामाङ</p>\
        <p>फैसला</p><p>१. बैङ्कमा रकम नभई चेक काटेको देखिन्छ ।</p><p>२. चेक अनादरको कसूरमा थाहा पाएको मितिले एक वर्षभित्र जाहेरी दिनुपर्छ ।</p><p>३. तसर्थ फैसला सदर हुने ठहर्छ ।</p></div>"
        )
    };
    let added =
        update(&from, 6, &to, Duration::ZERO, |id| Ok::<_, ()>((id == 9).then(|| page(10_700))), |_| ()).unwrap();
    assert_eq!(added, 1);
    let lib = Library::open(&to).unwrap();
    assert_eq!((lib.len(), lib.last_id()), (LIB.len() + 1, 9));
    assert_eq!(lib.search("चेक काटेको", &Filters::default(), 0, 5).hits.len(), 2);

    let nothing = folder().join("library.db");
    assert_eq!(update(&from, 6, &nothing, Duration::ZERO, |_| Ok::<_, ()>(None), |_| ()), Ok(0));
    assert_eq!(update(&from, 6, &nothing, Duration::ZERO, |_| Err(()), |_| ()), Err(Problem("network")));
    assert!(!nothing.exists());
}

#[test]
fn limitation_periods() {
    let path = folder().join("library.db");
    let mut w = Writer::create(&path).unwrap();
    w.add_laws(vec![law(
        "जग्गा ऐन",
        2050,
        &[
            ("1", "हदम्याद", "(क) अंशबण्डा नभएकोमा जहिलेसुकै,\n(ख) बण्डामा चित्त नबुझेमा बण्डा भएको मितिले तीन महिनाभित्र ।"),
            ("2", "हदम्याद", "बदर गर्न सकिने करारको हकमा एक वर्ष र अन्य करारको हकमा दुई वर्षभित्र नालिस गर्न सक्नेछ ।"),
            ("3", "हदम्याद", "त्यस्तो कसूर भएको मितिले छ महिनापछि उजुर लाग्ने छैन ।"),
            ("4", "पुनरावेदन", "निर्णय थाहा पाएको मितिले पैँतिस दिनभित्र पुनरावेदन गर्न सकिनेछ ।"),
            ("5", "भिन्न हुने", "अंशियारहरू जहिलेसुकै भिन्न हुन सक्नेछन् । मुद्दा चलाउन कुनै हदम्याद लाग्ने छैन ।"),
            ("6", "नवीकरण", "अनुमतिपत्र तीन वर्षपछि नवीकरण गर्न निवेदन दिन सकिनेछ ।"),
            ("7", "पुनरावेदन", "सरकार वादी मुद्दामा सत्तरी दिन र अन्य मुद्दामा तीस दिनभित्र पुनरावेदन गर्न सक्नेछ ।"),
            ("8", "दाबी", "सम्पत्ति हराएको मितिले एक सय असी दिनभित्र दाबी गर्न सक्नेछ ।"),
            ("9", "किनारा", "पुनरावेदन परेको मितिले नब्बे दिनभित्र किनारा गर्नु पर्नेछ ।"),
        ],
    )])
    .unwrap();
    for d in decisions() {
        w.add_decision(d).unwrap();
    }
    w.finish().unwrap();
    let lib = Library::open(&path).unwrap();
    let read: Vec<_> = limits::all(&lib).iter().map(|l| (l.no.as_str(), l.amount, l.unit)).collect();
    assert_eq!(
        read,
        [
            ("1", 0, "any"),
            ("1", 3, "month"),
            ("2", 1, "year"),
            ("2", 2, "year"),
            ("3", 6, "month"),
            ("4", 35, "day"),
            ("5", 0, "any"),
            ("7", 70, "day"),
            ("7", 30, "day"),
            ("8", 180, "day")
        ]
    );
}

/// The calls the interface makes, from a question to a Word file.
#[test]
fn a_days_work() {
    let steps: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = steps.clone();
    let dir = folder();
    let app = App::new(build(), &dir, Box::new(move |_, v| heard.lock().unwrap().push(v))).unwrap();
    let call = |method: &str, args: Value| {
        app.call(method, args.as_array().unwrap().clone()).unwrap_or_else(|p| panic!("{method}: {p:?}"))
    };

    call("stop", json!([])); // nothing running, and the next question still works
    let matter = call("addMatter", json!(["बज्राचार्य"]));
    let asked = call("ask", json!(["दूषित दर्ता बदर गर्न हदम्याद लाग्छ?", null, matter]));
    assert_eq!(steps.lock().unwrap()[0], json!({ "step": "search" }));
    assert_eq!(call("threads", json!([]))[0]["matter"], matter);
    assert_eq!(
        call("thread", json!([asked["thread"]]))[0]["answer"]["excerpts"][0]["card"]["id"].as_i64().map(|n| n > 0),
        Some(true)
    );

    let keep = json!({ "matter": matter, "kind": "decision", "ref": 3, "place": "5", "text": "दूषित दर्ता बदर गर्न हदम्याद बाधक हुँदैन ।", "note": "" });
    assert_eq!(call("save", json!([keep])), call("save", json!([keep])));
    assert_eq!(call("saved", json!([matter]))[0]["card"]["number"], 8000);

    let draft = call("checkText", json!(["ने.का.प. २०६२, नि.नं. ७५०० मा यस्तै छ ।", null]));
    call("moveDraft", json!([draft, matter]));
    call("recheck", json!([draft]));
    assert_eq!(call("drafts", json!([]))[0]["matter"], matter);
    assert_eq!(call("draft", json!([draft]))["report"]["counts"]["bad"], 1);

    for (method, args) in [
        ("saveMatter", json!([dir.join("a.docx"), matter])),
        ("saveAnswer", json!([dir.join("b.docx"), asked["message"]])),
        ("saveReport", json!([dir.join("c.docx"), draft, [["बदर भइसकेको"]]])),
    ] {
        call(method, args);
    }
    let report = prakaran_engine::files::read_document(&dir.join("c.docx")).unwrap().text;
    assert!(report.contains("बदर भइसकेको") && report.contains("अमान्य घोषित"), "{report}");

    call("deleteMatter", json!([matter]));
    assert_eq!(call("threads", json!([]))[0]["matter"], Value::Null);
    assert_eq!(app.call("nothing", vec![]), Err(Problem("other")));
}

#[test]
fn the_bench_that_overruled_a_case_is_found_from_it() {
    assert_eq!(LIB.overruling(&[2]), [(3, Part::Reasoning, 2)]);
    assert!(LIB.overruling(&[1]).is_empty() && LIB.overruling(&[]).is_empty());
}

#[test]
fn a_judgment_with_every_word_in_one_paragraph_is_a_result_however_long_it_is() {
    let path = folder().join("library.db");
    let mut w = Writer::create(&path).unwrap();
    let mut all = decisions();
    let long = format!("सुकुम्बासी {} लालपुर्जा आयोग", "अन्य बेहोरा खुलाइएको ".repeat(900));
    for (id, text) in [(50, "सुकुम्बासी आयोग लालपुर्जा ".repeat(4)), (51, long)]
    {
        let mut d = all[0].clone();
        (d.id, d.number, d.headnotes) = (id, Some(9000 + id), vec![]);
        if id == 50 {
            d.headnotes = vec![(text.clone(), None)];
        }
        d.paras = vec![Para { n: Some(1), part: Part::Reasoning, text }];
        all.push(d);
    }
    for d in all {
        w.add_decision(d).unwrap();
    }
    w.finish().unwrap();
    let hits = Library::open(&path).unwrap().search("सुकुम्बासी आयोग लालपुर्जा", &Filters::default(), 0, 10).hits;
    assert_eq!(hits.iter().map(|h| h.card.id).collect::<Vec<_>>(), [50, 51]);
    assert!(hits[1].score < hits[0].score * 0.16, "too close to test the cutoff: {} {}", hits[0].score, hits[1].score);
}

#[test]
fn a_judge_spelt_two_ways_is_one_judge() {
    for (a, b) in
        [("मीरा खडका", "मीरा खड्का"), ("धनेन्द्रबहादुर सिंह", "धनेन्द्र्रबहादुर सिह"), ("डा. आनन्दमोहन भट्टराई", "आनन्द मोहन भट्टराई")]
    {
        assert_eq!(judge_key(a), judge_key(b));
    }
    assert_ne!(judge_key("हरिप्रसाद शर्मा"), judge_key("हरिप्रसाद सिंह"));
}

#[test]
fn an_english_act_without_its_year_is_somebody_elses() {
    let sections: Vec<String> = LIB.applies(6).into_iter().map(|r| r.3).collect();
    assert_eq!(sections, ["84"]);
}
