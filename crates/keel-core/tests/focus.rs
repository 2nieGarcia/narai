//! Lock-in sessions, logged as durations under `## Focus` in the day's file (spec section 4).

use keel_core::daily::{FocusEntry, parse_daily};
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::{append_focus, locate_focus, new_daily_file, remove_focus, set_focus};
use keel_core::text::split_lines;
use keel_core::vault::{Vault, today_view};
use proptest::prelude::*;

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn entry(line_index: usize, minutes: u32, label: Option<&str>) -> FocusEntry {
    FocusEntry {
        line_index,
        minutes,
        label: label.map(Into::into),
        start: None,
    }
}

#[test]
fn parse_daily_reads_focus_entries_in_every_form_a_person_would_type() {
    let text = "# 2026-11-10\n\n## Focus\n- 50m — Write chapter 3\n- 25m\n* 10 min: email\n+ 5MIN\n- 1h\n    - 30m nested\n- not a session\n\n## Notes\n- 99m outside\n";
    let log = parse_daily(text, date("2026-11-10"));
    assert_eq!(
        log.focus,
        vec![
            entry(3, 50, Some("Write chapter 3")),
            entry(4, 25, None),
            entry(5, 10, Some("email")),
            entry(6, 5, None)
        ]
    );
}

#[test]
fn append_focus_creates_the_section_lazily_and_writes_the_one_conservative_form() {
    let text = new_daily_file(date("2026-11-10"));
    let first = append_focus(&text, 25, None, None);
    assert_eq!(first.text, "# 2026-11-10\n\n## Focus\n- 25m\n");
    let second = append_focus(&first.text, 50, Some(" Write chapter 3 "), None);
    assert_eq!(
        second.text,
        "# 2026-11-10\n\n## Focus\n- 25m\n- 50m — Write chapter 3\n"
    );
}

#[test]
fn append_focus_goes_after_the_last_session_even_when_other_sections_follow() {
    let text = "## Focus\r\n- 25m\r\n\r\n## Notes\r\nHi\r\n";
    assert_eq!(
        append_focus(text, 5, None, None).text,
        "## Focus\r\n- 25m\r\n- 5m\r\n\r\n## Notes\r\nHi\r\n"
    );
}

#[test]
fn append_focus_writes_nothing_for_zero_minutes() {
    assert!(!append_focus("## Focus\n", 0, None, None).changed);
}

#[test]
fn today_view_totals_each_of_the_last_seven_days() {
    let vault = Vault {
        days: vec![
            parse_daily("## Focus\n- 25m\n- 50m\n", date("2026-11-10")),
            parse_daily("## Focus\n- 90m\n", date("2026-11-08")),
            parse_daily("## Focus\n- 10m\n", date("2026-11-04")),
            parse_daily("## Focus\n- 99m\n", date("2026-11-03")),
        ],
        ..Vault::default()
    };
    assert_eq!(
        today_view(&vault, date("2026-11-10")).focus_week,
        [10, 0, 0, 0, 90, 0, 75]
    );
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

const LOG: &str = "# d

## Focus
- 25m
- 10 min — x
not a session

## Notes
- 9m
";

#[test]
fn locate_focus_finds_only_the_session_the_view_showed() {
    assert_eq!(locate_focus(LOG, 3, 25, None), Some(3));
    assert_eq!(locate_focus(LOG, 4, 10, Some("x")), Some(4));
    assert_eq!(locate_focus(LOG, 4, 10, None), None, "label changed");
    assert_eq!(locate_focus(LOG, 3, 26, None), None, "minutes changed");
    assert_eq!(locate_focus(LOG, 2, 25, None), None, "wrong index");
    assert_eq!(locate_focus(LOG, 5, 25, None), None, "not a session");
    assert_eq!(locate_focus(LOG, 8, 9, None), None, "outside ## Focus");
}

#[test]
fn set_focus_rewrites_in_writer_form_and_only_that_line() {
    let r = set_focus(LOG, 4, 15, Some("  x  y "));
    assert_eq!(r.text, LOG.replace("- 10 min — x", "- 15m — x y"));
    assert!(r.changed);
    assert!(!set_focus(LOG, 3, 25, None).changed);
    assert!(!set_focus(LOG, 3, 0, None).changed);
    assert_eq!(
        set_focus(
            "## Focus
- 5m
",
            1,
            6,
            None
        )
        .text,
        "## Focus
- 6m
"
    );
}

#[test]
fn remove_focus_drops_one_line() {
    assert_eq!(
        remove_focus(LOG, 3).text,
        LOG.replace(
            "- 25m
", ""
        )
    );
}

#[test]
fn today_view_lists_todays_sessions_with_their_lines() {
    let vault = Vault {
        days: vec![
            parse_daily(
                "## Focus
- 25m
- 5m — a
",
                date("2026-11-10"),
            ),
            parse_daily(
                "## Focus
- 90m
",
                date("2026-11-09"),
            ),
        ],
        ..Vault::default()
    };
    let log = today_view(&vault, date("2026-11-10")).focus_log;
    assert_eq!(log, vec![entry(1, 25, None), entry(2, 5, Some("a"))]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn append_focus_keeps_every_existing_line(lines in prop::collection::vec("[^\\r\\n]{0,12}", 0..12), minutes in 1u32..600) {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let result = append_focus(&text, minutes, Some("x"), None);
        let before: Vec<String> = split_lines(&text).lines.into_iter().map(|l| l.text).collect();
        let after: Vec<String> = split_lines(&result.text).lines.into_iter().map(|l| l.text).collect();
        // Every original line survives, in order, as a subsequence of the result.
        let mut rest = after.iter();
        prop_assert!(before.iter().all(|b| rest.any(|a| a == b)), "{:?} -> {:?}", text, result.text);
        let logged = format!("- {}m — x", minutes);
        prop_assert!(after.contains(&logged));
    }

    #[test]
    fn editing_or_deleting_a_session_changes_only_its_line(
        lines in prop::collection::vec("[^\r\n]{0,12}", 0..8),
        at in 0usize..9,
        minutes in 1u32..600,
    ) {
        let mut all = lines.clone();
        all.insert(at.min(all.len()), "- 7m — keep".to_string());
        let idx = at.min(lines.len());
        let text: String = all.iter().map(|l| format!("{l}
")).collect();
        let others = |t: &str, skip: usize| -> Vec<String> {
            split_lines(t).lines.into_iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, l)| l.text).collect()
        };
        let set = set_focus(&text, idx, minutes, Some("z"));
        prop_assert_eq!(others(&set.text, idx), others(&text, idx));
        prop_assert_eq!(split_lines(&set.text).lines[idx].text.clone(), format!("- {minutes}m — z"));
        let del = remove_focus(&text, idx);
        let got: Vec<String> = split_lines(&del.text).lines.into_iter().map(|l| l.text).collect();
        prop_assert_eq!(got.len() + 1, split_lines(&text).lines.len());
    }
}

fn with_start(mut e: FocusEntry, start: Option<&str>) -> FocusEntry {
    e.start = start.map(Into::into);
    e
}

#[test]
fn a_start_time_is_read_only_when_it_stands_alone_or_before_a_middle_dot() {
    let text = "## Focus\n- 25m — 21:46 · Thesis\n- 25m — 21:46\n- 25m — 9:00 standup\n- 25m — Thesis\n- 25m — 25:00 · x\n";
    let got = parse_daily(text, date("2026-11-10")).focus;
    assert_eq!(
        got,
        vec![
            with_start(entry(1, 25, Some("Thesis")), Some("21:46")),
            with_start(entry(2, 25, None), Some("21:46")),
            entry(3, 25, Some("9:00 standup")),
            entry(4, 25, Some("Thesis")),
            entry(5, 25, Some("25:00 · x")),
        ]
    );
}

#[test]
fn append_focus_writes_the_start_and_set_focus_keeps_it() {
    let a = append_focus("## Focus\n", 25, Some("X"), Some("07:05"));
    assert_eq!(a.text, "## Focus\n- 25m — 07:05 · X\n");
    let b = append_focus("## Focus\n", 25, None, Some("07:05"));
    assert_eq!(b.text, "## Focus\n- 25m — 07:05\n");
    assert_eq!(locate_focus(&a.text, 1, 25, Some("X")), Some(1));
    let s = set_focus(&a.text, 1, 30, Some("Y"));
    assert_eq!(s.text, "## Focus\n- 30m — 07:05 · Y\n");
    assert_eq!(
        set_focus(&a.text, 1, 30, None).text,
        "## Focus\n- 30m — 07:05\n"
    );
}

#[test]
fn a_label_that_would_read_as_a_start_time_is_spotted() {
    use keel_core::edits::label_reads_back;
    assert!(label_reads_back(Some("Thesis at 10:30"), None));
    assert!(label_reads_back(Some("10:30"), Some("09:00")));
    assert!(label_reads_back(None, None));
    assert!(!label_reads_back(Some("10:30"), None));
    assert!(!label_reads_back(Some("10:30 · call"), None));
}
