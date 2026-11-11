use std::collections::HashSet;

use keel_core::dates::{NaiveDate, Weekday, add_days, days_ending_at, is_iso_date, parse_iso_date};
use keel_core::habit::{Habit, parse_habit};
use keel_core::schedule::{consistency, is_scheduled_on, previous_scheduled_day, should_nudge};

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn dates(list: &[&str]) -> HashSet<NaiveDate> {
    list.iter().map(|s| date(s)).collect()
}

fn daily() -> Habit {
    parse_habit(
        "---\ntype: habit\nname: Read\ncreated: 2026-09-01\n---\n",
        "read",
    )
    .unwrap()
}

fn mwf() -> Habit {
    parse_habit(
        "---\ntype: habit\nname: Exercise\ndays: [mon, wed, fri]\ncreated: 2026-09-01\n---\n",
        "exercise",
    )
    .unwrap()
}

// 2026-09-07 is a Monday; 09-08 Tuesday; 09-09 Wednesday.

#[test]
fn dates_report_local_weekdays() {
    use keel_core::dates::Datelike;
    assert_eq!(date("2026-09-07").weekday(), Weekday::Mon);
    assert_eq!(date("2026-09-08").weekday(), Weekday::Tue);
}

#[test]
fn dates_cross_month_and_year_boundaries() {
    assert_eq!(add_days(date("2026-09-30"), 1), date("2026-10-01"));
    assert_eq!(add_days(date("2026-01-01"), -1), date("2025-12-31"));
    assert_eq!(add_days(date("2028-02-28"), 1), date("2028-02-29"));
}

#[test]
fn dates_reject_calendar_invalid_dates_that_merely_look_right() {
    assert!(!is_iso_date("2026-02-30"));
    assert!(!is_iso_date("2026-13-01"));
    assert!(is_iso_date("2026-09-08"));
}

#[test]
fn dates_produce_an_inclusive_ascending_window() {
    assert_eq!(
        days_ending_at(date("2026-09-08"), 3),
        vec![date("2026-09-06"), date("2026-09-07"), date("2026-09-08")]
    );
    assert!(days_ending_at(date("2026-09-08"), 0).is_empty());
}

#[test]
fn is_scheduled_on_schedules_a_daily_habit_every_day() {
    assert!(is_scheduled_on(&daily(), date("2026-09-07")));
    assert!(is_scheduled_on(&daily(), date("2026-09-08")));
}

#[test]
fn is_scheduled_on_schedules_a_weekday_habit_only_on_its_days() {
    assert!(is_scheduled_on(&mwf(), date("2026-09-07"))); // mon
    assert!(!is_scheduled_on(&mwf(), date("2026-09-08"))); // tue
    assert!(is_scheduled_on(&mwf(), date("2026-09-09"))); // wed
}

#[test]
fn is_scheduled_on_never_schedules_an_archived_habit() {
    let archived = parse_habit(
        "---\ntype: habit\nname: Read\narchived: true\n---\n",
        "read",
    )
    .unwrap();
    assert!(!is_scheduled_on(&archived, date("2026-09-08")));
}

#[test]
fn is_scheduled_on_never_schedules_a_habit_before_it_existed() {
    assert!(!is_scheduled_on(&daily(), date("2026-08-31")));
    assert!(is_scheduled_on(&daily(), date("2026-09-01")));
}

#[test]
fn consistency_counts_only_scheduled_days_so_a_weekday_habit_is_not_punished_for_the_weekend() {
    // Window: 09-07 mon .. 09-11 fri. Scheduled: mon, wed, fri. Completed: mon, wed.
    let result = consistency(
        &mwf(),
        &dates(&["2026-09-07", "2026-09-09"]),
        date("2026-09-11"),
        5,
    );
    assert_eq!(result.scheduled, 3);
    assert_eq!(result.completed, 2);
    assert!((result.rate - 2.0 / 3.0).abs() < 1e-9);
}

#[test]
fn consistency_returns_zero_rather_than_nan_when_nothing_was_scheduled() {
    let result = consistency(&mwf(), &HashSet::new(), date("2026-08-01"), 3);
    assert_eq!(result.scheduled, 0);
    assert_eq!(result.rate, 0.0);
}

#[test]
fn consistency_reports_one_entry_per_day_in_the_window_oldest_first() {
    let result = consistency(&daily(), &dates(&["2026-09-08"]), date("2026-09-08"), 3);
    let days: Vec<NaiveDate> = result.days.iter().map(|d| d.date).collect();
    assert_eq!(
        days,
        vec![date("2026-09-06"), date("2026-09-07"), date("2026-09-08")]
    );
    let completed: Vec<bool> = result.days.iter().map(|d| d.completed).collect();
    assert_eq!(completed, vec![false, false, true]);
}

#[test]
fn never_miss_twice_fires_only_after_a_missed_scheduled_day() {
    // Missed the 7th, today is the 8th and not yet done.
    assert!(should_nudge(
        &daily(),
        &dates(&["2026-09-06"]),
        date("2026-09-08")
    ));
}

#[test]
fn never_miss_twice_stays_silent_when_yesterday_was_done() {
    assert!(!should_nudge(
        &daily(),
        &dates(&["2026-09-07"]),
        date("2026-09-08")
    ));
}

#[test]
fn never_miss_twice_disappears_the_moment_today_is_completed() {
    let completed = dates(&["2026-09-06", "2026-09-08"]);
    assert!(!should_nudge(&daily(), &completed, date("2026-09-08")));
}

#[test]
fn never_miss_twice_stays_silent_on_a_day_the_habit_is_not_scheduled() {
    assert!(!should_nudge(&mwf(), &HashSet::new(), date("2026-09-08")));
}

#[test]
fn never_miss_twice_measures_the_previous_scheduled_day_not_merely_yesterday() {
    // For a Mon/Wed/Fri habit, the day before Monday the 7th is Friday the 4th.
    assert_eq!(
        previous_scheduled_day(&mwf(), date("2026-09-07")),
        Some(date("2026-09-04"))
    );
    assert_eq!(
        previous_scheduled_day(&daily(), date("2026-09-07")),
        Some(date("2026-09-06"))
    );
}
