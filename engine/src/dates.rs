//! Bikram Sambat dates. The arithmetic lives in the interface (src/dates.ts); this only reads dates out of text.

use std::sync::LazyLock;

use crate::text::{ascii_digits, re};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bs {
    pub y: i64,
    pub m: i64,
    pub d: i64,
}

const FIRST: i64 = 2000;
static CALENDAR: LazyLock<Vec<Vec<i64>>> = LazyLock::new(|| {
    include_str!("../data/calendar.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(' ').skip(1).map(|d| d.parse().unwrap()).collect())
        .collect()
});

impl Bs {
    pub fn valid(self) -> bool {
        let days = usize::try_from(self.y - FIRST)
            .ok()
            .and_then(|y| CALENDAR.get(y))
            .and_then(|m| m.get(usize::try_from(self.m - 1).ok()?));
        days.is_some_and(|&n| (1..=n).contains(&self.d))
    }
    pub fn iso(self) -> String {
        format!("{}-{:02}-{:02}", self.y, self.m, self.d)
    }
    /// yyyymmdd, for comparing
    pub fn stamp(self) -> i64 {
        self.y * 10_000 + self.m * 100 + self.d
    }

    /// Reads २०८१।०१।०४, 2081-1-4, २०८१/१/४ and so on. None if there's no such day.
    pub fn parse(s: &str) -> Option<Self> {
        let s = ascii_digits(s);
        let m = re!("([0-9]{4})[^0-9]{1,3}([0-9]{1,2})[^0-9]{1,3}([0-9]{1,2})").captures(&s)?;
        let date = Self { y: m[1].parse().ok()?, m: m[2].parse().ok()?, d: m[3].parse().ok()? };
        date.valid().then_some(date)
    }
}
