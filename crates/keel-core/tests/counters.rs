//! The write path for counters: `bump_counter`, `new_counter_file` and `update_counter_file`.
//!
//! `delta` to `bump_counter` is in milli (thousandths), the same unit every amount uses: one whole
//! unit is 1000.

use keel_core::counters::Counter;
use keel_core::dates::parse_iso_date;
use keel_core::edits::{CounterFields, bump_counter, new_counter_file, update_counter_file};

fn counter() -> Counter {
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

fn with_unit(unit: &str) -> Counter {
    Counter {
        unit: Some(unit.into()),
        ..counter()
    }
}

#[test]
fn bump_counter_creates_the_section_when_missing() {
    let text = "# 2026-12-04\n\n## Notes\nHello.\n";
    let result = bump_counter(text, &counter(), 3000);
    assert!(result.changed);
    assert_eq!(
        result.text,
        "# 2026-12-04\n\n## Notes\nHello.\n\n## Counters\n- Water: 3\n"
    );
}

#[test]
fn bump_counter_inserts_after_other_items_in_an_existing_section() {
    let text = "## Counters\n- Coffee: 2\n- Made: 5\n";
    let result = bump_counter(text, &counter(), 4000);
    assert_eq!(
        result.text,
        "## Counters\n- Coffee: 2\n- Made: 5\n- Water: 4\n"
    );
}

#[test]
fn bump_counter_increments_an_existing_line_in_place() {
    let text = "## Counters\n- Water: 6\n";
    let result = bump_counter(text, &counter(), 2000);
    assert_eq!(result.text, "## Counters\n- Water: 8\n");
}

#[test]
fn bump_counter_handles_fractional_deltas() {
    let text = "## Counters\n- Water: 1.5\n";
    let result = bump_counter(text, &counter(), 250);
    assert_eq!(result.text, "## Counters\n- Water: 1.75\n");
}

#[test]
fn bump_counter_floors_at_zero_and_keeps_the_line() {
    let text = "## Counters\n- Water: 1\n";
    let result = bump_counter(text, &counter(), -5000);
    assert_eq!(result.text, "## Counters\n- Water: 0\n");
    // A further negative bump is a no-op write but keeps the line as "0".
    let again = bump_counter(&result.text, &counter(), -1);
    assert!(!again.changed);
    assert_eq!(again.text, "## Counters\n- Water: 0\n");
}

#[test]
fn a_reset_writes_zero_on_its_own_line_only() {
    let text =
        "## Habits\n- [x] Read\n\n## Counters\n- Water: 80\n- Coffee: 2\n\n## Notes\nHello.\n";
    // The page sends JavaScript's -Number.MAX_SAFE_INTEGER as the reset delta.
    let result = bump_counter(text, &counter(), -9_007_199_254_740_991);
    assert!(result.changed);
    assert_eq!(
        result.text,
        "## Habits\n- [x] Read\n\n## Counters\n- Water: 0\n- Coffee: 2\n\n## Notes\nHello.\n"
    );
}

#[test]
fn bump_counter_does_not_add_a_line_for_a_non_positive_delta() {
    let text = "## Counters\n- Coffee: 2\n";
    for delta in [0, -1, -100000] {
        let result = bump_counter(text, &counter(), delta);
        assert!(!result.changed);
        assert_eq!(result.text, text);
    }
}

#[test]
fn bump_counter_keeps_crlf_line_endings() {
    let text = "# d\r\n\r\n## Counters\r\n- Water: 6\r\n";
    let result = bump_counter(text, &counter(), 1000);
    assert_eq!(result.text, "# d\r\n\r\n## Counters\r\n- Water: 7\r\n");
}

#[test]
fn bump_counter_writes_the_unit_after_the_number() {
    let text = "## Counters\n- Water: 3 glasses\n";
    let result = bump_counter(text, &with_unit("glasses"), 1000);
    assert_eq!(result.text, "## Counters\n- Water: 4 glasses\n");
}

#[test]
fn bump_counter_matches_by_alias() {
    let text = "## Counters\n- H2O: 2\n";
    let mut c = counter();
    c.aliases = vec!["H2O".into()];
    let result = bump_counter(text, &c, 1000);
    assert_eq!(result.text, "## Counters\n- Water: 3\n");
}

#[test]
fn bump_counter_reports_no_change_when_the_value_is_already_the_writer_form() {
    let text = "## Counters\n- Water: 6\n";
    let result = bump_counter(text, &counter(), 0);
    assert!(!result.changed);
    assert_eq!(result.text, text);
}

#[test]
fn new_counter_file_writes_a_counter_the_parser_reads_back() {
    let text = new_counter_file(&CounterFields {
        name: "Calories".into(),
        unit: Some("kcal".into()),
        step: Some(100000),
        quick: vec![250000, 500000],
        target: Some(2000000),
        created: parse_iso_date("2026-12-04").unwrap(),
    });
    assert_eq!(
        text,
        "---\ntype: counter\nname: Calories\nunit: kcal\nstep: 100\nquick: [250, 500]\ntarget: 2000\ncreated: 2026-12-04\n---\n"
    );
}

#[test]
fn new_counter_file_skips_empty_fields() {
    let text = new_counter_file(&CounterFields {
        name: "Water".into(),
        unit: None,
        step: None,
        quick: vec![],
        target: None,
        created: parse_iso_date("2026-12-04").unwrap(),
    });
    assert_eq!(
        text,
        "---\ntype: counter\nname: Water\ncreated: 2026-12-04\n---\n"
    );
}

const COUNTER: &str = "---\ntype: counter\nname: Water\nunit: glasses\nstep: 1\ncreated: 2026-12-01\n---\n\nBody, untouched.\n";

fn fields(
    name: &str,
    unit: Option<&str>,
    step: Option<u64>,
    quick: Vec<u64>,
    target: Option<u64>,
) -> CounterFields {
    CounterFields {
        name: name.into(),
        unit: unit.map(Into::into),
        step,
        quick,
        target,
        created: parse_iso_date("2026-12-01").unwrap(),
    }
}

#[test]
fn update_counter_file_keeps_history_matching_by_adding_the_old_name_as_an_alias() {
    let result = update_counter_file(COUNTER, &fields("H2O", Some("glasses"), None, vec![], None));
    assert!(result.changed);
    assert!(result.text.contains("name: H2O\n"), "{}", result.text);
    assert!(
        result.text.contains("aliases: [Water]\n"),
        "{}",
        result.text
    );
    assert!(
        result.text.contains("created: 2026-12-01\n")
            && result.text.ends_with("\nBody, untouched.\n"),
        "{}",
        result.text
    );
}

#[test]
fn update_counter_file_touches_only_changed_fields() {
    let result = update_counter_file(
        COUNTER,
        &fields(
            "Water",
            Some("glasses"),
            Some(100000),
            vec![250000],
            Some(2000000),
        ),
    );
    assert_eq!(
        result.text,
        "---\ntype: counter\nname: Water\nunit: glasses\nstep: 100\ncreated: 2026-12-01\nquick: [250]\ntarget: 2000\n---\n\nBody, untouched.\n"
    );
}

#[test]
fn update_counter_file_removes_fields_set_to_none() {
    let result = update_counter_file(COUNTER, &fields("Water", None, None, vec![], None));
    assert_eq!(
        result.text,
        "---\ntype: counter\nname: Water\ncreated: 2026-12-01\n---\n\nBody, untouched.\n"
    );
}

#[test]
fn update_counter_file_with_nothing_changed_writes_nothing() {
    assert!(
        !update_counter_file(
            COUNTER,
            &fields("Water", Some("glasses"), Some(1000), vec![], None)
        )
        .changed
    );
}
