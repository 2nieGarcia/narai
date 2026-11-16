//! Moving task entries between files (spec section 5.1): read an entry, remove it, append it.

use keel_core::edits::{append_entry, append_task, remove_task, task_entry};
use keel_core::tasks::DueFormat;

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn task_entry_has_the_task_its_steps_and_wrapped_text() {
    let text = "# Tasks\n- [ ] one\n    - [x] step a\n    - [ ] step b\n  wrapped\n- [ ] two\n";
    assert_eq!(
        task_entry(text, 1),
        lines(&[
            "- [ ] one",
            "    - [x] step a",
            "    - [ ] step b",
            "  wrapped"
        ])
    );
    assert_eq!(task_entry(text, 5), lines(&["- [ ] two"]));
}

#[test]
fn task_entry_is_empty_for_anything_but_a_top_level_task() {
    let text = "# Tasks\n- [ ] one\n    - [x] step\nprose\n";
    assert!(task_entry(text, 0).is_empty());
    assert!(task_entry(text, 2).is_empty());
    assert!(task_entry(text, 3).is_empty());
    assert!(task_entry(text, 99).is_empty());
}

#[test]
fn remove_task_takes_only_its_entry() {
    let text = "# Tasks\n\n- [ ] one\n    - [ ] step\n- [ ] two\nnotes\n";
    let r = remove_task(text, 2);
    assert!(r.changed);
    assert_eq!(r.text, "# Tasks\n\n- [ ] two\nnotes\n");
}

#[test]
fn remove_task_keeps_every_other_byte_in_a_crlf_file() {
    let text = "\u{FEFF}# Tasks\r\n- [ ] one\r\n  wrapped\r\n- [x] two\n- [ ] three\r\n";
    let r = remove_task(text, 1);
    assert_eq!(r.text, "\u{FEFF}# Tasks\r\n- [x] two\n- [ ] three\r\n");
}

#[test]
fn removing_the_last_entry_leaves_the_previous_line_whole() {
    assert_eq!(remove_task("a\n- [ ] x", 1).text, "a\n");
    assert_eq!(remove_task("- [ ] x\n", 0).text, "");
}

#[test]
fn remove_task_on_a_non_task_is_unchanged() {
    let text = "# Tasks\n- [ ] one\n    - [ ] step\n";
    for i in [0, 2, 40] {
        let r = remove_task(text, i);
        assert!(!r.changed);
        assert_eq!(r.text, text);
    }
}

#[test]
fn append_entry_into_an_empty_file() {
    let r = append_entry("", &lines(&["- [ ] a", "    - [ ] s"]));
    assert!(r.changed);
    assert_eq!(r.text, "- [ ] a\n    - [ ] s\n");
}

#[test]
fn append_entry_into_a_file_with_only_a_heading() {
    let r = append_entry("# Math\n", &lines(&["- [ ] a"]));
    assert_eq!(r.text, "# Math\n- [ ] a\n");
}

#[test]
fn append_entry_goes_after_the_last_task_and_its_steps() {
    let text = "# Tasks\n- [ ] one\n    - [ ] step\n\n## Notes\n";
    let r = append_entry(text, &lines(&["- [ ] two", "    - [x] s2"]));
    assert_eq!(
        r.text,
        "# Tasks\n- [ ] one\n    - [ ] step\n- [ ] two\n    - [x] s2\n\n## Notes\n"
    );
}

#[test]
fn append_entry_lands_where_append_task_would() {
    let text = "# T\r\n- [ ] one\r\n  more\r\nprose\r\n";
    let one = append_entry(text, &lines(&["- [ ] new"])).text;
    let two = append_task(text, "new", None, DueFormat::Plain).text;
    assert_eq!(one, two);
}

#[test]
fn append_entry_with_nothing_is_unchanged() {
    assert!(!append_entry("# T\n", &[]).changed);
}
