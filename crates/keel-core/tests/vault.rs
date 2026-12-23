//! End-to-end checks against the golden fixture vault on disk, plus conflict-artifact detection.
//!
//! The fixtures are hand-written Markdown, exactly as a user would type them. If a change to the
//! parser breaks a file a human wrote by hand, that is a regression regardless of what the unit
//! tests say.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use keel_core::conflicts::{ConflictFile, ConflictSource, detect_conflict, is_conflict_file};
use keel_core::daily::parse_daily;
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::set_habit_done;
use keel_core::habit::{Habit, parse_habit};
use keel_core::resolve::resolve_entries;
use keel_core::schedule::{consistency, is_scheduled_on};
use keel_core::tasks::parse_tasks;

fn vault(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/vault")
        .join(path)
}

fn read(path: &str) -> String {
    fs::read_to_string(vault(path)).unwrap()
}

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn load_habits() -> Vec<Habit> {
    let mut names: Vec<String> = fs::read_dir(vault("habits"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".md"))
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|f| parse_habit(&read(&format!("habits/{f}")), f.trim_end_matches(".md")))
        .collect()
}

fn find<'a>(habits: &'a [Habit], name: &str) -> &'a Habit {
    habits.iter().find(|h| h.name == name).unwrap()
}

#[test]
fn fixture_loads_exactly_the_files_that_are_habits() {
    let mut names: Vec<String> = load_habits().into_iter().map(|h| h.name).collect();
    names.sort();
    // not-a-habit.md has `type: note` and must be ignored, never treated as a habit.
    assert_eq!(names, vec!["Exercise", "Meditate", "Read"]);
}

#[test]
fn fixture_reads_a_day_written_by_hand() {
    let log = parse_daily(&read("daily/2026-09-08.md"), date("2026-09-08"));
    let habits: Vec<&str> = log.habits.iter().map(|h| h.raw_text.as_str()).collect();
    assert_eq!(habits, vec!["Read - 12 pages", "Exercise", "Journalling"]);
    let tasks: Vec<&str> = log.tasks.iter().map(|t| t.raw_text.as_str()).collect();
    assert_eq!(tasks, vec!["Write project notes", "Review finances"]);
    assert!(
        log.notes
            .contains("This must survive every edit untouched.")
    );
}

#[test]
fn fixture_resolves_that_day_against_the_habit_definitions_surfacing_the_orphan() {
    let habits = load_habits();
    let log = parse_daily(&read("daily/2026-09-08.md"), date("2026-09-08"));
    let resolution = resolve_entries(&log.habits, &habits);

    let matched: Vec<&str> = resolution
        .matched
        .iter()
        .map(|m| m.habit.name.as_str())
        .collect();
    assert_eq!(matched, vec!["Read", "Exercise"]);
    assert_eq!(resolution.matched[0].note.as_deref(), Some("12 pages"));
    // "Journalling" has no definition. It is reported, not discarded.
    let orphans: Vec<&str> = resolution.orphans.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(orphans, vec!["Journalling"]);
}

#[test]
fn fixture_reads_tasks_including_both_due_date_dialects_the_fixture_uses() {
    let tasks = parse_tasks(&read("tasks.md"));
    let texts: Vec<&str> = tasks.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "Review finances",
            "Write project notes",
            "Renew passport",
            "Learn to sail"
        ]
    );
    assert_eq!(tasks[0].due, Some(date("2026-09-12")));
    assert_eq!(tasks[2].due, Some(date("2026-10-01")));
    assert!(tasks[1].done);
}

#[test]
fn fixture_computes_consistency_across_the_recorded_days() {
    let habits = load_habits();
    let read_habit = find(&habits, "Read");

    let mut completed = HashSet::new();
    for day in ["2026-09-07", "2026-09-08"] {
        let log = parse_daily(&read(&format!("daily/{day}.md")), date(day));
        for m in resolve_entries(&log.habits, &habits).matched {
            if m.entry.done && m.habit.name == "Read" {
                completed.insert(date(day));
            }
        }
    }

    let result = consistency(read_habit, &completed, date("2026-09-08"), 2);
    assert_eq!(result.scheduled, 2);
    assert_eq!(result.completed, 2);
    assert_eq!(result.rate, 1.0);
}

#[test]
fn fixture_treats_an_archived_habit_as_unscheduled_but_still_resolvable_through_its_alias() {
    let habits = load_habits();
    let meditate = find(&habits, "Meditate");
    assert!(meditate.archived);
    assert!(!is_scheduled_on(meditate, date("2026-09-08")));

    let log = parse_daily("## Habits\n- [x] Meditation\n", date("2026-09-08"));
    let resolution = resolve_entries(&log.habits, std::slice::from_ref(meditate));
    assert_eq!(resolution.matched[0].habit.name, "Meditate");
}

#[test]
fn fixture_edits_a_real_day_without_disturbing_the_prose_or_the_unknown_subheading() {
    let original = read("daily/2026-09-08.md");
    let result = set_habit_done(&original, "Exercise", true);

    assert!(result.changed);
    assert!(result.text.contains("- [x] Exercise"));
    assert!(
        result
            .text
            .contains("### A subheading the app does not understand")
    );
    assert!(
        result
            .text
            .contains("Slept badly, kept it to the minimum version.")
    );

    // Exactly one line differs.
    let before: Vec<&str> = original.split('\n').collect();
    let after: Vec<&str> = result.text.split('\n').collect();
    assert_eq!(after.len(), before.len());
    let changed: Vec<&str> = before
        .iter()
        .zip(&after)
        .filter(|(b, a)| b != a)
        .map(|(b, _)| *b)
        .collect();
    assert_eq!(changed, vec!["- [ ] Exercise"]);
}

#[test]
fn conflicts_recognise_the_copies_each_sync_tool_leaves_behind() {
    assert_eq!(
        detect_conflict("2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md", false),
        Some(ConflictFile {
            file_name: "2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md".to_string(),
            source: ConflictSource::Syncthing,
            original_name: Some("2026-09-08.md".to_string()),
        })
    );

    assert_eq!(
        detect_conflict("tasks (conflicted copy antonio 2026-09-08).md", false).map(|c| c.source),
        Some(ConflictSource::Dropbox)
    );

    // Nextcloud's form is a special case of Dropbox's, so it must not be swallowed by it.
    assert_eq!(
        detect_conflict("tasks (conflicted copy 2026-09-08 141530).md", false),
        Some(ConflictFile {
            file_name: "tasks (conflicted copy 2026-09-08 141530).md".to_string(),
            source: ConflictSource::Nextcloud,
            original_name: Some("tasks.md".to_string()),
        })
    );
}

#[test]
fn conflicts_only_treat_a_onedrive_style_suffix_as_a_conflict_inside_daily() {
    assert!(is_conflict_file("2026-09-08-DESKTOP-A1B2C3.md", true));
    // Elsewhere the same shape is just a filename a user chose.
    assert!(!is_conflict_file("my-notes-about-things.md", false));
}

#[test]
fn conflicts_leave_ordinary_vault_files_alone() {
    for name in ["2026-09-08.md", "tasks.md", "read.md", "habits.config.md"] {
        assert!(!is_conflict_file(name, true), "{name}");
    }
}

#[test]
fn onedrive_copies_with_a_windows_pc_name_are_conflicts_anywhere() {
    use keel_core::conflicts::detect_conflict;
    for (copy, original) in [
        ("tasks-DESKTOP-4F7K2QX.md", "tasks.md"),
        ("read-LAPTOP-AB12CD3.md", "read.md"),
    ] {
        let found = detect_conflict(copy, false).expect(copy);
        assert_eq!(found.original_name.as_deref(), Some(original));
    }
    // Names a person would choose stay theirs.
    for own in ["Work-Home.md", "Work-DESKTOP.md", "desktop-setup.md"] {
        assert!(detect_conflict(own, false).is_none(), "{own}");
    }
}
