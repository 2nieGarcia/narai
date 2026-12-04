//! The most important tests in this repository.
//!
//! Section 9 of spec/FORMAT.md promises that applying a change touches the targeted line and
//! nothing else: line endings, BOM, trailing-newline convention, unknown headings, prose,
//! indentation and custom checkbox statuses all survive. These properties are what make it safe to
//! point the app at a folder the user also edits by hand and syncs across devices.

use std::collections::HashMap;

use keel_core::checkbox::parse_checkbox;
use keel_core::counters::Counter;
use keel_core::edits::{
    EditResult, append_task, bump_counter, move_entry, remove_line, remove_task, set_habit_done,
    set_line_done, set_task_text, task_entry,
};
use keel_core::tasks::DueFormat;
use keel_core::text::{join_lines, split_lines};
use proptest::prelude::*;

/// Lines that look like real vault content, mixed with arbitrary Unicode noise.
fn line_text() -> impl Strategy<Value = String> {
    let realistic = prop::sample::select(vec![
        "# 2026-09-08",
        "## Habits",
        "## Tasks",
        "## Notes",
        "### A subheading the app does not understand",
        "",
        "   ",
        "- [ ] Read",
        "- [x] Read - 12 pages",
        "* [X] Exercise",
        "+ [ ] Meditate",
        "1. [ ] Numbered habit",
        "- [/] In progress",
        "- [>] Deferred",
        "    - [ ] a nested subtask",
        "> a block quote",
        "---",
        "ordinary prose with a - dash",
        "| a | table |",
    ])
    .prop_map(str::to_string);
    let noise = prop::collection::vec(any::<char>(), 0..=16).prop_map(String::from_iter);
    // A generated line containing a newline would become two lines, which would make "same number
    // of lines" meaningless. Round-trip below is tested separately without this restriction.
    prop_oneof![3 => realistic, 1 => noise].prop_filter("no newline", |s| !s.contains('\n'))
}

fn document() -> impl Strategy<Value = String> {
    (
        any::<bool>(),
        prop::collection::vec(
            (line_text(), prop::sample::select(vec!["\n", "\r\n"])),
            1..=20,
        ),
        any::<bool>(),
    )
        .prop_map(|(bom, lines, trailing_newline)| {
            let mut text = if bom {
                "\u{FEFF}".to_string()
            } else {
                String::new()
            };
            let last = lines.len() - 1;
            for (i, (t, e)) in lines.iter().enumerate() {
                text.push_str(t);
                if i != last || trailing_newline {
                    text.push_str(e);
                }
            }
            text
        })
}

/// How many entries of `originals` are not present in `survivors`, respecting multiplicity.
fn count_missing(originals: &[String], survivors: &[String]) -> usize {
    let mut pool: HashMap<&str, usize> = HashMap::new();
    for s in survivors {
        *pool.entry(s).or_default() += 1;
    }
    let mut missing = 0;
    for o in originals {
        match pool.get_mut(o.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => missing += 1,
        }
    }
    missing
}

fn texts(text: &str) -> Vec<String> {
    split_lines(text)
        .lines
        .into_iter()
        .map(|l| l.text)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn split_join_round_trips_any_string_byte_for_byte(chars in prop::collection::vec(any::<char>(), 0..200)) {
        let text = String::from_iter(chars);
        prop_assert_eq!(join_lines(&split_lines(&text)), text);
    }

    #[test]
    fn split_join_round_trips_realistic_documents_byte_for_byte(text in document()) {
        prop_assert_eq!(join_lines(&split_lines(&text)), text);
    }

    #[test]
    fn set_habit_done_never_disturbs_an_unrelated_line(text in document(), done in any::<bool>()) {
        let before = split_lines(&text);
        let result = set_habit_done(&text, "Read", done);
        let after = split_lines(&result.text);

        prop_assert_eq!(after.bom, before.bom);
        if !result.changed {
            prop_assert_eq!(result.text, text);
            return Ok(());
        }

        // Only insertions or a single in-place toggle are permitted.
        prop_assert!(after.lines.len() >= before.lines.len());
        // At most one original line may have changed (the toggled checkbox).
        prop_assert!(count_missing(&texts(&text), &texts(&result.text)) <= 1);
    }

    #[test]
    fn append_task_inserts_one_line_and_keeps_every_existing_byte(text in document()) {
        let result = append_task(&text, "A new task", None, DueFormat::Plain);
        prop_assert!(result.changed);
        prop_assert!(
            is_one_line_inserted(&text, &result.text, "- [ ] A new task"),
            "before {:?}\nafter  {:?}", text, result.text
        );
    }
}

/// `after` is `before` with `line` inserted at a line boundary, byte for byte. At the end of a
/// file without a final newline, the old last line gains the one line ending that separates it
/// from the new one, which is the only byte allowed to appear besides the new line itself.
fn is_one_line_inserted(before: &str, after: &str, line: &str) -> bool {
    after.match_indices(line).any(|(at, _)| {
        let (head, rest) = after.split_at(at);
        let tail = &rest[line.len()..];
        let in_middle = ["\r\n", "\n"].iter().any(|ending| {
            tail.strip_prefix(ending).is_some_and(|tail| {
                let starts_a_line = head.is_empty() || head.ends_with('\n') || head == "\u{FEFF}";
                starts_a_line && format!("{head}{tail}") == before
            })
        });
        let at_end = tail.is_empty()
            && !before.ends_with('\n')
            && head
                .strip_prefix(before)
                .is_some_and(|junction| ["\n", "\r\n"].contains(&junction));
        in_middle || at_end
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(800))]

    #[test]
    fn set_task_text_changes_only_the_text_of_the_targeted_line(
        text in document(),
        raw_index in any::<usize>(),
    ) {
        let before = split_lines(&text);
        prop_assume!(!before.lines.is_empty());
        let target = raw_index % before.lines.len();

        let result = set_task_text(&text, target, "Renamed");
        let after = split_lines(&result.text);

        prop_assert_eq!(after.bom, before.bom);
        prop_assert_eq!(after.lines.len(), before.lines.len());
        for i in 0..before.lines.len() {
            if i != target {
                prop_assert_eq!(&after.lines[i], &before.lines[i]);
            }
        }
        prop_assert_eq!(after.lines[target].ending, before.lines[target].ending);
        if result.changed {
            let box_before = parse_checkbox(&before.lines[target].text).unwrap();
            let box_after = parse_checkbox(&after.lines[target].text).unwrap();
            prop_assert_eq!(box_after.status, box_before.status);
            prop_assert_eq!(box_after.indent, box_before.indent);
            prop_assert_eq!(box_after.marker, box_before.marker);
            prop_assert_eq!(box_after.text, "Renamed");
        }
    }

    #[test]
    fn set_line_done_changes_at_most_the_targeted_line_and_only_its_status(
        text in document(),
        raw_index in any::<usize>(),
        done in any::<bool>(),
    ) {
        let before = split_lines(&text);
        prop_assume!(!before.lines.is_empty());
        let target = raw_index % before.lines.len();

        let result = set_line_done(&text, target, done);
        let after = split_lines(&result.text);

        prop_assert_eq!(after.bom, before.bom);
        prop_assert_eq!(after.lines.len(), before.lines.len());
        for i in 0..before.lines.len() {
            if i != target {
                prop_assert_eq!(&after.lines[i], &before.lines[i]);
            }
        }

        // The target keeps its ending, and differs only inside the brackets.
        let b = &before.lines[target];
        let a = &after.lines[target];
        prop_assert_eq!(a.ending, b.ending);

        if !result.changed {
            prop_assert_eq!(&a.text, &b.text);
            return Ok(());
        }

        let box_before = parse_checkbox(&b.text).unwrap();
        let box_after = parse_checkbox(&a.text).unwrap();
        prop_assert_eq!(box_after.indent, box_before.indent);
        prop_assert_eq!(box_after.marker, box_before.marker);
        prop_assert_eq!(box_after.gap, box_before.gap);
        prop_assert_eq!(box_after.pad, box_before.pad);
        prop_assert_eq!(box_after.text, box_before.text);
        prop_assert_eq!(box_after.done, done);
    }
}

#[test]
fn split_join_round_trips_the_pathological_cases_exactly() {
    let cases = [
        "",
        "\n",
        "\r\n",
        "no trailing newline",
        "\u{FEFF}# BOM first\n",
        "mixed\r\nendings\nhere\r\n",
        "lone \r carriage return stays inline\n",
        "trailing spaces   \n",
        "\n\n\n",
    ];
    for text in cases {
        assert_eq!(join_lines(&split_lines(text)), text);
    }
}

#[test]
fn set_line_done_is_a_no_op_on_lines_that_are_not_checkboxes() {
    let text = "# Title\nprose\n\n> quote\n";
    for i in 0..4 {
        let result = set_line_done(text, i, true);
        assert!(!result.changed);
        assert_eq!(result.text, text);
    }
}

#[test]
fn set_line_done_leaves_a_custom_status_alone_when_asked_to_mark_not_done() {
    // `/` already means "not done"; flattening it to a space would destroy the user's intent.
    let text = "- [/] Half finished\n";
    assert_eq!(
        set_line_done(text, 0, false),
        EditResult {
            text: text.to_string(),
            changed: false
        }
    );
    assert_eq!(set_line_done(text, 0, true).text, "- [x] Half finished\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn remove_task_drops_exactly_the_entry_span(text in document(), raw_index in any::<usize>()) {
        let before = split_lines(&text);
        prop_assume!(!before.lines.is_empty());
        let target = raw_index % before.lines.len();
        let entry = task_entry(&text, target);
        let result = remove_task(&text, target);
        if entry.is_empty() {
            prop_assert!(!result.changed);
            prop_assert_eq!(result.text, text);
            return Ok(());
        }
        let mut expected = before.clone();
        expected.lines.drain(target..target + entry.len());
        // Compare bytes, not a re-parse: a stray U+FEFF that becomes the first character after the
        // removal reads back as a byte-order mark, though every byte is exactly right.
        prop_assert_eq!(result.text, join_lines(&expected));
    }

    #[test]
    fn remove_line_drops_exactly_that_line(text in document(), raw_index in any::<usize>()) {
        let before = split_lines(&text);
        prop_assume!(!before.lines.is_empty());
        let target = raw_index % before.lines.len();
        let mut expected = before.clone();
        expected.lines.remove(target);
        prop_assert_eq!(remove_line(&text, target).text, join_lines(&expected));
    }
}

/// A stray U+FEFF at the start of a later line must survive the removal of the lines before it.
#[test]
fn removing_the_first_line_keeps_a_stray_bom_that_follows() {
    let text = "- [ ] Read\n\u{feff}\n# 2026-09-08\n";
    assert_eq!(remove_line(text, 0).text, "\u{feff}\n# 2026-09-08\n");
    assert_eq!(remove_task(text, 0).text, "\u{feff}\n# 2026-09-08\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn move_entry_only_permutes_whole_entries(
        text in document(),
        raw_index in any::<usize>(),
        to in 0usize..8,
    ) {
        let before = split_lines(&text);
        prop_assume!(!before.lines.is_empty());
        let target = raw_index % before.lines.len();
        let entry = task_entry(&text, target);
        let result = move_entry(&text, target, to);
        if entry.is_empty() {
            prop_assert!(!result.changed);
            prop_assert_eq!(result.text, text);
            return Ok(());
        }
        let mut after = split_lines(&result.text);
        // A stray U+FEFF moved to the very start reads back as a byte-order mark, but it is still
        // that line's own text: put it back before comparing.
        if after.bom && !before.bom {
            after.bom = false;
            if let Some(first) = after.lines.first_mut() {
                first.text.insert(0, '﻿');
            }
        }
        prop_assert_eq!(after.bom, before.bom);
        prop_assert_eq!(after.lines.len(), before.lines.len());
        // A newline is never dropped: only a file that lacked one may still lack it.
        prop_assert!(
            !after.lines.last().is_some_and(|l| l.ending.is_empty())
                || before.lines.last().is_some_and(|l| l.ending.is_empty())
        );
        // The result is the rest of the lines, in their old order, with the whole entry
        // somewhere inside.
        let mut rest = texts(&text);
        rest.drain(target..target + entry.len());
        let got: Vec<String> = after.lines.iter().map(|l| l.text.clone()).collect();
        let n = entry.len();
        let ok = (0..=got.len() - n).any(|s| {
            got[s..s + n] == entry[..] && {
                let mut r = got.clone();
                r.drain(s..s + n);
                r == rest
            }
        });
        prop_assert!(ok);
    }
}

/// Moving the first task below a stray U+FEFF line keeps every byte; the U+FEFF just ends up first.
#[test]
fn moving_the_first_task_past_a_stray_bom_keeps_the_bytes() {
    let text = "- [ ] Read
﻿
- [ ] Write
";
    assert_eq!(
        move_entry(text, 0, 1).text,
        "﻿
- [ ] Write
- [ ] Read
"
    );
}

fn water_counter() -> Counter {
    Counter {
        slug: "water".into(),
        name: "Water".into(),
        aliases: vec![],
        unit: None,
        step: 1000,
        quick: vec![],
        target: None,
        created: None,
        archived: false,
    }
}

fn is_heading(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

fn is_counter_heading(line: &str) -> bool {
    is_heading(line)
        && line
            .trim()
            .trim_start_matches('#')
            .trim()
            .eq_ignore_ascii_case("counters")
}

fn is_list_like(line: &str) -> bool {
    line.trim_start().starts_with(['-', '*', '+'])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn bump_counter_changes_exactly_the_matching_line_and_nothing_else(
        prefix in prop::collection::vec(line_text(), 0..=6),
        mid in prop::collection::vec(line_text(), 0..=4),
        suffix in prop::collection::vec(line_text(), 0..=4),
    ) {
        // A heading or a list item inside the section would end it or read as another count line,
        // so keep the section body to inert surrounding text; the prefix and suffix stay arbitrary.
        let prefix: Vec<String> = prefix.into_iter().filter(|l| !is_counter_heading(l)).collect();
        let mid: Vec<String> = mid.into_iter().filter(|l| !is_heading(l) && !is_list_like(l)).collect();

        let mut text = String::new();
        for l in &prefix {
            text.push_str(l);
            text.push('\n');
        }
        text.push_str("## Counters\n");
        for l in &mid {
            text.push_str(l);
            text.push('\n');
        }
        text.push_str("- Water: 6\n");
        for l in &suffix {
            text.push_str(l);
            text.push('\n');
        }

        let target = prefix.len() + 1 + mid.len();
        let before = split_lines(&text);
        let result = bump_counter(&text, &water_counter(), 2000);
        let after = split_lines(&result.text);

        prop_assert!(result.changed);
        prop_assert_eq!(after.bom, before.bom);
        prop_assert_eq!(after.lines.len(), before.lines.len());
        for i in 0..before.lines.len() {
            if i != target {
                prop_assert_eq!(&after.lines[i], &before.lines[i], "line {} disturbed", i);
            }
        }
        prop_assert_eq!(after.lines[target].ending, before.lines[target].ending);
        prop_assert_eq!(&after.lines[target].text, "- Water: 8");
    }
}
