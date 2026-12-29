use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use prakaran_engine::Problem;
use prakaran_engine::model::Model;
use prakaran_engine::research::{Answer, Line, Stance, Statute, Why, covered, named, repeats, research, split, verify};

use crate::fixture::LIB;

const QUESTION: &str = "दूषित दर्ता बदर गर्न हदम्याद लाग्छ?";

/// A model whose answers are written here.
struct Fake<F>(F);
impl<F: Fn(&str, &str) -> Result<&'static str, Problem> + Sync> Model for Fake<F> {
    fn name(&self) -> &str {
        "fake"
    }
    fn parallel(&self) -> usize {
        2
    }
    fn ask(&self, system: &str, prompt: &str, _: u32, _: &AtomicBool) -> Result<String, Problem> {
        (self.0)(system, prompt).map(str::to_owned)
    }
}
fn run(model: impl Fn(&str, &str) -> Result<&'static str, Problem> + Sync) -> Answer {
    research(&LIB, QUESTION, Some(&Fake(model)), &|_| (), &[], &AtomicBool::new(false)).unwrap()
}
fn without(question: &str, before: &[String]) -> Answer {
    research(&LIB, question, None, &|_| (), before, &AtomicBool::new(false)).unwrap()
}

fn sorting(s: &str) -> bool {
    s.starts_with("You sort")
}
fn writing(s: &str) -> bool {
    s.starts_with("You are a careful")
}
fn checking(s: &str) -> bool {
    s.starts_with("You check")
}
fn comparing(s: &str) -> bool {
    s.starts_with("You compare")
}

#[test]
fn works_with_no_model() {
    let a = without(QUESTION, &[]);
    assert_eq!(a.excerpts.iter().find(|e| e.card.number == Some(8000)).unwrap().pin, Some(5));
    assert!(a.lines.is_empty() && a.model.is_none());
    let over = a.conflicts.iter().find(|c| c.kind == "overruled").unwrap();
    assert_eq!(a.excerpts[over.a - 1].card.number, Some(7500));
    assert_eq!(over.by.as_ref().unwrap().card.number, Some(8000));
}

#[test]
fn opposite_judgments_conflict_only_if_they_cannot_both_be_right() {
    // whichever way round the choices come, "opposite" means the same; "1" whatever the choices are doesn't
    let opposed = |opposite: bool| {
        let a = run(|s, p| {
            Ok(if sorting(s) {
                let passage = p.split("Passage:").nth(1).unwrap();
                if passage.contains("नाघेपछि") || passage.contains("मिल्दैन") {
                    "NO 1"
                } else {
                    "YES 1"
                }
            } else if comparing(s) {
                if (p.contains("1 = on the same facts")) == opposite { "1" } else { "3" }
            } else {
                ""
            })
        });
        a.conflicts.into_iter().find(|c| c.kind == "opposed")
    };
    assert_eq!(opposed(true).unwrap().b.len(), 2);
    assert!(opposed(false).is_none());
}

#[test]
fn excerpts_are_the_judgments_words_whatever_the_model_says() {
    for e in run(|s, _| {
        Ok(if sorting(s) {
            "YES 1 — “म आफैँले बनाएको वाक्य”"
        } else {
            "बकवास"
        })
    })
    .excerpts
    {
        assert!(LIB.passage(e.card.id, e.slot, e.idx).unwrap().1.contains(&e.text));
    }
}

#[test]
fn invented_citations_numbers_and_quotations_are_struck() {
    let a = run(|s, _| {
        Ok(if sorting(s) {
            "YES 1"
        } else if !writing(s) {
            ""
        } else {
            "हदम्याद लाग्दैन ।\nने.का.प. २०८०, नि.नं. ११९९९ मा दर्ता बदर हदम्याद नलाग्ने भनिएको छ । [1]\nदूषित दर्ता बदर गर्न ४५ दिनको हदम्याद लाग्छ । [1]\n\
        “हदम्याद कहिल्यै लाग्दैन भन्ने सिद्धान्त” दर्ता बदरमा छ । [1]\nबालबालिकाको हेरचाह आमाले गर्नुपर्छ । [1]\nदर्ता बदर हदम्याद । [77]\n\
        दूषित दर्ता बदर गर्न हदम्याद नलाग्ने कुरा हर्कबहादुर विरुद्ध मनमाया मा भनिएको छ । [1]"
        })
    });
    assert!(a.lines.is_empty());
    assert_eq!(
        a.struck.iter().map(|l| l.why).collect::<Vec<_>>(),
        [Why::Uncited, Why::Number, Why::Number, Why::Quote, Why::OffTopic, Why::Uncited, Why::Citation]
    );
}

#[test]
fn a_model_that_always_gives_the_same_answer_cannot_vouch_for_itself() {
    let told = |check: fn(&str) -> &'static str| {
        run(move |s, p| {
            Ok(if sorting(s) {
                "YES 1"
            } else if checking(s) {
                check(p)
            } else if writing(s) {
                "दूषित दर्ता बदर गर्न हदम्याद बाधक हुँदैन । [1]"
            } else {
                ""
            })
        })
    };
    for always in [|_: &str| "1", |_: &str| "2", |_: &str| "3"] {
        let a = told(always);
        assert!(a.lines.is_empty());
        assert_eq!(a.struck[0].why, Why::Unsupported);
    }
    // but one that wavers between the first two readings is asked a third time
    assert_eq!(told(|p| if p.contains("\n2 = the source says all") { "2" } else { "1" }).lines.len(), 1);
}

#[test]
fn a_model_that_changes_its_mind_is_not_believed() {
    thread_local!(static ASKED: Cell<usize> = const { Cell::new(0) }); // both readings of a passage are on one thread
    let a = run(|s, _| {
        Ok(if !sorting(s) {
            ""
        } else if ASKED.replace(ASKED.get() + 1).is_multiple_of(2) {
            "YES 1"
        } else {
            "NO 1"
        })
    });
    assert!(a.model.unwrap().flipped > 0);
    assert!(a.excerpts.iter().all(|e| e.stance == Stance::Rule));
}

#[test]
fn a_sentence_lifted_from_a_section_says_which_law_it_means() {
    let x = Statute {
        n: 101,
        law: 1,
        title: "मुलुकी देवानी संहिता".into(),
        year: Some(2074),
        chapter: "परिच्छेद–१० अंशबण्डा सम्बन्धी व्यवस्था".into(),
        no: "235".into(),
        heading: "हदम्याद".into(),
        text: String::new(),
        repealed: None,
    };
    let said = |s: &str, cites: &[usize]| named(line(s, cites), std::slice::from_ref(&x)).text;
    assert_eq!(
        said("यस परिच्छेद बमोजिम छ महिना, यस दफामा र यस संहितामा ।", &[101]),
        "अंशबण्डा सम्बन्धी व्यवस्था बमोजिम छ महिना, दफा २३५मा र मुलुकी देवानी संहितामा ।"
    );
    assert_eq!(said("यस परिच्छेद बमोजिम ।", &[1]), "यस परिच्छेद बमोजिम ।");
}

#[test]
fn a_repeated_sentence() {
    let a = "अंश मुद्दाको हदम्याद लाग्दैन, तर बण्डापत्र भएकोमा छ महिनाभित्र नालिस गर्नुपर्छ ।";
    assert!(repeats(&LIB, a, "अंश मुद्दाको हदम्याद लाग्दैन ।"));
    assert!(!repeats(&LIB, "करार मुद्दाको हदम्याद २ वर्ष हो ।", "करार मुद्दाको हदम्याद ३ वर्ष हो ।"));
    assert!(!repeats(&LIB, a, "छोरी अंशियार मानिन्छिन् ।"));
    assert!(repeats(
        &LIB,
        "थाहा पाएको मितिले ३५ दिनभित्र फिरादपत्र दिनुपर्छ ।",
        "थाहा पाएको मितिले पैँतीस दिनभित्र फिरादपत्र दिनुपर्छ ।"
    ));
    let rest = format!("{a} छोरी अंशियार मानिन्छिन् ।");
    assert!(covered(&LIB, "छोरी अंशियार मानिन्छिन्, र अंश मुद्दाको हदम्याद लाग्दैन ।", &rest));
    assert!(!covered(&LIB, "अंश मुद्दाको हदम्याद लाग्दैन, तर बण्डापत्र भएकोमा १ वर्षभित्र नालिस गर्नुपर्छ ।", &rest));
}

#[test]
fn a_model_that_fails_leaves_the_search_results() {
    let a = run(|_, _| Err(Problem("busy")));
    assert_eq!(a.model.unwrap().problem.as_deref(), Some("busy"));
    assert!(a.excerpts.len() > 2);
}

#[test]
fn stopping() {
    let stopped = research(&LIB, QUESTION, None, &|_| (), &[], &AtomicBool::new(true));
    assert_eq!(stopped.unwrap_err(), Problem("stopped"));
}

#[test]
fn a_short_follow_up_is_read_with_the_question_before_it() {
    assert!(without("र चेकमा?", &[QUESTION.to_owned()]).asked.contains("दूषित दर्ता"));
}

fn line(text: &str, cites: &[usize]) -> Line {
    Line { text: text.into(), cites: cites.to_vec(), old: false }
}

#[test]
fn sentences_are_split_at_their_numbers() {
    assert_eq!(
        split("- हो, मिल्छ । [1][२] तर म्याद लाग्छ [3]।\n**2.** No basis here."),
        [line("हो, मिल्छ ।", &[1, 2]), line("तर म्याद लाग्छ ।", &[3]), line("No basis here.", &[])]
    );
    assert_eq!(
        split("दफा २३५ [101] बमोजिम छ महिनाभित्र नालिस गर्नुपर्छ [1]।\nस्रोत [2]"),
        [line("दफा २३५ बमोजिम छ महिनाभित्र नालिस गर्नुपर्छ ।", &[101, 1]), line("स्रोत ।", &[2])]
    );
}

#[test]
fn a_number_in_words_covers_the_same_number_in_figures() {
    let sources = HashMap::from([(1, "थाहा पाएको मितिले एक वर्षभित्र उजुर गर्नु पर्नेछ ।".to_owned())]);
    assert_eq!(verify(&LIB, "", &line("उजुर १ वर्षभित्र गर्नु पर्छ ।", &[1]), &sources), None);
    assert_eq!(verify(&LIB, "", &line("A complaint must be filed within 2 years.", &[1]), &sources), Some(Why::Number));
    // "छ" is six only before something countable
    let sources = HashMap::from([(1, "एक लाख पचास हजार रुपैयाँ जरिवाना हुने व्यवस्था छ ।".to_owned())]);
    assert_eq!(verify(&LIB, "", &line("The fine is Rs 1,50,000.", &[1]), &sources), None);
    assert_eq!(verify(&LIB, "", &line("The fine is Rs 50,000.", &[1]), &sources), Some(Why::Number));
    assert_eq!(verify(&LIB, "", &line("The term is 6 months.", &[1]), &sources), Some(Why::Number));
    assert_eq!(verify(&LIB, "Is it 6 months?", &line("The term is not 6 months.", &[1]), &sources), None);
    assert_eq!(verify(&LIB, "छ महिना हो?", &line("The term is not 6 months.", &[1]), &sources), None);
    let sources =
        HashMap::from([(1, "एक लाखदेखि एक लाख पचास हजार रुपैयाँसम्म जरिबाना र दशदेखि पन्ध्र वर्षसम्म कैद हुनेछ ।".to_owned())]);
    let fine = |s: &str| verify(&LIB, "", &line(s, &[1]), &sources);
    assert_eq!(fine("१० देखि १५ वर्षसम्म कैद र १ लाखदेखि १ लाख ५० हजार रुपैयाँसम्म जरिबाना हुनेछ ।"), None);
    assert_eq!(fine("१०–१५ वर्ष कैद र १–१.५ लाख जरिबाना हुनेछ ।"), None);
    assert_eq!(fine("The fine is Rs 1 to 1.5 lakh."), None);
    // and one written in words is checked like one in figures
    assert_eq!(fine("दशदेखि पन्ध्र वर्ष कैद र एक लाख पचास हजार जरिबाना हुनेछ ।"), None);
    assert_eq!(fine("दशदेखि बीस वर्ष कैद हुनेछ ।"), Some(Why::Number));
    assert_eq!(fine("The term is ten to fifteen years."), None);
    assert_eq!(fine("The term is twelve years."), Some(Why::Number));
    assert_eq!(fine("१–२.५ लाख जरिबाना हुनेछ ।"), Some(Why::Number));
    assert_eq!(fine("२ लाख ५० हजार रुपैयाँ जरिबाना हुनेछ ।"), Some(Why::Number));
    assert_eq!(fine("५० हजार रुपैयाँ जरिबाना हुनेछ ।"), Some(Why::Number));
}

#[test]
fn numbers_are_known_in_every_spelling_the_laws_use() {
    for (law, said) in [
        ("अठ्ठाईस हप्तासम्मको गर्भ", "allowed up to 28 weeks."),
        ("अट्ठाइस हप्तासम्मको गर्भ", "२८ हप्तासम्म पाइन्छ ।"),
        ("अठ्चालीस घण्टाभित्र", "within 48 hours."),
        ("पैंसठ्ठी वर्ष उमेर", "६५ वर्ष पुगेपछि"),
        ("छैसठ्ठी वर्ष", "66 years"),
        ("एक्कार्इस दिनभित्र", "एक्काइस दिनभित्र"),
        ("कम्तीमा छ हप्तासम्म", "at least 6 weeks"),
        ("छ सय रुपैयाँ र छ प्रतिशत", "6 per cent"),
        ("वाह्र वर्ष", "12 years"),
        ("चौवन्न दिन", "५४ दिन"),
    ] {
        let sources = HashMap::from([(1, law.to_owned())]);
        assert_ne!(verify(&LIB, "", &line(said, &[1]), &sources), Some(Why::Number), "{law}");
        assert_eq!(
            verify(
                &LIB,
                "",
                &line(
                    &said
                        .replace("28", "18")
                        .replace("२८", "१८")
                        .replace("48", "24")
                        .replace("६५", "६०")
                        .replace("66", "60")
                        .replace("एक्काइस", "एकतीस")
                        .replace("least 6", "least 8")
                        .replace("6 per", "8 per")
                        .replace("12", "13")
                        .replace("५४", "५५"),
                    &[1]
                ),
                &sources
            ),
            Some(Why::Number),
            "{law}"
        );
    }
}

/// The number a list of choices gives to this one, whichever way round the list is.
fn number(prompt: &str, choice: &str) -> &'static str {
    ["1", "2", "3"]
        .into_iter()
        .find(|n| prompt.contains(&format!("\n{n} = {choice}")))
        .unwrap_or_else(|| panic!("no {choice} in {prompt}"))
}

const DAMAGES: &str = "करार उल्लङ्घन भएमा क्षतिपूर्तिको नालिस कति समयभित्र गर्नुपर्छ?";

/// Asks about damages for breach. `today` is how the judgment's sentence stands to the sections, `off` what the proofreader accuses.
fn on_damages(written: &'static str, today: &'static str, off: &'static str, alone: &'static str) -> Answer {
    let model = Fake(move |s: &str, p: &str| {
        Ok(match s {
            _ if sorting(s) => "RULE 1",
            _ if s.starts_with("You pick") => {
                if p.contains("Reply with 3 to 12") {
                    "A83 A89"
                } else {
                    "1 2 3"
                }
            }
            _ if checking(s) => number(p, "the source says all of it"),
            _ if s.starts_with("You proofread") => off,
            _ if s.starts_with("You read answers") => "YES",
            _ if s.starts_with("You match") => "102",
            _ if s.starts_with("You edit") => number(p, if alone == "it helps" { "yes" } else { "no: it is about" }),
            _ if s.starts_with("You look for gaps") => {
                if p.contains("Provision:\n") && p.contains("दुई वर्ष") && !p.contains("so far:\nकरार उल्लङ्घन भएको")
                {
                    "करार उल्लङ्घन भएको मितिले दुई वर्षभित्र नालिस गर्नु पर्छ ।"
                } else {
                    "NONE"
                }
            }
            _ if writing(s) => written,
            _ if s.starts_with("You read statutes") => match p {
                _ if p.contains("Reply with one line") => "RULE 1",
                _ if p.contains("What do these provisions say") => {
                    if p.contains("Statement: पनि") {
                        "2"
                    } else {
                        "1"
                    }
                } // "the same", "something different"
                _ if p.contains("stand to these provisions?") => number(p, today),
                _ => number(p, alone),
            },
            _ => "",
        })
    });
    research(&LIB, DAMAGES, Some(&model), &|_| (), &[], &AtomicBool::new(false)).unwrap()
}

#[test]
fn a_judgment_the_law_has_overtaken_is_struck_and_one_that_adds_to_it_is_kept() {
    let said = "करारको म्याद नाघेपछि पनि क्षतिपूर्ति दाबी गर्न मिल्छ । [1]";
    let a = on_damages(said, "the statement is wrong today", "0", "it helps");
    assert!(a.statutes.iter().any(|x| x.no == "89"));
    assert_eq!((a.lines.len(), a.struck[0].why), (0, Why::Overtaken));
    let a = on_damages(said, "the statement can stand beside them", "0", "it helps");
    assert_eq!((a.lines.len(), a.struck.len()), (1, 0));
}

#[test]
fn a_sentence_the_proofreader_accuses_is_looked_at_again_alone() {
    let said =
        "करार उल्लङ्घन भएको मितिले दुई वर्षभित्र नालिस गर्नु पर्छ । [101]\nकरार उल्लङ्घनबाट मर्का पर्ने पक्षले क्षतिपूर्ति पाउँछ । [102]";
    let sections = |a: &Answer| a.statutes.iter().map(|x| x.no.clone()).collect::<Vec<_>>();
    let a = on_damages(said, "they say the same", "2", "it helps");
    assert_eq!((sections(&a), a.lines.len()), (vec!["89".to_owned(), "83".to_owned()], 2));
    let a = on_damages(said, "they say the same", "2", "it is about something");
    assert_eq!((a.lines.len(), a.struck[0].why), (1, Why::OffTopic));
}

#[test]
fn a_time_limit_comes_with_the_sections_it_covers() {
    let seen = std::sync::Mutex::new(String::new());
    let model = Fake(|s: &str, p: &str| {
        Ok(match s {
            _ if sorting(s) => "RULE 1",
            _ if s.starts_with("You pick") => {
                if p.contains("Reply with 3 to 12") {
                    "A89"
                } else {
                    "1"
                }
            }
            _ if s.starts_with("You read statutes") => "RULE 1",
            _ if writing(s) => {
                *seen.lock().unwrap() = p.to_owned();
                "NONE"
            }
            _ => "",
        })
    });
    research(&LIB, DAMAGES, Some(&model), &|_| (), &[], &AtomicBool::new(false)).unwrap();
    let seen = seen.into_inner().unwrap();
    assert!(seen.contains("(दफा 83: क्षतिपूर्ति करार उल्लङ्घन भएमा मर्का पर्ने पक्षले क्षतिपूर्ति पाउनेछ ।)"), "{seen}");
}

#[test]
fn a_section_is_followed_to_the_act_it_names() {
    let model = Fake(|s: &str, p: &str| {
        Ok(match s {
            _ if sorting(s) => "NONE",
            _ if s.starts_with("You pick") && p.contains("Reply with 3 to 12") => "A5",
            _ if s.starts_with("You pick") => {
                ["1", "2", "3", "4", "5", "6"].into_iter().find(|n| p.contains(&format!("({n}) कर ऐन"))).unwrap_or("0")
            }
            _ if s.starts_with("You read statutes") => {
                if p.contains("पुनरावेदन दिन") || p.contains("पैंतीस") {
                    "RULE 1"
                } else {
                    "NONE"
                }
            }
            _ => "",
        })
    });
    let a = research(
        &LIB,
        "कर निर्धारणमा चित्त नबुझे पुनरावेदन कहिलेसम्म दिने?",
        Some(&model),
        &|_| (),
        &[],
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(
        a.statutes.iter().map(|x| (&*x.title, &*x.no)).collect::<Vec<_>>(),
        [("कर ऐन", "5"), ("कर न्यायाधिकरण ऐन", "9")]
    );
}

#[test]
fn a_question_in_roman_letters_gets_the_time_limit_of_the_chapter() {
    // the heading "हदम्याद" is passed over by the model, and nothing in the question itself is Nepali
    let model = Fake(|s: &str, p: &str| {
        Ok(match s {
            _ if sorting(s) => "NONE",
            _ if s.starts_with("You help search") => "चेक अनादर कति दिनभित्र",
            _ if s.starts_with("You pick") && p.contains("Reply with 3 to 12") => "A3",
            _ if s.starts_with("You pick") => ["1", "2", "3", "4", "5", "6"]
                .into_iter()
                .find(|n| p.contains(&format!("({n}) बैङ्किङ्ग कसूर ऐन")))
                .unwrap_or("0"),
            _ if s.starts_with("You read statutes") => {
                if p.contains("एक वर्षभित्र") {
                    "RULE 1"
                } else {
                    "NONE"
                }
            }
            _ => "",
        })
    });
    let a = research(&LIB, "check bounce bhayo, kati din bhitra?", Some(&model), &|_| (), &[], &AtomicBool::new(false))
        .unwrap();
    assert_eq!(a.statutes.iter().map(|x| &*x.no).collect::<Vec<_>>(), ["17"]);
}

#[test]
fn what_the_sources_lack_is_no_finding() {
    let sources = HashMap::from([(1, "मुलुकी अपराध संहिता, दफा 224: यौन दुर्व्यवहार गर्नेलाई तीन वर्षसम्म कैद हुनेछ ।".to_owned())]);
    let said = |s: &str| verify(&LIB, "", &line(s, &[1]), &sources);
    assert_eq!(said("The sources contain no separate punishment for the workplace."), Some(Why::Unsupported));
    assert_eq!(said("Sexual misconduct is punished with up to three years in prison."), None);
}

#[test]
fn a_scale_of_figures_is_on_the_subject() {
    let sources = HashMap::from([(1, "भ्रष्टाचार निवारण ऐन, दफा 3\n(क) पचास हजार रुपैयाँसम्म - एक महिनादेखि छ महिनासम्म कैद\n(ख) पचास हजार रुपैयाँभन्दा बढी एक लाख रुपैयाँसम्म - छ महिनादेखि एक वर्षसम्म कैद\n(ग) एक लाख रुपैयाँभन्दा बढी पाँच लाख रुपैयाँसम्म - एक वर्षदेखि दुई वर्षसम्म कैद\n(घ) पाँच लाख रुपैयाँभन्दा बढी पच्चीस लाख रुपैयाँसम्म - दुई वर्षदेखि चार वर्षसम्म कैद".to_owned())]);
    let said = "रकम रु. ५० हजारसम्म भए १ महिनादेखि ६ महिना, ५० हजारभन्दा बढीदेखि १ लाखसम्म ६ महिनादेखि १ वर्ष, १ लाखभन्दा बढीदेखि ५ लाखसम्म १ देखि २ वर्ष, ५ लाखभन्दा बढीदेखि २५ लाखसम्म २ देखि ४ वर्षसम्म कैद हुन्छ ।";
    assert_eq!(verify(&LIB, "", &line(said, &[1]), &sources), None);
    assert_eq!(verify(&LIB, "", &line(&said.replace("४ वर्ष", "८ वर्ष"), &[1]), &sources), Some(Why::Number));
}

#[test]
fn an_act_is_found_by_its_title() {
    let model = Fake(|s: &str, p: &str| {
        Ok(match s {
            _ if sorting(s) => "NONE",
            _ if s.starts_with("You help search") => "बैङ्किङ्ग कसूर सजाय",
            _ if s.starts_with("You pick") && p.contains("Reply with 3 to 12") => "A3",
            _ if s.starts_with("You pick") => ["1", "2", "3", "4", "5", "6"]
                .into_iter()
                .find(|n| p.contains(&format!("({n}) बैङ्किङ्ग कसूर ऐन")))
                .unwrap_or("0"),
            _ if s.starts_with("You read statutes") => {
                if p.contains("चेक काट्न") {
                    "RULE 1"
                } else {
                    "NONE"
                }
            }
            _ => "",
        })
    });
    let a = research(&LIB, "penalty for bouncing", Some(&model), &|_| (), &[], &AtomicBool::new(false)).unwrap();
    assert_eq!(a.statutes.iter().map(|x| &*x.no).collect::<Vec<_>>(), ["3"]);
}

#[test]
fn old_law_is_left_out_unless_it_was_different() {
    let old = |said| {
        let a = on_damages(said, "the statement can stand beside them", "0", "it helps");
        assert!(a.struck.is_empty());
        a.lines.iter().filter(|l| l.old).count()
    };
    assert_eq!(
        old(
            "करार उल्लङ्घनबाट मर्का पर्ने पक्षले क्षतिपूर्ति पाउँछ । [102]\nपुरानो कानूनमा करारको म्याद नाघेपछि पनि क्षतिपूर्ति दाबी गर्न मिल्थ्यो । [1]"
        ),
        1
    );
    assert_eq!(
        old(
            "करार उल्लङ्घनबाट मर्का पर्ने पक्षले क्षतिपूर्ति पाउँछ । [102]\nपुरानो कानूनमा पनि करारको म्याद नाघेपछि क्षतिपूर्ति दाबी गर्न मिल्थ्यो । [1]"
        ),
        0
    );
}

#[test]
fn a_sentence_without_a_source_is_matched_to_one() {
    let a = on_damages("करार उल्लङ्घनबाट मर्का पर्ने पक्षले क्षतिपूर्ति पाउँछ ।", "they say the same", "0", "it helps");
    assert_eq!((a.lines[0].cites.as_slice(), a.struck.len()), (&[102][..], 0));
}

#[test]
fn what_the_cited_section_adds_is_added() {
    let a = on_damages("मर्का पर्ने पक्षले क्षतिपूर्तिको नालिस गर्न सक्छ । [101]", "they say the same", "0", "it helps");
    assert_eq!(a.lines.iter().map(|l| l.text.contains("दुई वर्षभित्र")).collect::<Vec<_>>(), [false, true]);
    // but not what the question has no need of
    let a =
        on_damages("मर्का पर्ने पक्षले क्षतिपूर्तिको नालिस गर्न सक्छ । [101]", "they say the same", "0", "it is about something");
    assert_eq!((a.lines.len(), a.struck.len()), (1, 0));
    // in place of an opening that was struck
    let a = on_damages(
        "नालिस तीन वर्षभित्र गर्नु पर्छ । [101]\nमर्का पर्ने पक्षले क्षतिपूर्तिको नालिस गर्न सक्छ । [101]",
        "they say the same",
        "0",
        "it helps",
    );
    assert_eq!(
        (a.struck[0].why, a.lines.iter().map(|l| l.text.contains("दुई वर्षभित्र")).collect::<Vec<_>>()),
        (Why::Number, vec![true, false])
    );
}

#[test]
fn a_sentence_that_leans_on_a_struck_one_goes_with_it() {
    let a = on_damages(
        "करार उल्लङ्घन भएको मितिले तीन वर्षभित्र नालिस गर्नु पर्छ । [101]\nयो नालिस मर्का पर्ने पक्षले गर्नु पर्छ । [101]\nकरार उल्लङ्घनबाट मर्का पर्ने पक्षले क्षतिपूर्ति पाउँछ । [102]",
        "they say the same",
        "0",
        "it helps",
    );
    assert_eq!(a.struck.iter().map(|x| x.why).collect::<Vec<_>>(), [Why::Number, Why::Number]);
    assert_eq!(a.lines.len(), 1);
}

#[test]
fn the_number_of_a_section_is_not_a_number_of_years() {
    let sources =
        HashMap::from([(1, "करार ऐन, दफा 3: हदम्याद\n(३) दफा ५ र ७ बमोजिम दुई वर्षभित्र नालिस गर्नु पर्नेछ ।".to_owned())]);
    let said = |s: &str| verify(&LIB, "", &line(s, &[1]), &sources);
    assert_eq!(said("दफा ३ बमोजिम २ वर्षभित्र नालिस गर्नु पर्छ ।"), None);
    for wrong in ["३ वर्षभित्र नालिस गर्नु पर्छ ।", "पाँच वर्षभित्र नालिस गर्नु पर्छ ।", "The limit is 7 years."]
    {
        assert_eq!(said(wrong), Some(Why::Number), "{wrong}");
    }
}
