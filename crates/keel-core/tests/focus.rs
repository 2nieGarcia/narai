//! Lock-in sessions, logged as durations under `## Focus` in the day's file (spec section 4).

use keel_core::daily::{FocusEntry, parse_daily};
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::{append_focus, new_daily_file};
use keel_core::text::split_lines;
use keel_core::vault::{Vault, today_view};
use proptest::prelude::*;

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn entry(minutes: u32, label: Option<&str>) -> FocusEntry {
    FocusEntry {
        minutes,
        label: label.map(Into::into),
    }
}

#[test]
fn parse_daily_reads_focus_entries_in_every_form_a_person_would_type() {
    let text = "# 2026-11-10\n\n## Focus\n- 50m — Write chapter 3\n- 25m\n* 10 min: email\n+ 5MIN\n- 1h\n    - 30m nested\n- not a session\n\n## Notes\n- 99m outside\n";
    let log = parse_daily(text, date("2026-11-10"));
    assert_eq!(
        log.focus,
        vec![
            entry(50, Some("Write chapter 3")),
            entry(25, None),
            entry(10, Some("email")),
            entry(5, None)
        ]
    );
}

#[test]
fn append_focus_creates_the_section_lazily_and_writes_the_one_conservative_form() {
    let text = new_daily_file(date("2026-11-10"));
    let first = append_focus(&text, 25, None);
    assert_eq!(first.text, "# 2026-11-10\n\n## Focus\n- 25m\n");
    let second = append_focus(&first.text, 50, Some(" Write chapter 3 "));
    assert_eq!(
        second.text,
        "# 2026-11-10\n\n## Focus\n- 25m\n- 50m — Write chapter 3\n"
    );
}

#[test]
fn append_focus_goes_after_the_last_session_even_when_other_sections_follow() {
    let text = "## Focus\r\n- 25m\r\n\r\n## Notes\r\nHi\r\n";
    assert_eq!(
        append_focus(text, 5, None).text,
        "## Focus\r\n- 25m\r\n- 5m\r\n\r\n## Notes\r\nHi\r\n"
    );
}

#[test]
fn append_focus_writes_nothing_for_zero_minutes() {
    assert!(!append_focus("## Focus\n", 0, None).changed);
}

#[test]
fn today_view_totals_todays_focus_minutes() {
    let vault = Vault {
        days: vec![
            parse_daily("## Focus\n- 25m\n- 50m — deep work\n", date("2026-11-10")),
            parse_daily("## Focus\n- 90m\n", date("2026-11-09")),
        ],
        ..Vault::default()
    };
    assert_eq!(today_view(&vault, date("2026-11-10")).focus_minutes, 75);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn append_focus_keeps_every_existing_line(lines in prop::collection::vec("[^\\r\\n]{0,12}", 0..12), minutes in 1u32..600) {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let result = append_focus(&text, minutes, Some("x"));
        let before: Vec<String> = split_lines(&text).lines.into_iter().map(|l| l.text).collect();
        let after: Vec<String> = split_lines(&result.text).lines.into_iter().map(|l| l.text).collect();
        // Every original line survives, in order, as a subsequence of the result.
        let mut rest = after.iter();
        prop_assert!(before.iter().all(|b| rest.any(|a| a == b)), "{:?} -> {:?}", text, result.text);
        let logged = format!("- {}m — x", minutes);
        prop_assert!(after.contains(&logged));
    }
}
