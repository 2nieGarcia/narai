//! Reordering and re-dating: unit cases. The "only whole entries move" property is in
//! preservation.rs.

use keel_core::dates::parse_iso_date;
use keel_core::edits::{move_entry, move_step, set_task_due};
use keel_core::tasks::DueFormat;

fn d(s: &str) -> Option<keel_core::dates::NaiveDate> {
    parse_iso_date(s)
}

const TASKS: &str = "# Tasks\n- [ ] a\n    - [ ] a1\n- [ ] b\n\n- [x] c\n";

#[test]
fn move_entry_carries_steps_and_lands_at_the_index() {
    let r = move_entry(TASKS, 1, 2);
    assert_eq!(
        r.text,
        "# Tasks\n- [ ] b\n\n- [x] c\n- [ ] a\n    - [ ] a1\n"
    );
    assert!(r.changed);
    let r = move_entry(TASKS, 5, 0);
    assert_eq!(
        r.text,
        "# Tasks\n- [x] c\n- [ ] a\n    - [ ] a1\n- [ ] b\n\n"
    );
}

#[test]
fn move_entry_clamps_and_ignores_no_ops() {
    assert_eq!(
        move_entry(TASKS, 3, 99).text,
        "# Tasks\n- [ ] a\n    - [ ] a1\n\n- [x] c\n- [ ] b\n"
    );
    assert!(!move_entry(TASKS, 1, 0).changed);
    assert!(!move_entry(TASKS, 3, 1).changed);
    assert!(!move_entry(TASKS, 2, 0).changed, "a step is not a task");
    assert!(!move_entry(TASKS, 0, 0).changed, "a heading is not a task");
}

#[test]
fn move_entry_keeps_a_missing_final_newline_at_the_end() {
    assert_eq!(
        move_entry("- [ ] a\n- [ ] b", 0, 1).text,
        "- [ ] b\n- [ ] a"
    );
    assert_eq!(
        move_entry("- [ ] a\r\n- [ ] b", 1, 0).text,
        "- [ ] b\r\n- [ ] a"
    );
}

#[test]
fn due_is_added_changed_and_removed_in_both_formats() {
    let plain = "  * [/]  Write it up\n";
    let r = set_task_due(plain, 0, d("2026-09-12"), DueFormat::Plain);
    assert_eq!(r.text, "  * [/]  Write it up (due 2026-09-12)\n");
    let r = set_task_due(&r.text, 0, d("2026-10-01"), DueFormat::Plain);
    assert_eq!(r.text, "  * [/]  Write it up (due 2026-10-01)\n");
    let r = set_task_due(&r.text, 0, None, DueFormat::Plain);
    assert_eq!(r.text, plain);

    let r = set_task_due("- [ ] Pay\n", 0, d("2026-09-12"), DueFormat::Emoji);
    assert_eq!(r.text, "- [ ] Pay \u{1F4C5} 2026-09-12\n");
    let r = set_task_due(&r.text, 0, d("2026-09-13"), DueFormat::Emoji);
    assert_eq!(r.text, "- [ ] Pay \u{1F4C5} 2026-09-13\n");
    let r = set_task_due(&r.text, 0, None, DueFormat::Emoji);
    assert_eq!(r.text, "- [ ] Pay\n");
}

#[test]
fn due_no_ops() {
    let t = "- [ ] Pay (due 2026-09-12)\n- [ ] Rest\n";
    assert!(!set_task_due(t, 0, d("2026-09-12"), DueFormat::Emoji).changed);
    assert!(!set_task_due(t, 1, None, DueFormat::Plain).changed);
    assert!(!set_task_due(t, 9, d("2026-09-12"), DueFormat::Plain).changed);
    assert!(!set_task_due("# Tasks\n", 0, d("2026-09-12"), DueFormat::Plain).changed);
}

const STEPS: &str = "- [ ] t\n    - [ ] s1\n    - [x] s2\n    - [ ] s3\n- [ ] u\n    - [ ] x\n";

#[test]
fn move_step_reorders_only_inside_its_task() {
    assert_eq!(
        move_step(STEPS, 0, 3, 0).text,
        "- [ ] t\n    - [ ] s3\n    - [ ] s1\n    - [x] s2\n- [ ] u\n    - [ ] x\n"
    );
    assert_eq!(
        move_step(STEPS, 0, 1, 99).text,
        "- [ ] t\n    - [x] s2\n    - [ ] s3\n    - [ ] s1\n- [ ] u\n    - [ ] x\n"
    );
    assert!(!move_step(STEPS, 0, 2, 1).changed);
    assert!(!move_step(STEPS, 0, 5, 0).changed, "step of another task");
    assert!(!move_step(STEPS, 0, 0, 1).changed, "the task is not a step");
}
