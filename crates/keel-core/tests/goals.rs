//! Habits with a target: where progress is counted and when the habit ticks itself.

use keel_core::counters::{Counter, parse_counter};
use keel_core::daily::parse_daily;
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::{HabitFields, bump_counter, new_habit_file, update_habit_file};
use keel_core::goals::{add_minutes, minutes_for, progress_counter, tick_reached};
use keel_core::habit::{Goal, Habit, parse_habit};
use keel_core::text::split_lines;
use keel_core::vault::{Vault, today_view};
use proptest::prelude::*;

fn date() -> NaiveDate {
    parse_iso_date("2026-12-29").unwrap() // a Tuesday
}

fn habit(name: &str, extra: &str) -> Habit {
    parse_habit(
        &format!("---\ntype: habit\nname: {name}\n{extra}---\n"),
        "h",
    )
    .unwrap()
}

fn counter(name: &str, extra: &str) -> Counter {
    let text = format!("---\ntype: counter\nname: {name}\n{extra}---\n");
    parse_counter(&text, &name.to_lowercase()).unwrap()
}

/// What a press does: bump the habit's progress line, then tick what that reached.
fn press(
    text: &str,
    of: &Habit,
    delta: i64,
    habits: &[Habit],
    counters: &[Counter],
) -> (String, Vec<String>) {
    let c = progress_counter(of, counters).unwrap();
    let bumped = bump_counter(text, &c, delta).text;
    let (ticked, names) = tick_reached(text, &bumped, date(), habits, counters);
    (ticked.text, names)
}

#[test]
fn a_goal_needs_a_positive_target() {
    for bad in ["", "target: 0\n", "target: -1\n", "target: three\n"] {
        assert_eq!(
            habit("Read", &format!("{bad}unit: pages\ncounter: Pages\n")).goal,
            None,
            "{bad}"
        );
    }
    assert_eq!(
        habit(
            "Read",
            "target: 2.5\nunit: pages\ncounter: Pages\nbucket: School\n"
        )
        .goal,
        Some(Goal {
            target: 2500,
            unit: Some("pages".into()),
            counter: Some("Pages".into()),
            bucket: Some("School".into()),
        })
    );
}

#[test]
fn progress_is_the_followed_counter_or_a_line_of_the_habits_own() {
    let counters = [
        counter("Problems", "aliases: [Sums]\n"),
        counter("Water", ""),
        counter("Old", "archived: true\n"),
    ];
    let of = |name: &str, extra: &str| progress_counter(&habit(name, extra), &counters).unwrap();
    assert_eq!(of("Maths", "target: 3\ncounter: sums\n").name, "Problems");
    assert_eq!(of("water", "target: 8\n").name, "Water");
    assert_eq!(of("water", "target: 8\ncounter: Gone\n").name, "Water");
    let own = of(
        "Solve",
        "target: 3\nunit: problems\ncounter: Old\naliases: [Solving]\n",
    );
    assert_eq!(
        (own.name.as_str(), own.unit.as_deref(), own.step, own.target),
        ("Solve", Some("problems"), 1000, Some(3000))
    );
    assert_eq!(own.aliases, ["Solving"]);
    let minutes = of(
        "Study",
        "target: 30\nunit: pages\ncounter: Water\nbucket: School\n",
    );
    assert_eq!(
        (minutes.name.as_str(), minutes.unit.as_deref(), minutes.step),
        ("Study", Some("min"), 5000)
    );
    assert_eq!(progress_counter(&habit("Read", ""), &counters), None);
    // Its line would read as another count, so it could never be found again.
    assert_eq!(
        progress_counter(&habit("\"Water: 2 litres\"", "target: 1\n"), &counters),
        None
    );
}

#[test]
fn reaching_the_target_adds_the_tick_in_the_same_edit() {
    let h = [habit("Solve problems", "target: 3\nunit: problems\n")];
    let (text, names) = press("# 2026-12-29\n", &h[0], 2000, &h, &[]);
    assert!(names.is_empty());
    assert!(!text.contains("## Habits"));
    let (text, names) = press(&text, &h[0], 1000, &h, &[]);
    assert_eq!(names, ["Solve problems"]);
    assert_eq!(
        text,
        "# 2026-12-29\n\n## Counters\n- Solve problems: 3 problems\n\n## Habits\n- [x] Solve problems\n"
    );
    // Dropping below never unticks, and reaching it again adds nothing.
    let (text, _) = press(&text, &h[0], -2000, &h, &[]);
    let (again, names) = press(&text, &h[0], 2000, &h, &[]);
    assert!(names.is_empty());
    assert_eq!(again.matches("- [x]").count(), 1);
}

#[test]
fn a_synced_file_keeps_its_line_endings() {
    let h = [habit("Read", "target: 2\n")];
    let file = "# 2026-12-29\r\n\r\n## Habits\r\n- [x] Walk\r\n\r\n## Counters\r\n- Read: 1\r\n";
    let (text, _) = press(file, &h[0], 1000, &h, &[]);
    assert_eq!(
        text,
        "# 2026-12-29\r\n\r\n## Habits\r\n- [x] Walk\r\n- [x] Read\r\n\r\n## Counters\r\n- Read: 2\r\n"
    );
}

#[test]
fn any_line_the_user_already_has_is_left_alone() {
    let h = [
        habit("Read", "target: 1\naliases: [Reading]\n"),
        habit("Walk", "target: 1\n"),
        habit("\"Walk - 5km\"", ""),
    ];
    for line in [
        "- [ ] Read",
        "- [ ] reading — chapter 2",
        "- [x] Read: 3 pages",
    ] {
        let (text, names) = press(&format!("## Habits\n{line}\n"), &h[0], 1000, &h, &[]);
        assert!(names.is_empty(), "{line}");
        assert!(text.starts_with(&format!("## Habits\n{line}\n")));
        assert_eq!(text.matches("- [").count(), 1, "{text}");
    }
    // "Walk - 5km" is another habit, not Walk with a note.
    let (_, names) = press("## Habits\n- [ ] Walk - 5km\n", &h[1], 1000, &h, &[]);
    assert_eq!(names, ["Walk"]);
}

#[test]
fn only_the_write_that_reaches_the_target_ticks() {
    let h = [habit("Read", "target: 2\n"), habit("Water", "target: 9\n")];
    // Already past before this write, e.g. the target was lowered afterwards.
    let file = "## Counters\n- Read: 2\n";
    let (_, names) = press(file, &h[0], 1000, &h, &[]);
    assert!(names.is_empty());
    let (_, names) = press(file, &h[1], 1000, &h, &[]);
    assert!(names.is_empty());
}

#[test]
fn habits_following_one_counter_tick_from_the_same_count() {
    let counters = [counter("Problems", "")];
    let h = [
        habit("Warm up", "target: 1\ncounter: Problems\n"),
        habit("Practice", "target: 3\ncounter: Problems\n"),
        habit("Archived", "target: 1\ncounter: Problems\narchived: true\n"),
        habit(
            "Weekend",
            "target: 1\ncounter: Problems\ndays: [sat, sun]\n",
        ),
        habit(
            "Later",
            "target: 1\ncounter: Problems\ncreated: 2027-01-01\n",
        ),
    ];
    let (text, names) = press("", &h[0], 1000, &h, &counters);
    assert_eq!(names, ["Warm up"]);
    let (text, names) = press(&text, &h[1], 2000, &h, &counters);
    assert_eq!(names, ["Practice"]);
    assert_eq!(text.matches("- [x]").count(), 2);
    assert_eq!(text.matches("Problems:").count(), 1);
}

#[test]
fn session_minutes_count_for_the_bucket_and_those_inside_it() {
    let h = [
        habit("Study", "target: 30\nbucket: School\n"),
        habit("Chores", "target: 30\nbucket: Tasks\n"),
        habit("Old", "target: 30\nbucket: School\narchived: true\n"),
        habit("Plain", ""),
    ];
    let names = |b| {
        minutes_for(b, &h)
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(Some("School")), ["Study"]);
    assert_eq!(names(Some("School/Math")), ["Study"]);
    assert_eq!(names(Some("Schoolwork")), Vec::<&str>::new());
    assert_eq!(names(Some("")), ["Chores"]);
    assert_eq!(names(None), Vec::<&str>::new());

    let (first, ticked) = add_minutes("", date(), Some("School"), 20, &h, &[]);
    assert!(ticked.is_empty());
    assert_eq!(first.text, "## Counters\n- Study: 20 min\n");
    let (second, ticked) = add_minutes(&first.text, date(), Some("School/Math"), 25, &h, &[]);
    assert_eq!(ticked, ["Study"]);
    assert_eq!(
        second.text,
        "## Counters\n- Study: 45 min\n\n## Habits\n- [x] Study\n"
    );
}

#[test]
fn today_shows_the_progress() {
    let vault = Vault {
        habits: vec![
            habit("Study", "target: 30\nbucket: School\n"),
            habit("Maths", "target: 3\ncounter: Problems\n"),
            habit("Plain", ""),
        ],
        counters: vec![counter("Problems", "unit: sums\nstep: 2\n")],
        days: vec![parse_daily(
            "## Counters\n- Study: 10 min\n- Problems: 2\n",
            date(),
        )],
        ..Default::default()
    };
    let habits = today_view(&vault, date()).habits;
    let study = habits[0].goal.as_ref().unwrap();
    assert_eq!(
        (study.count, study.target, study.step, study.minutes),
        (10_000, 30_000, 5000, true)
    );
    assert_eq!(
        (study.counter.as_deref(), study.bucket.as_deref()),
        (None, Some("School"))
    );
    let maths = habits[1].goal.as_ref().unwrap();
    assert_eq!(
        (
            maths.count,
            maths.unit.as_deref(),
            maths.step,
            maths.minutes
        ),
        (2000, Some("sums"), 2000, false)
    );
    assert_eq!(maths.counter.as_deref(), Some("problems"));
    assert!(habits[2].goal.is_none());
}

fn fields(goal: Option<Goal>) -> HabitFields {
    HabitFields {
        name: "Study".into(),
        identity: None,
        minimum: None,
        time: None,
        days: None,
        created: date(),
        cue: None,
        goal,
    }
}

#[test]
fn the_form_writes_and_removes_the_goal() {
    let goal = Goal {
        target: 30_000,
        unit: Some("min".into()),
        counter: Some("Deep: work".into()),
        bucket: Some("School".into()),
    };
    let text = new_habit_file(&fields(Some(goal.clone())));
    assert_eq!(parse_habit(&text, "s").unwrap().goal, Some(goal.clone()));
    assert!(!update_habit_file(&text, &fields(Some(goal.clone()))).changed);
    let less = Goal {
        target: 5000,
        counter: None,
        ..goal.clone()
    };
    assert_eq!(
        update_habit_file(&text, &fields(Some(less))).text,
        text.replace("target: 30", "target: 5")
            .replace("counter: \"Deep: work\"\n", "")
    );
    let cleared = update_habit_file(&text, &fields(None)).text;
    assert_eq!(cleared, new_habit_file(&fields(None)));

    // A key with no valid target is left alone until the form sets a goal.
    let stale = "---\ntype: habit\nname: Study\ncounter: Water\nfrequency: daily\n---\n";
    assert!(!update_habit_file(stale, &fields(None)).changed);
    let set = Goal {
        target: 1000,
        unit: None,
        counter: None,
        bucket: None,
    };
    assert_eq!(
        update_habit_file(stale, &fields(Some(set))).text,
        "---\ntype: habit\nname: Study\nfrequency: daily\ntarget: 1\n---\n"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn a_press_changes_only_the_count_line_and_one_tick_per_habit(
        lines in prop::collection::vec(
            prop::sample::select(vec![
                "# Day", "", "## Habits", "## Counters", "## Notes", "- [ ] Other", "- [x] Walk",
                "- Study: 1", "- [ ] Study", "prose", "  - nested",
            ]),
            0..14,
        ),
        crlf in any::<bool>(),
        delta in 1i64..4,
    ) {
        let eol = if crlf { "\r\n" } else { "\n" };
        let text: String = lines.iter().map(|l| format!("{l}{eol}")).collect();
        let h = [habit("Study", "target: 2\n")];
        let (after, ticked) = press(&text, &h[0], delta * 1000, &h, &[]);
        let texts = |t: &str| split_lines(t).lines.into_iter().map(|l| l.text).collect::<Vec<_>>();
        let mut left = texts(&after);
        prop_assert!(ticked.len() <= 1);
        for name in &ticked {
            let i = left.iter().position(|l| *l == format!("- [x] {name}"));
            left.remove(i.unwrap());
        }
        // Every old line is still there in order; only the first count line may read differently.
        let mut rest = left.into_iter();
        let mut bumped = false;
        for old in texts(&text) {
            let found = rest.by_ref().find(|new| {
                if *new == old {
                    return true;
                }
                let count = !bumped && old.starts_with("- Study: ") && new.starts_with("- Study: ");
                bumped |= count;
                count
            });
            prop_assert!(found.is_some(), "lost {old:?} in {after:?}");
        }
        for added in rest {
            prop_assert!(
                added.is_empty() || added.starts_with("## ") || added.starts_with("- Study: "),
                "added {added:?}"
            );
        }
    }
}

#[test]
fn minutes_never_land_in_a_counters_line() {
    let counters = [counter("Reading", "unit: pages\n")];
    let text = "# d\n\n## Counters\n- Reading: 20 pages\n";
    for h in [
        habit("Reading", "target: 30\nbucket: Tasks\n"),
        habit("Books", "aliases: [Reading]\ntarget: 30\nbucket: Tasks\n"),
    ] {
        assert_eq!(progress_counter(&h, &counters), None);
        let (after, ticked) = add_minutes(text, date(), Some(""), 25, &[h], &counters);
        assert_eq!((after.text.as_str(), ticked.len()), (text, 0));
    }
}

#[test]
fn a_renamed_habit_goes_on_following_its_counter() {
    let counters = [counter("Water", "unit: glasses\n")];
    let h = habit("Hydrate", "aliases: [Water]\ntarget: 8\n");
    let c = progress_counter(&h, &counters).unwrap();
    assert_eq!(c.name, "Water");
    let after = bump_counter("## Counters\n- Water: 3 glasses\n", &c, 1000).text;
    assert_eq!(after, "## Counters\n- Water: 4 glasses\n");
}
