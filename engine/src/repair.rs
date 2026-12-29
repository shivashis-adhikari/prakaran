//! Some judgments on nkp.gov.np went through a Preeti converter they shouldn't have: English words, case numbers and
//! punctuation came out as stray Nepali letters. "time immemorial" is published as "तष्mभ ष्mmझयचष्ब)ि" and case 073-NF-0015
//! as "०७३–ल्ँ–००१५". The damage is mechanical, so it can be undone.

use std::sync::LazyLock;

use fancy_regex::Regex as Look;
use regex::Captures;

use crate::preeti;
use crate::text::{has_nepali, look, re};

fn latin(s: &str) -> Option<String> {
    let keys = preeti::from_unicode(&re!("([)\\]”\",.;:]+)ि").replace_all(s, "ि${1}"));
    (!has_nepali(&keys)).then_some(keys)
}
fn mixed(s: &str) -> bool {
    re!(r"[\x{0900}-\x{0963}][a-z]|[a-z][\x{0900}-\x{0963}]").is_match(s)
}

pub fn repair(line: &str) -> String {
    let s = re!(r"([०-९0-9]{2,3}\s*[-–—]\s*)([\x{0900}-\x{0963}]{1,8})(\s*[-–—]\s*[०-९0-9]{3,5})").replace_all(
        line,
        |c: &Captures| match latin(&c[2]) {
            Some(keys) if re!("^[A-Z]{1,3}$").is_match(&keys) => format!("{}{keys}{}", &c[1], &c[3]),
            _ => c[0].to_owned(),
        },
    );
    if !mixed(&s) {
        return s.into_owned();
    }
    re!("([(“\"])([^()“”\"]*)([)”\"]ि?)")
        .replace_all(&s, |c: &Captures| {
            if !mixed(&c[2]) {
                return c[0].to_owned();
            }
            match latin(&format!("{}{}", &c[2], &c[3])) {
                Some(fixed) if re!("^[A-Za-z0-9_\\s.,;:'’&/()”\"-]+$").is_match(&fixed) => {
                    format!("{}{fixed}", &c[1])
                }
                _ => c[0].to_owned(),
            }
        })
        .into_owned()
}

/// Whole-document damage: full stops became danda, brackets became ९ and ०, colons became स्.
pub fn is_damaged(text: &str) -> bool {
    re!(r"नि।\s?नं|न्या।|ने।का।प").is_match(text)
}

pub fn repair_punctuation(line: &str) -> String {
    static SHORT: LazyLock<Look> = LazyLock::new(|| {
        Look::new(r"(^|[\s(.।])(ने|का|प|नि|नं|मा|न्या|डा|पृ|वि|रु|रू|सं|कि|अ|बं|के|सी|गा|न|पा|जि|ऐ)।(?=\s?\S)").unwrap()
    });
    let s = SHORT.replace_all(line, "${1}${2}."); // twice: neighbours share the character between them
    let s = SHORT.replace_all(&s, "${1}${2}.");
    let s = re!("९([क-ह]{1,2})०").replace_all(&s, "(${1})");
    let s =
        look!(r"((?:दफा|धारा|नियम|उपदफा|उपधारा)\s*[०-९]{0,3}?)९([०-९]{1,2})०(?![०-९])").replace_all(&s, "${1}(${2})");
    re!(r"([\x{0900}-\x{097f}])\s?स्(\s|$)").replace_all(&s, "${1}:${2}").into_owned()
}
