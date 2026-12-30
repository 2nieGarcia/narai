//! Writing habit files: new files, and line-level frontmatter edits that never re-serialise YAML.

use keel_core::dates::{NaiveDate, Weekday, parse_iso_date};
use keel_core::edits::{
    HabitFields, habit_slug, new_habit_file, set_cue, set_frontmatter_field, update_habit_file,
};
use keel_core::frontmatter::{Value, parse_frontmatter, yaml_list, yaml_scalar};
use keel_core::habit::{Schedule, parse_habit};
use keel_core::text::split_lines;
use proptest::prelude::*;

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn read_back(yaml: &str) -> Option<Value> {
    let doc = format!("---\nk: {yaml}\n---\n");
    parse_frontmatter(&split_lines(&doc))?
        .data
        .get("k")
        .cloned()
}

#[test]
fn yaml_scalar_writes_plain_text_plainly_and_quotes_only_what_yaml_would_misread() {
    assert_eq!(yaml_scalar("Read"), "Read");
    assert_eq!(yaml_scalar("2 pages"), "2 pages");
    assert_eq!(yaml_scalar("Read: 10 pages"), "\"Read: 10 pages\"");
    assert_eq!(yaml_scalar("true"), "\"true\"");
    assert_eq!(yaml_scalar("#1 habit"), "\"#1 habit\"");
    assert_eq!(yaml_scalar("say \"hi\""), "say \"hi\"");
    assert_eq!(yaml_scalar("\"quoted\""), "\"\\\"quoted\\\"\"");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn yaml_scalar_reads_back_as_the_same_text(text in "[^\\r\\n]{1,24}") {
        prop_assume!(!text.trim().is_empty());
        let clean: String = text.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
        prop_assume!(!clean.trim().is_empty());
        prop_assert_eq!(read_back(&yaml_scalar(&clean)), Some(Value::Str(clean.trim().to_string())));
    }

    #[test]
    fn yaml_list_reads_back_as_the_same_items(items in prop::collection::vec("[^\\r\\n]{1,12}", 1..4)) {
        let items: Vec<String> = items
            .iter()
            .map(|i| i.chars().filter(|c| *c == '\t' || !c.is_control()).collect::<String>().trim().to_string())
            .filter(|i| !i.is_empty())
            .collect();
        prop_assume!(!items.is_empty());
        let expected = Value::List(items.iter().map(|i| Value::Str(i.clone())).collect());
        prop_assert_eq!(read_back(&yaml_list(&items)), Some(expected));
    }
}

#[test]
fn new_habit_file_writes_a_habit_the_parser_reads_back_with_the_cue_in_the_body() {
    let text = new_habit_file(&HabitFields {
        name: "Read: fiction".into(),
        identity: Some("Someone who reads".into()),
        minimum: Some("2 pages".into()),
        time: Some("07:30".into()),
        days: Some(vec![Weekday::Mon, Weekday::Fri]),
        created: date("2026-11-10"),
        cue: Some("After I put my phone on the charger".into()),
        goal: None,
    });
    let habit = parse_habit(&text, "read").unwrap();
    assert_eq!(habit.name, "Read: fiction");
    assert_eq!(habit.identity.as_deref(), Some("Someone who reads"));
    assert_eq!(habit.minimum.as_deref(), Some("2 pages"));
    assert_eq!(habit.time.as_deref(), Some("07:30"));
    assert!(text.contains("\ntime: \"07:30\"\n"), "{text}");
    assert_eq!(
        habit.schedule,
        Schedule::Days(vec![Weekday::Mon, Weekday::Fri])
    );
    assert_eq!(habit.created, Some(date("2026-11-10")));
    assert!(
        text.ends_with("\nAfter I put my phone on the charger\n"),
        "{text}"
    );
    assert!(text.contains("days: [mon, fri]\n"), "{text}");
}

#[test]
fn new_habit_file_writes_daily_when_no_days_are_chosen_and_skips_empty_fields() {
    let text = new_habit_file(&HabitFields {
        name: "Walk".into(),
        identity: None,
        minimum: None,
        time: None,
        days: None,
        created: date("2026-11-10"),
        cue: None,
        goal: None,
    });
    assert_eq!(
        text,
        "---\ntype: habit\nname: Walk\nfrequency: daily\ncreated: 2026-11-10\n---\n"
    );
}

const HABIT: &str = "---\r\ntype: habit\r\n# my own comment\r\nname: Read\r\ncolour: \"blue\"   # unknown key\r\ndays:\r\n  - mon\r\n  - wed\r\n---\r\n\r\nMy notes, untouched.\r\n";

#[test]
fn set_frontmatter_field_replaces_only_that_keys_line_and_keeps_comments_and_unknown_keys() {
    let result = set_frontmatter_field(HABIT, "name", Some("Study"));
    assert!(result.changed);
    assert_eq!(result.text, HABIT.replace("name: Read", "name: Study"));
}

#[test]
fn set_frontmatter_field_replaces_a_block_list_with_its_continuation_lines() {
    let result = set_frontmatter_field(HABIT, "days", Some("[fri]"));
    assert_eq!(
        result.text,
        HABIT.replace("days:\r\n  - mon\r\n  - wed\r\n", "days: [fri]\r\n")
    );
}

#[test]
fn set_frontmatter_field_adds_a_missing_key_before_the_closing_delimiter() {
    let result = set_frontmatter_field(HABIT, "archived", Some("true"));
    assert_eq!(
        result.text,
        HABIT.replace("  - wed\r\n---", "  - wed\r\narchived: true\r\n---")
    );
}

#[test]
fn set_frontmatter_field_removes_a_key_when_given_none() {
    let result = set_frontmatter_field(HABIT, "days", None);
    assert_eq!(
        result.text,
        HABIT.replace("days:\r\n  - mon\r\n  - wed\r\n", "")
    );
    assert!(!set_frontmatter_field(HABIT, "minimum", None).changed);
}

#[test]
fn set_frontmatter_field_leaves_files_without_frontmatter_and_unchanged_values_alone() {
    assert!(!set_frontmatter_field("Just prose.\n", "name", Some("X")).changed);
    assert!(!set_frontmatter_field(HABIT, "name", Some("Read")).changed);
}

const READ: &str = "---\ntype: habit\nname: Read\nfrequency: daily\nminimum: 2 pages\nmood: calm\n---\n\nCue: after coffee.\n";

fn fields(name: &str, minimum: Option<&str>, days: Option<Vec<Weekday>>) -> HabitFields {
    HabitFields {
        name: name.into(),
        identity: None,
        minimum: minimum.map(Into::into),
        time: None,
        days,
        created: date("2026-11-10"),
        cue: Some("after coffee.".into()),
        goal: None,
    }
}

#[test]
fn update_habit_file_keeps_history_matching_by_adding_the_old_name_as_an_alias() {
    let result = update_habit_file(READ, &fields("Study", Some("2 pages"), None));
    let habit = parse_habit(&result.text, "read").unwrap();
    assert_eq!(habit.name, "Study");
    assert_eq!(habit.aliases, vec!["Read"]);
    assert!(
        result.text.contains("mood: calm\n") && result.text.ends_with("\nCue: after coffee.\n")
    );
    assert!(
        !result.text.contains("created"),
        "edits never add fields the form did not change"
    );

    // Renaming back drops the name from aliases, or the habit would collide with itself.
    let back = update_habit_file(&result.text, &fields("Read", Some("2 pages"), None));
    assert_eq!(
        parse_habit(&back.text, "read").unwrap().aliases,
        vec!["Study"]
    );
}

#[test]
fn update_habit_file_switches_schedule_and_clears_emptied_fields() {
    let weekdays = update_habit_file(READ, &fields("Read", None, Some(vec![Weekday::Tue])));
    let habit = parse_habit(&weekdays.text, "read").unwrap();
    assert_eq!(habit.schedule, Schedule::Days(vec![Weekday::Tue]));
    assert_eq!(habit.minimum, None);
    assert!(!weekdays.text.contains("frequency"));

    let daily = update_habit_file(&weekdays.text, &fields("Read", None, None));
    assert_eq!(
        parse_habit(&daily.text, "read").unwrap().schedule,
        Schedule::Daily
    );
    assert!(!daily.text.contains("days:"));
}

#[test]
fn update_habit_file_with_nothing_changed_writes_nothing() {
    assert!(!update_habit_file(READ, &fields("Read", Some("2 pages"), None)).changed);
}

#[test]
fn update_habit_file_adds_changes_and_removes_the_time_touching_only_that_line() {
    let timed = |t: &str| HabitFields {
        time: Some(t.into()),
        ..fields("Read", Some("2 pages"), None)
    };
    let added = update_habit_file(READ, &timed("07:30"));
    assert_eq!(
        added.text,
        READ.replace("mood: calm\n", "mood: calm\ntime: \"07:30\"\n")
    );
    let changed = update_habit_file(&added.text, &timed("21:05"));
    assert_eq!(changed.text, added.text.replace("07:30", "21:05"));
    assert!(!update_habit_file(&added.text, &timed("07:30")).changed);
    let removed = update_habit_file(&changed.text, &fields("Read", Some("2 pages"), None));
    assert_eq!(removed.text, READ);
}

#[test]
fn habit_slug_is_a_readable_unique_file_name() {
    assert_eq!(habit_slug("Read: Fiction!", &[]), "read-fiction");
    assert_eq!(
        habit_slug("Read fiction", &["read-fiction".into()]),
        "read-fiction-2"
    );
    assert_eq!(habit_slug("??", &[]), "habit");
    assert_eq!(habit_slug("Café au lait", &[]), "café-au-lait");
}

const HEAD: &str = "---\ntype: habit\nname: Read\n---\n";

fn cue_of(body: &str) -> Option<String> {
    parse_habit(&format!("{HEAD}{body}"), "read").unwrap().cue
}

fn set(body: &str, cue: Option<&str>) -> String {
    let result = set_cue(&format!("{HEAD}{body}"), cue);
    assert_eq!(result.changed, result.text != format!("{HEAD}{body}"));
    result.text.strip_prefix(HEAD).unwrap().to_string()
}

#[test]
fn cue_is_the_first_cue_line_outside_code_fences() {
    assert_eq!(
        cue_of("\nNotes\n\ncUE:  after tea \nCue: no\n").as_deref(),
        Some("after tea")
    );
    assert_eq!(
        cue_of("\n```\nCue: code\n```\n~~~~\n~~~\nCue: code\n~~~~\nCue: real\n").as_deref(),
        Some("real")
    );
    assert_eq!(cue_of("\n```\nCue: code\n```\n"), None);
    assert_eq!(cue_of("\nCue:\n"), None);
}

#[test]
fn cue_is_otherwise_the_first_line_only_when_it_stands_alone_as_plain_text() {
    assert_eq!(
        cue_of("\n\nAfter lunch\n\nMore.\n").as_deref(),
        Some("After lunch")
    );
    assert_eq!(cue_of("2 pages in\n").as_deref(), Some("2 pages in"));
    for body in [
        "",
        "\n",
        "One line\nof a paragraph\n",
        " indented\n",
        "# Title\n",
        "> quote\n",
        "- item\n",
        "* item\n",
        "+ item\n",
        "1. item\n",
        "12) item\n",
        "| a |\n",
        "```\n",
        "~~~\n",
        "<br>\n",
        "![pic](a.png)\n",
        "# Title\n\nPlain\n",
    ] {
        assert_eq!(cue_of(body), None, "{body:?}");
    }
    assert_eq!(parse_habit(HEAD, "read").unwrap().cue, None);
}

#[test]
fn set_cue_replaces_only_the_cue_lines_text_and_keeps_its_prefix() {
    assert_eq!(
        set("\ncue:   old\n- x\n", Some("new")),
        "\ncue:   new\n- x\n"
    );
    assert_eq!(set("\nCue:old\n", Some("new")), "\nCue:new\n");
    assert_eq!(set("\nCue:\n", Some("new")), "\nCue: new\n");
    assert_eq!(set("\nOld\n\nMore.\n", Some("new")), "\nnew\n\nMore.\n");
    assert_eq!(set("\nOld\n", Some("  a\r\nb\nc ")), "\na b c\n");
    assert_eq!(set("\nCue:  same  \n", Some(" same")), "\nCue:  same  \n");
    assert_eq!(set("\n# notes\n", Some("  ")), "\n# notes\n");
}

#[test]
fn set_cue_writes_a_prefix_when_the_cue_would_not_read_back() {
    for cue in ["- after lunch", "# x", "1. wake", "Cue: tea", "```", "<b>"] {
        let body = set("\nOld\n", Some(cue));
        assert_eq!(body, format!("\nCue: {cue}\n"));
        assert_eq!(cue_of(&body).as_deref(), Some(cue));
    }
}

#[test]
fn set_cue_removes_the_line_without_leaving_a_double_blank() {
    assert_eq!(set("\nOld\n\nMore.\n", None), "\nMore.\n");
    assert_eq!(set("\n# t\n\nCue: x\n", None), "\n# t\n");
    assert_eq!(set("\nCue: x\n", None), "");
    assert_eq!(set("# t\nCue: x\n\nMore.\n", Some("")), "# t\n\nMore.\n");
    assert_eq!(set("\nCue: x\n- y\n", None), "\n- y\n");
}

#[test]
fn set_cue_inserts_between_the_frontmatter_and_the_body() {
    assert_eq!(set("", Some("x")), "\nx\n");
    assert_eq!(set("\n# t\n", Some("x")), "\nx\n\n# t\n");
    assert_eq!(set("# t\n", Some("x")), "\nx\n\n# t\n");
    let new = |cue: Option<&str>| {
        new_habit_file(&HabitFields {
            cue: cue.map(Into::into),
            goal: None,
            ..fields("Read", None, None)
        })
    };
    assert_eq!(set_cue(&new(None), Some("x")).text, new(Some("x")));
    assert!(new(Some("- x")).ends_with("---\n\nCue: - x\n"));
}

#[test]
fn set_cue_keeps_crlf_bom_and_a_missing_final_newline() {
    let text = "\u{FEFF}---\r\ntype: habit\r\nname: Read\r\n---\r\n\r\n# t";
    assert_eq!(
        set_cue(text, Some("x")).text,
        text.replace("\r\n# t", "\r\nx\r\n\r\n# t")
    );
    assert_eq!(
        set_cue("---\r\nname: a\r\n---", Some("x")).text,
        "---\r\nname: a\r\n---\r\n\r\nx"
    );
    assert!(!set_cue("Old\n", Some("x")).changed);
    assert!(!set_cue("---\n: [\n---\nOld\n", Some("x")).changed);
}

#[test]
fn update_habit_file_edits_and_clears_the_cue() {
    let new = HabitFields {
        cue: Some("after tea".into()),
        goal: None,
        ..fields("Read", Some("2 pages"), None)
    };
    assert_eq!(
        update_habit_file(READ, &new).text,
        READ.replace("after coffee.", "after tea")
    );
    let none = HabitFields { cue: None, ..new };
    assert_eq!(
        update_habit_file(READ, &none).text,
        READ.replace("\nCue: after coffee.\n", "")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn set_cue_changes_no_other_line_and_reads_back(
        body in prop::collection::vec(
            prop_oneof![
                prop::sample::select(vec![
                    "", "  ", "Cue: a", "cue:", "After lunch", "# t", "- item", "```", "~~~", "1. x",
                    "| t |", "<p>", " in", "---",
                ]).prop_map(str::to_string),
                "[^\\r\\n]{0,10}",
            ],
            0..8,
        ),
        cue in prop_oneof![Just(String::new()), Just("- x".to_string()), "[^\\r\\n]{0,12}"],
        crlf in any::<bool>(),
    ) {
        let end = if crlf { "\r\n" } else { "\n" };
        let text: String = HEAD.lines().map(str::to_string).chain(body)
            .map(|l| l + end)
            .collect();
        let result = set_cue(&text, Some(&cue));
        let wanted = Some(cue.trim().to_string()).filter(|c| !c.is_empty());
        let before = split_lines(&text).lines;
        let after = split_lines(&result.text).lines;
        let head = before.iter().zip(&after).take_while(|(a, b)| a == b).count();
        let tail = before[head..].iter().rev().zip(after[head..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let removed = &before[head..before.len() - tail];
        let added = &after[head..after.len() - tail];
        match &wanted {
            Some(_) => {
                prop_assert_eq!(parse_habit(&result.text, "read").unwrap().cue, wanted.clone());
                // Either one line replaced, or the cue and its blank lines inserted.
                prop_assert!(
                    (removed.len() <= 1 && added.len() == removed.len())
                        || (removed.is_empty() && added.len() <= 3),
                    "{removed:?} {added:?}"
                );
            }
            None => {
                prop_assert!(added.is_empty() && removed.len() <= 2, "{removed:?} {added:?}");
            }
        }
    }
}
