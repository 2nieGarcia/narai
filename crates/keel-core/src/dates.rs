//! Local calendar dates. See section 6 of spec/FORMAT.md.
//!
//! There are deliberately no timestamps and no timezone handling anywhere in this crate. A date is
//! a day on the user's own calendar, written `YYYY-MM-DD`, so two devices in different timezones
//! cannot disagree about which day a completion belongs to. Callers pass `today` in.

use std::sync::LazyLock;

use chrono::TimeDelta;
pub use chrono::{Datelike, NaiveDate, Weekday};
use regex::Regex;

static ISO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})$").unwrap());

/// Weekday names as the format writes them: lowercase English abbreviations whatever the display
/// locale, in calendar order from Sunday.
pub const WEEKDAYS: [(Weekday, &str); 7] = [
    (Weekday::Sun, "sun"),
    (Weekday::Mon, "mon"),
    (Weekday::Tue, "tue"),
    (Weekday::Wed, "wed"),
    (Weekday::Thu, "thu"),
    (Weekday::Fri, "fri"),
    (Weekday::Sat, "sat"),
];

/// Parse a strict `YYYY-MM-DD` date. Calendar-invalid dates such as `2026-02-30`, which the shape
/// alone would accept, are rejected.
pub fn parse_iso_date(value: &str) -> Option<NaiveDate> {
    let m = ISO_RE.captures(value)?;
    let part = |i: usize| m[i].parse::<u32>().ok();
    NaiveDate::from_ymd_opt(part(1)? as i32, part(2)?, part(3)?)
}

/// Parse a wall-clock time of day, `H:MM` or `HH:MM` (24-hour), into zero-padded `HH:MM`. Not an
/// instant: there is no timezone and no seconds.
pub fn parse_time_of_day(s: &str) -> Option<String> {
    let (h, m) = s.trim().split_once(':')?;
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || h.len() > 2 || m.len() != 2 || !digits(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// Minutes from `start` to `now`, both `HH:MM`. A start still to come belongs to the evening before.
pub fn minutes_since(start: &str, now: &str) -> Option<u32> {
    let minute = |s| {
        let t = parse_time_of_day(s)?;
        let (h, m) = t.split_once(':')?;
        Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
    };
    Some((minute(now)? + 24 * 60 - minute(start)?) % (24 * 60))
}

pub fn is_iso_date(value: &str) -> bool {
    parse_iso_date(value).is_some()
}

pub fn add_days(date: NaiveDate, delta: i64) -> NaiveDate {
    date + TimeDelta::days(delta)
}

/// The `count` days ending at and including `end`, in ascending order.
pub fn days_ending_at(end: NaiveDate, count: usize) -> Vec<NaiveDate> {
    (0..count as i64).rev().map(|i| add_days(end, -i)).collect()
}

pub fn parse_weekday(value: &str) -> Option<Weekday> {
    WEEKDAYS
        .iter()
        .find(|(_, name)| *name == value)
        .map(|(day, _)| *day)
}
