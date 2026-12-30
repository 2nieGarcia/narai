use keel_core::daily::{SectionName, find_section, parse_daily, split_note};
use keel_core::dates::{NaiveDate, Weekday, minutes_since, parse_iso_date, parse_time_of_day};
use keel_core::frontmatter::{Value, parse_frontmatter};
use keel_core::habit::{Habit, Schedule, find_duplicate_keys, parse_habit};
use keel_core::resolve::resolve_entries;
use keel_core::tasks::{DueFormat, extract_due, extract_tags, format_task_line, parse_tasks};
use keel_core::text::split_lines;
use proptest::prelude::*;

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn habit(text: &str, slug: &str) -> Habit {
    parse_habit(text, slug).unwrap()
}

fn note(name: &str, note: Option<&str>) -> (String, Option<String>) {
    (name.to_string(), note.map(str::to_string))
}

const READ_HABIT: &str = "---
type: habit
name: Read
identity: Someone who reads
frequency: daily
minimum: 2 pages
created: 2026-09-01
---

Cue: after the charger.
";

#[test]
fn parse_habit_reads_the_documented_fields() {
    let habit = habit(READ_HABIT, "read");
    assert_eq!(habit.name, "Read");
    assert_eq!(habit.slug, "read");
    assert_eq!(habit.minimum.as_deref(), Some("2 pages"));
    assert_eq!(habit.created, Some(date("2026-09-01")));
    assert!(!habit.archived);
    assert_eq!(habit.schedule, Schedule::Daily);
}

#[test]
fn parse_time_of_day_pads_valid_times_and_rejects_the_rest() {
    for (input, want) in [
        ("7:30", "07:30"),
        (" 07:30 ", "07:30"),
        ("23:59", "23:59"),
        ("00:00", "00:00"),
    ] {
        assert_eq!(parse_time_of_day(input).as_deref(), Some(want), "{input}");
    }
    for bad in ["24:00", "12:60", "7:5", "", "noon", "07:30:00", "-1:30"] {
        assert_eq!(parse_time_of_day(bad), None, "{bad}");
    }
}

#[test]
fn parse_habit_reads_time_quoted_or_bare_and_ignores_an_unreadable_one() {
    let with = |v: &str| {
        habit(
            &format!("---\ntype: habit\nname: Run\ntime: {v}\n---\n"),
            "run",
        )
    };
    assert_eq!(with("\"07:30\"").time.as_deref(), Some("07:30"));
    assert_eq!(with("7:30").time.as_deref(), Some("07:30"));
    assert_eq!(with("banana").time, None);
    assert_eq!(with("banana").name, "Run");
}

#[test]
fn parse_habit_ignores_files_that_are_not_habits_rather_than_misreading_them() {
    assert!(parse_habit("---\ntype: note\nname: Shopping\n---\n", "shopping").is_none());
    assert!(parse_habit("---\ntype: habit\n---\n", "nameless").is_none());
    assert!(parse_habit("just prose, no frontmatter\n", "prose").is_none());
}

#[test]
fn parse_habit_does_not_panic_on_malformed_yaml_so_a_half_synced_file_cannot_crash_a_scan() {
    assert!(parse_habit("---\ntype: habit\nname: [unclosed\n---\n", "broken").is_none());
}

#[test]
fn parse_habit_normalises_weekday_lists_into_calendar_order_and_drops_nonsense() {
    let habit = habit(
        "---\ntype: habit\nname: Exercise\ndays: [fri, mon, mon, blursday]\n---\n",
        "exercise",
    );
    assert_eq!(
        habit.schedule,
        Schedule::Days(vec![Weekday::Mon, Weekday::Fri])
    );
}

#[test]
fn parse_habit_prefers_days_over_frequency_when_a_file_specifies_both() {
    let habit = habit(
        "---\ntype: habit\nname: Exercise\nfrequency: daily\ndays: [wed]\n---\n",
        "exercise",
    );
    assert_eq!(habit.schedule, Schedule::Days(vec![Weekday::Wed]));
}

#[test]
fn frontmatter_keeps_a_date_a_string_rather_than_converting_it() {
    let fm = parse_frontmatter(&split_lines(READ_HABIT)).unwrap();
    assert_eq!(
        fm.data.get("created"),
        Some(&Value::Str("2026-09-01".to_string()))
    );
}

#[test]
fn find_duplicate_keys_flags_names_and_aliases_across_non_archived_habits() {
    let a = habit("---\ntype: habit\nname: Read\n---\n", "read");
    let b = habit("---\ntype: habit\nname: read\n---\n", "read2");
    let c = habit(
        "---\ntype: habit\nname: Study\naliases: [Read]\n---\n",
        "study",
    );
    assert_eq!(find_duplicate_keys(&[a.clone(), b]), vec!["read"]);
    assert_eq!(find_duplicate_keys(&[a.clone(), c]), vec!["read"]);
    // Archived habits are excluded, so retiring a habit frees its name.
    let archived = habit("---\ntype: habit\nname: Read\narchived: true\n---\n", "old");
    assert!(find_duplicate_keys(&[a, archived]).is_empty());
}

const DAILY: &str = "# 2026-09-08

## Habits
- [x] Read - 12 pages
- [ ] Exercise
- [x] Journalling

## Tasks
- [x] Write project notes

## Notes
Slept badly.

### Unknown subheading
Still part of Notes.
";

#[test]
fn parse_daily_reads_habit_and_task_entries() {
    let log = parse_daily(DAILY, date("2026-09-08"));
    let habits: Vec<(&str, bool)> = log
        .habits
        .iter()
        .map(|h| (h.raw_text.as_str(), h.done))
        .collect();
    assert_eq!(
        habits,
        vec![
            ("Read - 12 pages", true),
            ("Exercise", false),
            ("Journalling", true)
        ]
    );
    let tasks: Vec<&str> = log.tasks.iter().map(|t| t.raw_text.as_str()).collect();
    assert_eq!(tasks, vec!["Write project notes"]);
}

#[test]
fn parse_daily_treats_a_subheading_as_part_of_its_parent_section() {
    let log = parse_daily(DAILY, date("2026-09-08"));
    assert!(log.notes.contains("Slept badly."));
    assert!(log.notes.contains("Still part of Notes."));
}

#[test]
fn find_section_ends_a_section_at_the_next_heading_of_equal_or_shallower_level() {
    let doc = split_lines(DAILY);
    let habits = find_section(&doc, SectionName::Habits).unwrap();
    assert_eq!(doc.lines[habits.end_index].text, "## Tasks");
}

#[test]
fn parse_daily_reports_a_missing_section_as_no_data_rather_than_failing() {
    let log = parse_daily("# 2026-09-08\n", date("2026-09-08"));
    assert!(log.habits.is_empty());
    assert!(log.tasks.is_empty());
    assert_eq!(log.notes, "");
}

#[test]
fn parse_daily_ignores_nested_checkboxes_but_counts_every_top_level_marker_style() {
    let text = "## Habits\n- [x] A\n* [X] B\n+ [ ] C\n1. [ ] D\n    - [x] nested\n";
    let names: Vec<String> = parse_daily(text, date("2026-09-08"))
        .habits
        .into_iter()
        .map(|h| h.raw_text)
        .collect();
    assert_eq!(names, vec!["A", "B", "C", "D"]);
}

#[test]
fn parse_daily_matches_section_headings_case_insensitively_at_any_level() {
    let text = "# 2026-09-08\n#### HABITS\n- [x] Read\n";
    assert_eq!(parse_daily(text, date("2026-09-08")).habits.len(), 1);
}

#[test]
fn split_note_splits_a_trailing_note_from_the_habit_name() {
    assert_eq!(
        split_note("Read - 12 pages"),
        note("Read", Some("12 pages"))
    );
    assert_eq!(
        split_note("Read — 12 pages"),
        note("Read", Some("12 pages"))
    );
    assert_eq!(split_note("Read: 12 pages"), note("Read", Some("12 pages")));
}

#[test]
fn split_note_leaves_a_plain_name_alone() {
    assert_eq!(split_note("Read"), note("Read", None));
}

#[test]
fn resolve_matches_by_name_case_insensitively_with_or_without_a_note() {
    let habits = [habit("---\ntype: habit\nname: Read\n---\n", "read")];
    let log = parse_daily(
        "## Habits\n- [x] read\n- [x] Read - 12 pages\n",
        date("2026-09-08"),
    );
    let resolution = resolve_entries(&log.habits, &habits);
    assert!(resolution.orphans.is_empty());
    assert_eq!(resolution.matched.len(), 2);
    assert_eq!(resolution.matched[1].note.as_deref(), Some("12 pages"));
}

#[test]
fn resolve_matches_a_habit_whose_own_name_contains_a_dash_by_trying_the_full_text_first() {
    let habits = [habit("---\ntype: habit\nname: Sit - Stand\n---\n", "sit")];
    let log = parse_daily("## Habits\n- [x] Sit - Stand\n", date("2026-09-08"));
    let resolution = resolve_entries(&log.habits, &habits);
    assert!(resolution.orphans.is_empty());
    assert_eq!(resolution.matched[0].habit.name, "Sit - Stand");
    assert_eq!(resolution.matched[0].note, None);
}

#[test]
fn resolve_resolves_history_through_an_alias_after_a_rename() {
    let habits = [habit(
        "---\ntype: habit\nname: Meditate\naliases: [Meditation]\n---\n",
        "meditate",
    )];
    let log = parse_daily("## Habits\n- [x] Meditation\n", date("2026-09-08"));
    let resolution = resolve_entries(&log.habits, &habits);
    assert_eq!(resolution.matched[0].habit.name, "Meditate");
}

#[test]
fn resolve_reports_an_unmatched_line_as_an_orphan_instead_of_discarding_it() {
    let habits = [habit("---\ntype: habit\nname: Read\n---\n", "read")];
    let log = parse_daily("## Habits\n- [x] Journalling\n", date("2026-09-08"));
    let resolution = resolve_entries(&log.habits, &habits);
    assert!(resolution.matched.is_empty());
    let orphans: Vec<&str> = resolution.orphans.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(orphans, vec!["Journalling"]);
}

#[test]
fn extract_due_accepts_all_three_documented_due_date_forms() {
    assert_eq!(
        extract_due("Review finances (due 2026-09-12)"),
        ("Review finances".to_string(), Some(date("2026-09-12")))
    );
    assert_eq!(
        extract_due("Renew passport [due:: 2026-10-01]"),
        ("Renew passport".to_string(), Some(date("2026-10-01")))
    );
    assert_eq!(
        extract_due("Call the bank \u{1F4C5} 2026-09-30"),
        ("Call the bank".to_string(), Some(date("2026-09-30")))
    );
}

#[test]
fn extract_due_ignores_a_date_shaped_string_that_is_not_a_real_calendar_date() {
    assert_eq!(
        extract_due("Something (due 2026-02-30)"),
        ("Something (due 2026-02-30)".to_string(), None)
    );
}

#[test]
fn format_task_line_writes_exactly_one_form() {
    let due = Some(date("2026-09-12"));
    assert_eq!(
        format_task_line("Pay rent", due, DueFormat::Plain),
        "- [ ] Pay rent (due 2026-09-12)"
    );
    assert_eq!(
        format_task_line("Pay rent", due, DueFormat::Emoji),
        "- [ ] Pay rent \u{1F4C5} 2026-09-12"
    );
    assert_eq!(
        format_task_line("Pay rent", None, DueFormat::Plain),
        "- [ ] Pay rent"
    );
}

#[test]
fn parse_tasks_finds_tasks_under_any_heading_the_user_invents_and_skips_subtasks() {
    let text = "# Tasks\n- [ ] A\n\n## Someday\n- [ ] B\n    - [ ] not a task\n";
    let texts: Vec<String> = parse_tasks(text).into_iter().map(|t| t.text).collect();
    assert_eq!(texts, vec!["A", "B"]);
}

#[test]
fn minutes_since_wraps_past_midnight() {
    assert_eq!(minutes_since("09:00", "09:45"), Some(45));
    assert_eq!(minutes_since("23:30", "01:10"), Some(100));
    assert_eq!(minutes_since("09:00", "09:00"), Some(0));
    assert_eq!(minutes_since("noon", "09:00"), None);
    assert_eq!(minutes_since("09:00", ""), None);
}

#[test]
fn a_weekday_word_means_the_next_such_day_never_today() {
    use keel_core::dates::{Datelike, add_days, due_word};
    let names = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    // 2026-12-28 is a Monday.
    let monday = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    for t in 0..7 {
        let today = add_days(monday, t);
        for (i, name) in names.iter().enumerate() {
            for n in 3..=name.len() {
                let got = due_word(&name[..n], today).expect(name);
                assert_eq!(got.weekday().num_days_from_monday() as usize, i, "{name}");
                assert!(
                    (1..=7).contains(&(got - today).num_days()),
                    "{name} from {today}"
                );
            }
        }
    }
}

#[test]
fn due_words_take_tomorrow_across_a_month_end_and_plain_dates() {
    use keel_core::dates::{due_word, due_words};
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let today = day(2026, 11, 30);
    assert_eq!(due_word("today", today), Some(today));
    assert_eq!(due_word(" Tomorrow ", today), Some(day(2026, 12, 1)));
    assert_eq!(due_word("TMR", today), Some(day(2026, 12, 1)));
    assert_eq!(due_word("2027-01-05", today), Some(day(2027, 1, 5)));
    for not_a_day in ["monthly", "sunk", "mo", "2026-02-30", ""] {
        assert_eq!(due_word(not_a_day, today), None, "{not_a_day}");
    }
    assert!(due_words(today).contains(&("wedn".to_string(), day(2026, 12, 2))));
}

#[test]
fn extract_tags_reads_tags_the_way_obsidian_writes_them() {
    let cases: [(&str, &[&str]); 16] = [
        ("#quick call", &["quick"]),
        ("call #quick #waiting", &["quick", "waiting"]),
        ("call\t#quick", &["quick"]),
        ("#a#b", &["a"]),
        ("fix #81", &[]),
        ("#81b", &["81b"]),
        ("learn C#", &[]),
        ("see http://x.y/#frag", &[]),
        ("#\u{e9}cole", &["\u{e9}cole"]),
        ("#e\u{301}cole", &["e\u{301}cole"]),
        ("#school/math", &["school/math"]),
        ("#in_box-2", &["in_box-2"]),
        ("call #quick, then go", &["quick"]),
        ("a lone # sign", &[]),
        ("#Quick then #quick and #QUICK", &["Quick"]),
        ("#\u{c9}cole #\u{e9}cole", &["\u{c9}cole"]),
    ];
    for (text, tags) in cases {
        assert_eq!(extract_tags(text), tags, "{text}");
    }
}

#[test]
fn parse_tasks_reads_tags_on_either_side_of_every_due_form() {
    for due in [
        "(due 2026-09-12)",
        "\u{1F4C5} 2026-09-12",
        "[due:: 2026-09-12]",
    ] {
        let text = format!("- [ ] #a call {due} #b\n");
        let task = &parse_tasks(&text)[0];
        assert_eq!(task.tags, ["a", "b"], "{due}");
        assert_eq!(task.text, "#a call #b");
        assert_eq!(task.raw_text, format!("#a call {due} #b"));
        assert_eq!(task.due, Some(date("2026-09-12")));
    }
}

#[test]
fn a_done_task_keeps_its_tags_and_a_steps_tag_is_plain_text() {
    let tasks = parse_tasks("- [x] call #quick\n    - [ ] dial #later\n");
    assert_eq!(tasks[0].tags, ["quick"]);
    assert_eq!(tasks[0].steps[0].text, "dial #later");
}

proptest! {
    #[test]
    fn extract_tags_returns_only_written_tags(text in "[#a-zA-Z0-9\u{e9}_/ ,.()-]{0,60}") {
        for tag in extract_tags(&text) {
            prop_assert!(!tag.is_empty());
            prop_assert!(!tag.chars().all(char::is_numeric));
            let written = format!("#{tag}");
            prop_assert!(text.contains(&written));
        }
    }
}
