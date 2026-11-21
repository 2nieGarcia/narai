//! A small, pure reader for iCal (`.ics`) feeds: which events fall on one day.
//!
//! The text comes from the caller (the shell downloads it); nothing here touches a network or a
//! clock. Times are returned as minutes after local midnight, so the caller passes the local
//! UTC offset in.

use chrono::{NaiveDateTime, TimeDelta};

use crate::dates::{Datelike, NaiveDate, Weekday, add_days};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Minutes after local midnight; `None` = all-day.
    pub start_minute: Option<u16>,
    pub end_minute: Option<u16>,
    pub title: String,
}

struct Rule {
    weekly: bool,
    interval: i64,
    days: Vec<Weekday>,
    until: Option<NaiveDate>,
    count: Option<i64>,
}

#[derive(Default)]
struct Raw {
    /// Start, and whether it is a date only (all-day).
    start: Option<(NaiveDateTime, bool)>,
    end: Option<NaiveDateTime>,
    title: String,
    rule: Option<Rule>,
    uid: String,
    /// Occurrences removed from a recurring event (EXDATE).
    skip: Vec<NaiveDate>,
    /// On an edited copy of one occurrence: the date it replaces (RECURRENCE-ID).
    replaces: Option<NaiveDate>,
    cancelled: bool,
}

/// Join folded lines: a line starting with a space or tab continues the previous one.
fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in ics.split('\n') {
        let line = line.trim_end_matches('\r');
        match (line.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(prev)) => prev.push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn num(s: &str) -> Option<u32> {
    s.parse().ok()
}

/// `20261121` or `20261121T140000` (optionally ending in `Z`) -> (local date-time, is a date only).
fn parse_dt(value: &str, offset: i32) -> Option<(NaiveDateTime, bool)> {
    let value = value.trim();
    let date = NaiveDate::from_ymd_opt(
        value.get(0..4)?.parse().ok()?,
        num(value.get(4..6)?)?,
        num(value.get(6..8)?)?,
    )?;
    if value.len() == 8 {
        return Some((date.and_hms_opt(0, 0, 0)?, true));
    }
    let at = date.and_hms_opt(
        num(value.get(9..11)?)?,
        num(value.get(11..13)?)?,
        num(value.get(13..15).unwrap_or("00"))?,
    )?;
    // shortcut: a TZID is read as local time, not converted; add a zone table when feeds need it.
    let at = if value.ends_with('Z') {
        at + TimeDelta::minutes(i64::from(offset))
    } else {
        at
    };
    Some((at, false))
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    // Drops an ordinal prefix such as `1MO`; only the weekday matters for WEEKLY.
    match s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '+' || c == '-') {
        "MO" => Some(Weekday::Mon),
        "TU" => Some(Weekday::Tue),
        "WE" => Some(Weekday::Wed),
        "TH" => Some(Weekday::Thu),
        "FR" => Some(Weekday::Fri),
        "SA" => Some(Weekday::Sat),
        "SU" => Some(Weekday::Sun),
        _ => None,
    }
}

fn parse_rule(value: &str, offset: i32) -> Option<Rule> {
    let mut rule = Rule {
        weekly: false,
        interval: 1,
        days: Vec::new(),
        until: None,
        count: None,
    };
    let mut known = false;
    for part in value.split(';') {
        let (key, val) = part.split_once('=')?;
        match key {
            "FREQ" => {
                rule.weekly = val == "WEEKLY";
                known = rule.weekly || val == "DAILY";
            }
            "INTERVAL" => rule.interval = val.parse::<i64>().ok()?.max(1),
            "COUNT" => rule.count = val.parse().ok(),
            "UNTIL" => rule.until = parse_dt(val, offset).map(|(d, _)| d.date()),
            "BYDAY" => rule.days = val.split(',').filter_map(parse_weekday).collect(),
            _ => {}
        }
    }
    // shortcut: only DAILY/WEEKLY RRULE, add MONTHLY/YEARLY + EXDATE when needed
    known.then_some(rule)
}

fn monday(d: NaiveDate) -> NaiveDate {
    add_days(d, -i64::from(d.weekday().num_days_from_monday()))
}

/// Does the rule put an occurrence on `day`, ignoring COUNT?
fn hits(rule: &Rule, start: NaiveDate, day: NaiveDate) -> bool {
    if day < start || rule.until.is_some_and(|u| day > u) {
        return false;
    }
    if !rule.weekly {
        return (day - start).num_days() % rule.interval == 0;
    }
    let weeks = (monday(day) - monday(start)).num_days() / 7;
    let on_day = if rule.days.is_empty() {
        day.weekday() == start.weekday()
    } else {
        rule.days.contains(&day.weekday())
    };
    on_day && weeks % rule.interval == 0
}

fn occurs(rule: &Rule, start: NaiveDate, day: NaiveDate) -> bool {
    if !hits(rule, start, day) {
        return false;
    }
    let Some(count) = rule.count else {
        return true;
    };
    let mut n = 0;
    let mut d = start;
    while d <= day {
        n += i64::from(hits(rule, start, d));
        d = add_days(d, 1);
    }
    n <= count
}

fn minute(t: NaiveDateTime) -> u16 {
    use chrono::Timelike;
    (t.hour() * 60 + t.minute()) as u16
}

fn raw_events(ics: &str, offset: i32) -> Vec<Raw> {
    let mut out = Vec::new();
    let mut cur: Option<Raw> = None;
    // Depth of components nested in the event (VALARM): their lines are not the event's.
    let mut nested = 0u32;
    for line in unfold(ics) {
        if line == "BEGIN:VEVENT" {
            cur = Some(Raw::default());
            nested = 0;
            continue;
        }
        if line == "END:VEVENT" {
            out.extend(cur.take().filter(|r| r.start.is_some()));
            continue;
        }
        let Some(raw) = cur.as_mut() else {
            continue;
        };
        if line.starts_with("BEGIN:") {
            nested += 1;
            continue;
        }
        if line.starts_with("END:") {
            nested = nested.saturating_sub(1);
            continue;
        }
        if nested > 0 {
            continue;
        }
        let Some((head, value)) = line.split_once(':') else {
            continue;
        };
        let name = head.split(';').next().unwrap_or("");
        let date_only = head.contains("VALUE=DATE") && !head.contains("VALUE=DATE-TIME");
        let dt = |v: &str| parse_dt(v, offset).map(|(t, all)| (t, all || date_only));
        match name {
            "SUMMARY" => raw.title = unescape(value),
            "DTSTART" => raw.start = dt(value),
            "DTEND" => raw.end = dt(value).map(|(t, _)| t),
            "RRULE" => raw.rule = parse_rule(value, offset),
            "UID" => raw.uid = value.to_string(),
            "STATUS" => raw.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "EXDATE" => raw
                .skip
                .extend(value.split(',').filter_map(dt).map(|(t, _)| t.date())),
            "RECURRENCE-ID" => raw.replaces = dt(value).map(|(t, _)| t.date()),
            _ => {}
        }
    }
    out
}

/// The events on `date`, all-day first, then by start time. `utc_offset_minutes` is local minus UTC.
pub fn events_on(ics: &str, date: NaiveDate, utc_offset_minutes: i32) -> Vec<Event> {
    let raws = raw_events(ics, utc_offset_minutes);
    // Edited or cancelled copies of single occurrences stand in for those occurrences of the series.
    let replaced: Vec<(&str, NaiveDate)> = raws
        .iter()
        .filter_map(|r| Some((r.uid.as_str(), r.replaces?)))
        .collect();
    let mut found = Vec::new();
    for raw in &raws {
        let Some((start, all_day)) = raw.start else {
            continue;
        };
        if raw.cancelled {
            continue;
        }
        let start_day = start.date();
        let on_day = match &raw.rule {
            Some(rule) => {
                occurs(rule, start_day, date)
                    && !raw.skip.contains(&date)
                    && !replaced.contains(&(raw.uid.as_str(), date))
            }
            None if all_day => {
                // DTEND of a date-only event is exclusive.
                let last = raw.end.map_or(add_days(start_day, 1), |e| e.date());
                start_day <= date && date < last
            }
            None => start_day == date,
        };
        if !on_day {
            continue;
        }
        let (start_minute, end_minute) = if all_day {
            (None, None)
        } else {
            let from = minute(start);
            let len = raw.end.map(|e| (e - start).num_minutes().max(0));
            let to = len.map(|l| (i64::from(from) + l).min(1440) as u16);
            (Some(from), to)
        };
        found.push(Event {
            start_minute,
            end_minute,
            title: raw.title.clone(),
        });
    }
    found.sort_by(|a, b| (a.start_minute, &a.title).cmp(&(b.start_minute, &b.title)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn feed(body: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\n{body}END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    #[test]
    fn timed_utc_event_shifts_by_offset() {
        let ics = feed("SUMMARY:Standup\r\nDTSTART:20261121T140000Z\r\nDTEND:20261121T150000Z\r\n");
        let got = events_on(&ics, day(2026, 11, 21), 120);
        assert_eq!(
            got,
            vec![Event {
                start_minute: Some(16 * 60),
                end_minute: Some(17 * 60),
                title: "Standup".into()
            }]
        );
        assert!(events_on(&ics, day(2026, 11, 22), 120).is_empty());
    }

    #[test]
    fn all_day_event_end_is_exclusive() {
        let ics =
            feed("SUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261121\r\nDTEND;VALUE=DATE:20261122\r\n");
        let got = events_on(&ics, day(2026, 11, 21), 0);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].start_minute, None);
        assert!(events_on(&ics, day(2026, 11, 22), 0).is_empty());
    }

    #[test]
    fn weekly_event_repeats_on_its_weekday_only() {
        // 2026-11-16 is a Monday.
        let ics = feed(
            "SUMMARY:Review\r\nDTSTART:20261116T090000Z\r\nDTEND:20261116T093000Z\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\n",
        );
        let monday = events_on(&ics, day(2026, 11, 23), 0);
        assert_eq!(monday.len(), 1);
        assert_eq!(monday[0].start_minute, Some(540));
        assert_eq!(monday[0].end_minute, Some(570));
        assert!(events_on(&ics, day(2026, 11, 24), 0).is_empty());
        assert!(events_on(&ics, day(2026, 11, 9), 0).is_empty());
    }

    #[test]
    fn tzid_time_is_taken_as_local() {
        let ics = feed("SUMMARY:Dentist\r\nDTSTART;TZID=Europe/Paris:20261121T101500\r\n");
        let got = events_on(&ics, day(2026, 11, 21), 480);
        assert_eq!(got[0].start_minute, Some(10 * 60 + 15));
        assert_eq!(got[0].end_minute, None);
    }

    #[test]
    fn folded_summary_is_joined_and_unescaped() {
        let ics = feed("SUMMARY:Plan\\, then\r\n  build\r\nDTSTART;VALUE=DATE:20261121\r\n");
        let got = events_on(&ics, day(2026, 11, 21), 0);
        assert_eq!(got[0].title, "Plan, then build");
    }

    #[test]
    fn alarms_exdates_edits_and_cancellations() {
        let ics = "BEGIN:VCALENDAR\r\n\
BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Standup\r\nDTSTART:20261102T090000\r\nDTEND:20261102T091500\r\n\
RRULE:FREQ=DAILY\r\nEXDATE:20261103T090000\r\n\
BEGIN:VALARM\r\nACTION:EMAIL\r\nSUMMARY:Reminder\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20261104T090000\r\nSUMMARY:Standup moved\r\n\
DTSTART:20261104T100000\r\nDTEND:20261104T101500\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Gone\r\nSTATUS:CANCELLED\r\nDTSTART:20261102T120000\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";
        let ev = |from: u16, title: &str| Event {
            start_minute: Some(from),
            end_minute: Some(from + 15),
            title: title.into(),
        };
        // The alarm's SUMMARY is not the event's title; the cancelled event never shows.
        assert_eq!(
            events_on(ics, day(2026, 11, 2), 0),
            vec![ev(540, "Standup")]
        );
        // EXDATE removes one day.
        assert_eq!(events_on(ics, day(2026, 11, 3), 0), vec![]);
        // The edited copy replaces that day's occurrence instead of showing next to it.
        assert_eq!(
            events_on(ics, day(2026, 11, 4), 0),
            vec![ev(600, "Standup moved")]
        );
        assert_eq!(
            events_on(ics, day(2026, 11, 5), 0),
            vec![ev(540, "Standup")]
        );
    }
}
