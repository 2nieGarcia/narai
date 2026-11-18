//! A task's steps: indented checkboxes directly under it (spec section 5).

use keel_core::edits::{add_steps, locate_step, remove_line};
use keel_core::tasks::{Step, parse_tasks};

fn step(text: &str, done: bool, line_index: usize) -> Step {
    Step {
        text: text.to_string(),
        done,
        line_index,
    }
}

#[test]
fn parse_tasks_reads_indented_checkboxes_as_that_tasks_steps() {
    let text = "# Tasks\n- [ ] Write essay\n    - [x] Open the doc\n    - [ ] Write one sentence\n  notes, not a step\n- [ ] Call bank\n";
    let tasks = parse_tasks(text);
    assert_eq!(
        tasks[0].steps,
        vec![
            step("Open the doc", true, 2),
            step("Write one sentence", false, 3)
        ]
    );
    assert!(tasks[1].steps.is_empty());
}

#[test]
fn add_steps_goes_after_existing_steps_with_their_indent_and_line_ending() {
    let text = "- [ ] Write essay\r\n\t- [ ] Open the doc\r\n- [ ] Call bank\r\n";
    let result = add_steps(
        text,
        0,
        &["Pick a title".into(), "  ".into(), "Write\none line".into()],
    );
    assert_eq!(
        result.text,
        "- [ ] Write essay\r\n\t- [ ] Open the doc\r\n\t- [ ] Pick a title\r\n\t- [ ] Write one line\r\n- [ ] Call bank\r\n"
    );
}

#[test]
fn add_steps_indents_four_spaces_when_a_task_has_none_yet_and_skips_empty_input() {
    let result = add_steps("- [ ] Call bank\n", 0, &["Find the number".into()]);
    assert_eq!(result.text, "- [ ] Call bank\n    - [ ] Find the number\n");
    assert!(!add_steps("- [ ] Call bank\n", 0, &[" ".into()]).changed);
    assert!(
        !add_steps("# Tasks\n", 0, &["x".into()]).changed,
        "not a task line"
    );
}

#[test]
fn locate_step_finds_the_step_under_its_own_task_even_if_another_task_has_the_same_step() {
    let text = "- [ ] A\n    - [ ] Open the doc\n- [ ] B\n    - [ ] Open the doc\n";
    assert_eq!(locate_step(text, 2, "B", "Open the doc"), Some(3));
    // The view's line numbers are stale (a task was added on top): still found by text.
    let moved = format!("- [ ] New\n{text}");
    assert_eq!(locate_step(&moved, 2, "B", "Open the doc"), Some(4));
    assert_eq!(locate_step(text, 2, "B", "Missing"), None);
}

#[test]
fn remove_line_on_a_step_keeps_the_task_and_other_steps() {
    let text = "- [ ] Write essay
    - [x] Open the doc
    - [ ] Pick a title
- [ ] Call bank
";
    let result = remove_line(text, 1);
    assert!(result.changed);
    assert_eq!(
        result.text,
        "- [ ] Write essay
    - [ ] Pick a title
- [ ] Call bank
"
    );
    assert!(!remove_line(text, 9).changed);
}
