//! Limitation periods, read out of the statutes: "… थाहा पाएको मितिले छ महिनाभित्र नालिस गर्न सक्नेछ".

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::library::{LawCard, Library, Section};
use crate::text::{Mark, has_phrase, head, is_nepali, nepali_digits, number, padded, re, stem, terms, units, words};
use crate::treatment::sentences;
use crate::{cores, each};

#[derive(Clone, Debug, Serialize)]
pub struct Limit {
    pub law: LawCard,
    pub no: String,
    pub title: String,
    pub chapter: String,
    pub text: String,
    pub at: Mark,
    pub amount: i64,
    /// day, month, year, or any for "at any time"
    pub unit: &'static str,
}

/// One spelling each: the length of a vowel and the kind of nasal vary, and the pattern allows for it.
const NUMBERS: [(&str, i64); 34] = [
    ("एकसय बीस", 120),
    ("एक सय बीस", 120),
    ("एकसय", 100),
    ("एक सय", 100),
    ("नब्बे", 90),
    ("असी", 80),
    ("पचहत्तर", 75),
    ("सत्तरी", 70),
    ("साठी", 60),
    ("पचास", 50),
    ("पैंतालीस", 45),
    ("चालीस", 40),
    ("पैंतीस", 35),
    ("तीस", 30),
    ("पच्चीस", 25),
    ("एक्काईस", 21),
    ("बीस", 20),
    ("अठार", 18),
    ("सोह्र", 16),
    ("पन्ध्र", 15),
    ("चौध", 14),
    ("बाह्र", 12),
    ("एघार", 11),
    ("दश", 10),
    ("दस", 10),
    ("नौ", 9),
    ("आठ", 8),
    ("सात", 7),
    ("पाँच", 5),
    ("चार", 4),
    ("तीन", 3),
    ("दुई", 2),
    ("एक", 1),
    ("छ", 6),
];
static COUNTS: LazyLock<Vec<(Regex, i64)>> =
    LazyLock::new(|| NUMBERS.iter().map(|n| (Regex::new(&format!("^{}$", loose(n.0))).unwrap(), n.1)).collect());
fn loose(word: &str) -> String {
    // the laws also have अठ्ठाईस, अठ्चालीस, पैंसठ्ठी, छैसठ्ठी and एक्कार्इस, and judgments वाह्र, चौवन्न, सत्चालिस and उनान्चास
    word.replace("ट्ठ", "[टठ]्ठ")
        .replace("अठ", "अठ्?")
        .replace("छय", "छ(?:य|ै)")
        .replace("चव", "चौ?व")
        .replace("सतच", "सत्?च")
        .replace("उनन्", "उना?न्")
        .replace('ब', "[बव]")
        .replace(['ी', 'ि'], "[िी]")
        .replace('ई', "(?:[इई]|र्इ)")
        .replace(['ं', 'ँ'], "[ंँ]?")
        .replace(' ', r"\s*")
}
/// From one to ninety-nine.
const WORDS: &str = "एक दुई तीन चार पाँच छ सात आठ नौ दश एघार बाह्र तेह्र चौध पन्ध्र सोह्र सत्र अठार उन्नाईस बीस एक्काईस बाईस तेईस चौबीस पच्चीस छब्बीस सत्ताईस अट्ठाईस उनन्तीस तीस एकतीस बत्तीस तेत्तीस चौंतीस पैंतीस छत्तीस सैंतीस अठतीस उनन्चालीस चालीस एकचालीस बयालीस त्रिचालीस चवालीस पैंतालीस छयालीस सतचालीस अठचालीस उनन्चास \
    पचास एकाउन्न बाउन्न त्रिपन्न चवन्न पचपन्न छपन्न सन्ताउन्न अन्ठाउन्न उनान्साठी साठी एकसट्ठी बयसट्ठी त्रिसट्ठी चौंसट्ठी पैंसट्ठी छयसट्ठी सतसट्ठी अठसट्ठी उनान्सत्तरी सत्तरी एकहत्तर बहत्तर त्रिहत्तर चौहत्तर पचहत्तर छयहत्तर सतहत्तर अठहत्तर उनासी असी एकासी बयासी त्रियासी चौरासी पचासी छयासी सतासी अठासी उनान्नब्बे नब्बे एकानब्बे बयानब्बे त्रियानब्बे चौरानब्बे पन्चानब्बे छयानब्बे सन्तानब्बे अन्ठानब्बे उनान्सय";

/// "2 लाख 50 हजार" as 250000.
pub(crate) fn amount(s: &str) -> Option<i64> {
    let unit = |u: &str| match u {
        "करोड" => 10_000_000,
        "लाख" => 100_000,
        "हजार" => 1000,
        "सय" => 100,
        _ => 1,
    };
    re!(r"([0-9]+)\s*(करोड|लाख|हजार|सय)?").captures_iter(s).try_fold(0i64, |sum, c| {
        sum.checked_add(c[1].parse::<i64>().ok()?.checked_mul(unit(c.get(2).map_or("", |m| m.as_str())))?)
    })
}

/// "तीन वर्ष" as "3 वर्ष" and "two years" as "2 years", so that a number in words can be checked like any other.
pub(crate) fn in_figures(text: &str) -> String {
    const ENGLISH: [(&str, i64); 32] = [
        ("one", 1),
        ("two", 2),
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
        ("eleven", 11),
        ("twelve", 12),
        ("thirteen", 13),
        ("fourteen", 14),
        ("fifteen", 15),
        ("sixteen", 16),
        ("seventeen", 17),
        ("eighteen", 18),
        ("nineteen", 19),
        ("twenty", 20),
        ("thirty", 30),
        ("forty", 40),
        ("fifty", 50),
        ("sixty", 60),
        ("seventy", 70),
        ("eighty", 80),
        ("ninety", 90),
        ("hundred", 100),
        ("twenty-five", 25),
        ("thirty-five", 35),
        ("forty-five", 45),
        ("seventy-five", 75),
    ];
    let english_val = |w: &str| -> Option<i64> {
        if let Some((_, v)) = ENGLISH.iter().find(|x| x.0.eq_ignore_ascii_case(w)) {
            return Some(*v);
        }
        let (a, b) = w.split_once('-')?;
        let tens = ENGLISH.iter().find(|x| x.0.eq_ignore_ascii_case(a) && x.1 >= 20 && x.1 <= 90)?.1;
        let ones = ENGLISH.iter().find(|x| x.0.eq_ignore_ascii_case(b) && x.1 >= 1 && x.1 <= 9)?.1;
        Some(tens + ones)
    };
    static NEPALI: LazyLock<(Regex, Vec<Regex>)> = LazyLock::new(|| {
        let all: Vec<String> = WORDS.split(' ').map(loose).collect();
        (Regex::new(&format!(r"(^|[^\x{{0900}}-\x{{097f}}])({}|दस)(\s*(?:दिन|हप्ता|घण्टा|मह[िी]ना|[वब]र्+ष|प्रतिशत|गुणा|करोड|लाख|हजार|सय))", all.join("|"))).unwrap(), all.iter().map(|w| Regex::new(&format!("^(?:{w})$")).unwrap()).collect())
    });
    let (find, each) = &*NEPALI;
    let text = find.replace_all(text, |c: &regex::Captures| {
        format!("{}{}{}", &c[1], each.iter().position(|w| w.is_match(&c[2])).map_or(10, |i| i + 1), &c[3])
    });
    re!(
        r"(?i)\b([a-z]+(?:-[a-z]+)?)([\s-]+(?:hours?|days?|weeks?|months?|years?|per\s?cent|lakhs?|crores?|thousand)\b)"
    )
    .replace_all(&text, |c: &regex::Captures| {
        english_val(&c[1]).map_or_else(|| c[0].to_owned(), |v| format!("{v}{}", &c[2]))
    })
    .into_owned()
}

/// Is this number in the text, written out? "पचास हजार", "१ लाख ५० हजार", "छ महिना".
pub(crate) fn in_words(n: i64, text: &str) -> bool {
    let word = |k: i64| -> Option<String> {
        let w = WORDS.split(' ').nth(usize::try_from(k).ok()?.checked_sub(1)?)?;
        Some(format!("(?:{}{}|{k}|{})", loose(w), if k == 10 { "|दस" } else { "" }, nepali_digits(k)))
    };
    let mut rest = n;
    let mut parts = vec![];
    for (size, name) in [(10_000_000, "करोड"), (100_000, "लाख"), (1000, "हजार"), (100, "सय")]
    {
        if rest >= size {
            let Some(w) = word(rest / size) else { return false };
            parts.push(format!(r"{w}\s*{name}"));
            rest %= size;
        }
    }
    if rest > 0 {
        let Some(w) = word(rest) else { return false };
        // "छ" is also "is"
        parts.push(if rest == 6 {
            format!(r"{w}\s*(?:मह[िी]ना|[वब]र्+ष|दिन|हप्ता|घण्टा|जना|प्रतिशत|पटक|गुणा|रुपैयाँ|वटा|ओटा)")
        } else {
            w
        });
    }
    // not the "fifty" of "fifty thousand", nor the "fifty thousand" of "one lakh fifty thousand"
    let whole = |a: usize, z: usize| {
        !re!(r"(?:करोड|लाख|हजार|सय)\s*$").is_match(&text[..a])
            && !re!(r"^(?:\s*(?:करोड|लाख|हजार|सय)|[0-9०-९])").is_match(&text[z..])
    };
    n > 0
        && Regex::new(&format!(r"(?:^|[^\x{{0900}}-\x{{097f}}0-9])({})", parts.join(r"\s*")))
            .is_ok_and(|r| r.captures_iter(text).any(|c| c.get(1).is_some_and(|m| whole(m.start(), m.end()))))
}

static PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    let count = NUMBERS.map(|n| loose(n.0)).join("|");
    Regex::new(&format!(r"({count}|[०-९]{{1,3}})\s*(दिन|मह[िी]ना|[वब]र्+ष)(?:\s*(?:सम्म\s*)?(?:भित्र|मा\s*थाहा|ना[घध]ेपछि|ना[घध]े\s*पछि)|(पछि)|(\s+र)\s)|(जहिले\s*सुकै|हदम्याद\s*(?:लाग्ने\s*छैन|नलाग्ने))")).unwrap()
});

fn read(law: &LawCard, s: &Section, out: &mut Vec<Limit>) {
    let suit =
        re!(r"नालिस|नालेस|नालिश|फिराद|उजुर|उजूर|मुद्दा\s*(?:दायर|चल|गर्न)|पुनरावेदन|हदम्याद|निवेदन\s*दि|दाबी\s*गर्(?:न|नु)\s");
    // the time an office has to decide in is nobody's limitation
    let duty = re!(
        r"(?:निर्णय|फैसला|किनारा|कार[बव]ाही|आदेश|टु[ङं]्?गो|पठाउनु|पठाई\s*दिनु|जम्मा|भुक्तानी|जारी|अद्यावधिक|प्रदान|उपलब्ध)\s*(?:गरी\s*)?(?:सक्नु|गर्नु|गरिसक्नु|दिनु|दिइसक्नु|पठाउनु|गरिदिनु|लगाउनु)?\s*पर्ने"
    );
    let filing = re!(r"पुनरावेदन\s*(?:गर्न|दिन)|(?:उजुर|उजूर|नालिस|फिराद)\S*\s*(?:गर्न|दिन|लाग्ने|दिनु|गर्नु)");
    let about = s.title.contains("हदम्याद");
    for (a, z) in sentences(&s.text) {
        let said = s.text[a..z].trim();
        if !about && !suit.is_match(said) {
            continue;
        }
        let mut from = 0;
        while let Some(c) = PERIOD.captures_at(said, from) {
            let m = c.get(0).unwrap();
            // "पन्ध्र" ends in no number, but "तीस" ends "बत्तीस"
            if said[..m.start()].chars().next_back().is_some_and(is_nepali) {
                from = m.start() + said[m.start()..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            from = m.end();
            let (amount, unit) = match (c.get(1), c.get(5)) {
                (Some(count), _) => {
                    // "एक वर्ष र अन्य करारको हकमा … दुई वर्षभित्र", "छ महिनापछि उजुर लाग्ने छैन"
                    // "सत्तरी दिन र अन्य मुद्दामा तीस दिनभित्र"
                    let paired = about || re!(r"^\s*(?:अन्य|अर[ुू])\s").is_match(&said[from..]);
                    if c.get(4).is_some() && !(paired && PERIOD.is_match_at(said, from)) || c.get(3).is_some() && !about
                    {
                        continue;
                    }
                    let after = head(&said[from..], 140);
                    if !about && duty.is_match(after) && !filing.is_match(after) {
                        continue;
                    }
                    let amount = COUNTS
                        .iter()
                        .find(|n| n.0.is_match(count.as_str()))
                        .map(|n| n.1)
                        .or_else(|| number(count.as_str()))
                        .unwrap_or(0);
                    (
                        amount,
                        match &c[2] {
                            "दिन" => "day",
                            u if u.ends_with('ष') => "year",
                            _ => "month",
                        },
                    )
                }
                // Anyone may divorce by agreement "at any time". That is not about when to sue.
                (_, Some(any))
                    if about || any.as_str().starts_with('ह') || re!(r"नालिस|उजुर|उजूर|फिराद|मुद्दा").is_match(said) =>
                {
                    if out.last().is_some_and(|l| l.unit == "any" && l.text == said) {
                        continue;
                    }
                    (0, "any")
                }
                _ => continue,
            };
            // "एक सय असी दिन"
            let hundred = re!(r"एक\s*सय\s*$").find(&said[..m.start()]).filter(|_| unit != "any");
            let (start, amount) = hundred.map_or((m.start(), amount), |h| (h.start(), amount + 100));
            let stop = c.get(4).map_or(m.end(), |r| r.start());
            out.push(Limit {
                law: law.clone(),
                no: s.no.clone(),
                title: s.title.clone(),
                chapter: s.chapter.clone(),
                text: said.to_owned(),
                at: (units(said, start), units(said, stop)),
                amount,
                unit,
            });
        }
    }
}

pub fn all(lib: &Library) -> &[Limit] {
    lib.limits.get_or_init(|| {
        let laws: Vec<LawCard> = lib.law_list("", false).into_iter().filter(|l| l.repealed.is_none()).collect();
        each(&laws, cores(), |law| {
            let mut out = Vec::new();
            for s in lib.sections_of(law.id) {
                read(law, &s, &mut out);
            }
            out
        })
        .into_iter()
        .flatten()
        .collect()
    })
}

pub fn find(lib: &Library, q: &str) -> Vec<Limit> {
    const MOST: usize = 40;
    let all = all(lib);
    let query = lib.query(q);
    if query.is_empty() {
        return all
            .iter()
            .filter(|l| l.title.contains("हदम्याद") && l.law.title.contains("संहिता"))
            .take(MOST)
            .cloned()
            .collect();
    }
    let mut best: Vec<(f64, &Limit)> = all
        .iter()
        .filter_map(|l| {
            let text =
                padded(words(&format!("{0} {0} {1} {2} {3}", l.title, l.chapter, l.text, l.law.title)).map(stem));
            let heading = padded(terms(&format!("{} {} {}", l.title, l.chapter, l.law.title)));
            let said: f64 = query
                .iter()
                .map(|t| {
                    let best = t
                        .forms
                        .iter()
                        .map(|f| {
                            if has_phrase(&heading, f) {
                                2.5
                            } else if has_phrase(&text, f) {
                                1.0
                            } else {
                                0.0
                            }
                        })
                        .fold(0.0, f64::max);
                    best * t.weight * lib.rarity(&t.forms[0][0])
                })
                .sum();
            let score = said + if l.title.contains("हदम्याद") { 2.0 } else { 0.0 };
            (score > 3.0).then_some((score, l))
        })
        .collect();
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    best.into_iter().take(MOST).map(|b| b.1.clone()).collect()
}
