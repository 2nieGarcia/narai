use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::{
    EditResult, append_task, locate_task, new_daily_file, set_habit_done, set_task_done,
    set_task_text,
};
use keel_core::tasks::{DueFormat, parse_tasks};

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn unchanged(text: &str) -> EditResult {
    EditResult {
        text: text.to_string(),
        changed: false,
    }
}

const DAILY: &str = "# 2026-09-08\n\n## Habits\n- [ ] Read\n- [ ] Exercise\n\n## Notes\nHello.\n";

#[test]
fn set_habit_done_toggles_an_existing_entry_in_place() {
    let on = set_habit_done(DAILY, "Read", true);
    assert!(on.changed);
    assert_eq!(
        on.text,
        "# 2026-09-08\n\n## Habits\n- [x] Read\n- [ ] Exercise\n\n## Notes\nHello.\n"
    );

    let off = set_habit_done(&on.text, "Read", false);
    assert_eq!(off.text, DAILY);
}

#[test]
fn set_habit_done_reports_no_change_when_the_state_already_matches() {
    assert_eq!(set_habit_done(DAILY, "Read", false), unchanged(DAILY));
}

#[test]
fn set_habit_done_matches_an_entry_that_carries_a_note_and_keeps_the_note() {
    let result = set_habit_done("## Habits\n- [x] Read - 12 pages\n", "Read", false);
    assert_eq!(result.text, "## Habits\n- [ ] Read - 12 pages\n");
}

#[test]
fn set_habit_done_adds_a_missing_entry_to_the_end_of_an_existing_section() {
    let result = set_habit_done(DAILY, "Meditate", true);
    assert_eq!(
        result.text,
        "# 2026-09-08\n\n## Habits\n- [ ] Read\n- [ ] Exercise\n- [x] Meditate\n\n## Notes\nHello.\n"
    );
}

#[test]
fn set_habit_done_creates_the_section_when_the_day_has_none_yet() {
    let result = set_habit_done(&new_daily_file(date("2026-09-08")), "Read", true);
    assert_eq!(result.text, "# 2026-09-08\n\n## Habits\n- [x] Read\n");
}

#[test]
fn set_habit_done_does_not_write_anything_to_untick_a_habit_that_was_never_recorded() {
    let text = new_daily_file(date("2026-09-08"));
    assert_eq!(set_habit_done(&text, "Read", false), unchanged(&text));
}

#[test]
fn set_habit_done_keeps_crlf_files_on_crlf_when_inserting() {
    let crlf = "# 2026-09-08\r\n\r\n## Habits\r\n- [ ] Read\r\n";
    let result = set_habit_done(crlf, "Meditate", true);
    assert_eq!(
        result.text,
        "# 2026-09-08\r\n\r\n## Habits\r\n- [ ] Read\r\n- [x] Meditate\r\n"
    );
    assert!(!result.text.replace("\r\n", "").contains('\n'));
}

#[test]
fn set_habit_done_keeps_a_file_that_ends_without_a_newline_ending_without_one() {
    let result = set_habit_done("# 2026-09-08", "Read", true);
    assert_eq!(result.text, "# 2026-09-08\n\n## Habits\n- [x] Read");
}

#[test]
fn set_habit_done_preserves_a_leading_byte_order_mark() {
    let result = set_habit_done("\u{FEFF}## Habits\n- [ ] Read\n", "Read", true);
    assert_eq!(result.text, "\u{FEFF}## Habits\n- [x] Read\n");
}

#[test]
fn append_task_appends_after_the_last_task_without_disturbing_its_subtasks() {
    let text =
        "# Tasks\n\n- [ ] A\n\n## Someday\n- [ ] Learn to sail\n    - [ ] Read about knots\n";
    let result = append_task(text, "Pay rent", Some(date("2026-09-12")), DueFormat::Plain);
    assert_eq!(
        result.text,
        "# Tasks\n\n- [ ] A\n\n## Someday\n- [ ] Learn to sail\n    - [ ] Read about knots\n- [ ] Pay rent (due 2026-09-12)\n"
    );
}

#[test]
fn append_task_appends_to_a_file_with_no_tasks_at_all() {
    let result = append_task("# Tasks\n", "First task", None, DueFormat::Plain);
    assert_eq!(result.text, "# Tasks\n- [ ] First task\n");
}

#[test]
fn append_task_refuses_to_add_an_empty_task() {
    assert_eq!(
        append_task("# Tasks\n", "   ", None, DueFormat::Plain),
        unchanged("# Tasks\n")
    );
}

#[test]
fn append_task_round_trips_through_the_parser() {
    let result = append_task(
        "# Tasks\n",
        "Call the bank",
        Some(date("2026-09-30")),
        DueFormat::Emoji,
    );
    let tasks = parse_tasks(&result.text);
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].text, "Call the bank");
    assert_eq!(tasks[0].due, Some(date("2026-09-30")));
    assert!(!tasks[0].done);
}

#[test]
fn set_task_done_flips_the_box_in_place_and_never_moves_the_line() {
    let result = set_task_done("# Tasks\n- [ ] A\n- [ ] B\n- [ ] C\n", 2, true);
    assert_eq!(result.text, "# Tasks\n- [ ] A\n- [x] B\n- [ ] C\n");
}

#[test]
fn new_daily_file_is_just_a_title_so_unused_days_leave_no_scaffolding() {
    assert_eq!(new_daily_file(date("2026-09-08")), "# 2026-09-08\n");
}

#[test]
fn locate_task_finds_the_task_where_the_view_last_saw_it() {
    assert_eq!(locate_task("- [ ] A\n- [ ] B\n", 1, "B"), Some(1));
}

#[test]
fn locate_task_follows_a_task_that_moved_because_lines_were_added_above_it() {
    // Another device added a task at the top since the view was rendered.
    assert_eq!(
        locate_task("- [ ] New\n- [ ] A\n- [ ] B\n", 1, "B"),
        Some(2)
    );
}

#[test]
fn locate_task_refuses_to_guess_when_the_task_is_gone_or_ambiguous() {
    assert_eq!(locate_task("- [ ] A\n", 0, "B"), None);
    // Line 2 is now C, and two lines read B: ticking either could be the wrong one.
    assert_eq!(locate_task("- [ ] B\n- [ ] B\n- [ ] C\n", 2, "B"), None);
    // A nested subtask with the same text is not the task.
    assert_eq!(locate_task("- [ ] A\n    - [ ] B\n", 1, "B"), None);
}

#[test]
fn set_task_text_rewrites_only_the_text_keeping_marker_status_spacing_and_ending() {
    let result = set_task_text(
        "# Tasks\r\n* [/]  Old wording\r\n",
        1,
        "New wording (due 2026-09-12)",
    );
    assert_eq!(
        result.text,
        "# Tasks\r\n* [/]  New wording (due 2026-09-12)\r\n"
    );
    assert!(result.changed);
}

#[test]
fn set_task_text_refuses_empty_text_and_lines_that_are_not_checkboxes() {
    assert_eq!(set_task_text("- [ ] A\n", 0, "   "), unchanged("- [ ] A\n"));
    assert_eq!(set_task_text("# Tasks\n", 0, "B"), unchanged("# Tasks\n"));
    assert_eq!(set_task_text("- [ ] A\n", 0, " A "), unchanged("- [ ] A\n"));
}

#[test]
fn append_task_finishes_a_crlf_cut_short_instead_of_leaving_a_stray_carriage_return() {
    // An interrupted sync can leave a CRLF file ending in a lone `\r`.
    let result = append_task("# Tasks\r\n- [ ] A\r", "B", None, DueFormat::Plain);
    assert_eq!(result.text, "# Tasks\r\n- [ ] A\r\n- [ ] B");
}

#[test]
fn text_from_the_screen_never_becomes_more_than_one_line() {
    let task = append_task(
        "# Tasks\n",
        "Buy milk\n- [x] injected",
        None,
        DueFormat::Plain,
    );
    assert_eq!(task.text, "# Tasks\n- [ ] Buy milk - [x] injected\n");

    let habit = set_habit_done("## Habits\n", "Read\r\n## Notes", true);
    assert_eq!(habit.text, "## Habits\n- [x] Read ## Notes\n");

    let renamed = set_task_text("- [ ] A\n", 0, "B\nC");
    assert_eq!(renamed.text, "- [ ] B C\n");
}
