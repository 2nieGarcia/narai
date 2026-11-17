//! The read models the app renders: Today and Stats. Pure functions of the parsed vault and a
//! date the caller supplies.

use keel_core::daily::parse_daily;
use keel_core::dates::add_days;
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::habit::{Habit, parse_habit};
use keel_core::tasks::{DueFormat, parse_tasks};
use keel_core::vault::{
    Config, FocusDay, OrphanLine, Vault, habit_has_history, history_start, parse_config, stats,
    today_view,
};

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn habit(text: &str, slug: &str) -> Habit {
    parse_habit(text, slug).unwrap()
}

/// Today is Wednesday 2026-09-09. Read was done Mon and Tue; Exercise (Mon/Wed/Fri) was missed on
/// Monday; Meditate is archived but its alias still resolves; "Journalling" matches nothing.
fn vault() -> Vault {
    Vault {
        habits: vec![
            habit(
                "---\ntype: habit\nname: Read\nidentity: A reader\nminimum: 2 pages\ncreated: 2026-09-01\n---\n",
                "read",
            ),
            habit(
                "---\ntype: habit\nname: Exercise\ndays: [mon, wed, fri]\ncreated: 2026-09-01\n---\n",
                "exercise",
            ),
            habit(
                "---\ntype: habit\nname: Meditate\naliases: [Meditation]\narchived: true\n---\n",
                "meditate",
            ),
        ],
        days: vec![
            parse_daily(
                "## Habits\n- [x] Read - 5 pages\n- [x] Meditation\n- [x] Journalling\n",
                date("2026-09-08"),
            ),
            parse_daily(
                "## Habits\n- [x] Read\n- [ ] Exercise\n",
                date("2026-09-07"),
            ),
        ],
        tasks: parse_tasks(
            "# Tasks\n- [ ] Someday thing\n- [x] Done thing (due 2026-09-01)\n- [ ] Later (due 2026-09-20)\n- [ ] Overdue (due 2026-09-05)\n- [ ] Due today (due 2026-09-09)\n",
        ),
        ..Vault::default()
    }
}

#[test]
fn today_lists_only_non_archived_habits_scheduled_today_with_done_and_nudge() {
    let view = today_view(&vault(), date("2026-09-09"));
    let habits: Vec<(&str, bool, bool)> = view
        .habits
        .iter()
        .map(|h| (h.name.as_str(), h.done, h.nudge))
        .collect();
    // Read was done yesterday, so no nudge. Exercise missed Monday, its previous scheduled day.
    assert_eq!(
        habits,
        vec![("Read", false, false), ("Exercise", false, true)]
    );
    assert_eq!(view.habits[0].minimum.as_deref(), Some("2 pages"));
    assert_eq!(view.habits[0].identity.as_deref(), Some("A reader"));
}

#[test]
fn today_orders_timed_habits_first_earliest_first_then_untimed_in_file_order() {
    let mut vault = vault();
    vault.habits = vec![
        habit("---\ntype: habit\nname: A\n---\n", "a"),
        habit("---\ntype: habit\nname: B\ntime: \"21:00\"\n---\n", "b"),
        habit("---\ntype: habit\nname: C\n---\n", "c"),
        habit("---\ntype: habit\nname: D\ntime: \"07:30\"\n---\n", "d"),
    ];
    let view = today_view(&vault, date("2026-09-09"));
    let names: Vec<&str> = view.habits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["D", "B", "A", "C"]);
    assert_eq!(view.habits[0].time.as_deref(), Some("07:30"));
}

#[test]
fn today_marks_a_habit_done_once_todays_file_ticks_it_and_the_nudge_disappears() {
    let mut vault = vault();
    vault.days.push(parse_daily(
        "## Habits\n- [x] Exercise\n",
        date("2026-09-09"),
    ));
    let view = today_view(&vault, date("2026-09-09"));
    let exercise = view.habits.iter().find(|h| h.name == "Exercise").unwrap();
    assert!(exercise.done);
    assert!(!exercise.nudge);
}

#[test]
fn today_puts_open_tasks_due_by_today_first_then_other_open_tasks_then_done_ones() {
    let view = today_view(&vault(), date("2026-09-09"));
    let order: Vec<&str> = view.tasks.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(
        order,
        vec![
            "Overdue",
            "Due today",
            "Someday thing",
            "Later",
            "Done thing"
        ]
    );
}

#[test]
fn today_surfaces_orphan_lines_from_every_day_with_their_date() {
    let view = today_view(&vault(), date("2026-09-09"));
    assert_eq!(
        view.orphans,
        vec![OrphanLine {
            date: date("2026-09-08"),
            text: "Journalling".to_string()
        }]
    );
}

#[test]
fn today_surfaces_habit_names_that_collide() {
    let mut vault = vault();
    vault
        .habits
        .push(habit("---\ntype: habit\nname: read\n---\n", "read-again"));
    assert_eq!(
        today_view(&vault, date("2026-09-09")).duplicate_names,
        vec!["read"]
    );
}

#[test]
fn stats_give_each_non_archived_habit_a_thirty_day_consistency() {
    let stats = stats(&vault(), date("2026-09-09")).habits;
    let names: Vec<&str> = stats.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Read", "Exercise"]);

    let read = &stats[0].consistency;
    assert_eq!(read.days.len(), 30);
    // Created 09-01, so 9 scheduled days up to 09-09, of which 09-07 and 09-08 were done.
    assert_eq!((read.scheduled, read.completed), (9, 2));

    // Mon/Wed/Fri since Tue 09-01: 09-02, 09-04, 09-07, 09-09. None done.
    let exercise = &stats[1].consistency;
    assert_eq!((exercise.scheduled, exercise.completed), (4, 0));
}

#[test]
fn config_defaults_to_version_one_and_plain_due_dates() {
    assert_eq!(
        parse_config("Vault settings, no frontmatter.\n"),
        Some(Config::default())
    );
    assert_eq!(
        Config::default(),
        Config {
            format_version: 1,
            due_format: DueFormat::Plain
        }
    );
}

#[test]
fn config_reads_the_fixture_settings() {
    let fixture = "---\nformat_version: 1\ntask_date_format: plain\n---\n\nVault settings.\n";
    assert_eq!(parse_config(fixture), Some(Config::default()));
}

#[test]
fn config_reads_emoji_due_dates_and_a_newer_format_version() {
    let config = parse_config("---\nformat_version: 2\ntask_date_format: emoji\n---\n").unwrap();
    assert_eq!(
        config,
        Config {
            format_version: 2,
            due_format: DueFormat::Emoji
        }
    );
}

#[test]
fn config_that_cannot_be_read_is_reported_rather_than_guessed() {
    // A version we cannot read means we must not write, so this is not silently "version 1".
    assert_eq!(parse_config("---\nformat_version: two\n---\n"), None);
    assert_eq!(parse_config("---\nformat_version: [1\n---\n"), None);
}

#[test]
fn history_start_covers_the_stats_window_and_the_never_miss_twice_lookback() {
    let today = date("2026-09-30");
    // 30 days ending today, inclusive.
    assert_eq!(history_start(today), date("2026-09-01"));
    // The nudge looks back up to 14 days; loading less history would silently break it.
    assert!(history_start(today) <= add_days(today, -14));
}

#[test]
fn today_view_serialises_for_the_screen_with_iso_dates_and_snake_case_fields() {
    let json = serde_json::to_value(today_view(&vault(), date("2026-09-09"))).unwrap();
    assert_eq!(json["date"], "2026-09-09");
    assert_eq!(json["habits"][1]["name"], "Exercise");
    assert_eq!(json["habits"][1]["nudge"], true);
    assert_eq!(json["tasks"][0]["text"], "Overdue");
    assert_eq!(json["tasks"][0]["due"], "2026-09-05");
    assert_eq!(json["tasks"][0]["line_index"], 4);
    assert_eq!(json["orphans"][0]["text"], "Journalling");
    assert_eq!(json["duplicate_names"], serde_json::json!([]));
}

#[test]
fn stats_total_focus_per_day_this_week_from_monday_and_count_open_tasks() {
    let mut vault = vault();
    // Today is Wednesday 2026-09-09; Sunday the 6th belongs to last week.
    vault.days.push(parse_daily(
        "## Focus\n- 25m\n- 50m — deep work\n",
        date("2026-09-09"),
    ));
    vault
        .days
        .push(parse_daily("## Focus\n- 30m\n", date("2026-09-06")));
    let stats = stats(&vault, date("2026-09-09"));

    assert_eq!(stats.focus_days.len(), 30);
    assert_eq!(
        stats.focus_days[29],
        FocusDay {
            date: date("2026-09-09"),
            minutes: 75
        }
    );
    assert_eq!(
        stats.focus_days[26],
        FocusDay {
            date: date("2026-09-06"),
            minutes: 30
        }
    );
    assert_eq!(stats.week_minutes, 75);
    assert_eq!(stats.sessions, 3);
    assert_eq!(stats.open_tasks, 4);
    assert_eq!(stats.habits[0].created, Some(date("2026-09-01")));
}

#[test]
fn habit_has_history_counts_ticked_unticked_and_alias_lines() {
    let mut v = Vault::default();
    v.habits.push(habit(
        "---
type: habit
name: Read
aliases: [Reading]
---
",
        "read",
    ));
    v.habits.push(habit(
        "---
type: habit
name: Run
---
",
        "run",
    ));
    v.habits.push(habit(
        "---
type: habit
name: Swim
---
",
        "swim",
    ));
    v.days.push(parse_daily(
        "## Habits
- [x] Reading
- [ ] Run
",
        date("2026-09-06"),
    ));
    assert!(habit_has_history(&v, "read"), "ticked, via alias");
    assert!(habit_has_history(&v, "run"), "unticked line still counts");
    assert!(!habit_has_history(&v, "swim"));
}
