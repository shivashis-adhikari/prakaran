//! How judgments and laws are written out.

use crate::library::Card;
use crate::text::{head, len, nepali_digits, re};

/// "का.जि.का.म.न.पा. वडा नं. ४ बस्ने राम श्रेष्ठसमेत" -> "राम श्रेष्ठसमेत"
pub fn short_party(s: &str) -> String {
    if s.contains("जाहेरी")
        && let Some(m) = re!(r"नेपाल सरकार|श्री\s*५\s*को सरकार").find(s)
    {
        return m.as_str().to_owned();
    }
    let name = re!(r"(?:बस्ने|वस्ने)(?:[^\p{L}\p{M}]|$)").split(s).last().unwrap_or(""); // not the surname बस्नेत
    let name = re!(r"^[\s,:।-]*(?:(?:वर्ष|बर्ष)\s*[०-९]+\s*(?:को|की|का)\s*)?(?:ऐ\s*\.?\s*){0,3}")
        .replace(name, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut name = name.trim_end_matches([' ', ',', '।', ':', '-']);
    if len(name) > 42 {
        // addresses, parentage and office come before the name
        let tail = re!(r"^.*(?:रहेको|रहेका|कार्यरत|स्थायी|छोरा|छोरी|नाति|पत्नी|श्रीमती|अध्यक्ष|महासचिव|सचिव|सञ्चालक|प्रबन्धक|शिक्षक|भनिने|भन्ने|घर भई|घर भै)\s+(\S+\s+\S.*)$").captures(name);
        if let Some(m) = tail.and_then(|c| c.get(1)).filter(|m| len(m.as_str()) < 45) {
            name = m.as_str();
        }
    }
    if name.is_empty() {
        return head(s, 60).to_owned();
    }
    if len(name) > 70 {
        let cut = head(name, 69);
        return format!("{}…", &cut[..cut.rfind(' ').unwrap_or(cut.len())]);
    }
    name.to_owned()
}

/// ने.का.प. २०७२, अङ्क ५, निर्णय नं. ९४०८
pub fn reference(c: &Card) -> String {
    let mut parts = Vec::new();
    if let Some(y) = c.year {
        parts.push(format!("ने.का.प. {}", nepali_digits(y)));
    }
    if !c.issue.is_empty() {
        parts.push(format!("अङ्क {}", nepali_digits(&c.issue)));
    }
    if let Some(n) = c.number {
        parts.push(format!("निर्णय नं. {}", nepali_digits(n)));
    }
    parts.join(", ")
}
pub fn reference_en(c: &Card) -> String {
    let mut parts = Vec::new();
    if let Some(y) = c.year {
        parts.push(format!("NKP {y}"));
    }
    if !c.issue.is_empty() {
        parts.push(format!("Issue {}", c.issue));
    }
    if let Some(n) = c.number {
        parts.push(format!("Decision No. {n}"));
    }
    parts.join(", ")
}
pub fn citation(c: &Card, pin: Option<i64>) -> String {
    let parties = c.sides.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" विरुद्ध ");
    let at = pin.map(|p| format!(", प्रकरण नं. {}", nepali_digits(p))).unwrap_or_default();
    if parties.is_empty() { format!("{}{at}", reference(c)) } else { format!("{parties}, {}{at}", reference(c)) }
}
pub fn citation_en(c: &Card, pin: Option<i64>) -> String {
    let parties = c.sides.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" v. ");
    let at = pin.map(|p| format!(", para {p}")).unwrap_or_default();
    if parties.is_empty() { format!("{}{at}", reference_en(c)) } else { format!("{parties}, {}{at}", reference_en(c)) }
}
pub fn law_name(title: &str, year: Option<i64>) -> String {
    year.map_or_else(|| title.to_owned(), |y| format!("{title}, {}", nepali_digits(y)))
}
