//! habit_history: per-day scheduled/done for every live habit.

use keel_core::daily::parse_daily;
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::habit::parse_habit;
use keel_core::vault::{Vault, habit_history};

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

// 2026-09-09 is a Wednesday.
fn vault() -> Vault {
    Vault {
        habits: vec![
            parse_habit(
                "---\ntype: habit\nname: Exercise\naliases: [Gym]\ndays: [mon, wed, fri]\n---\n",
                "exercise",
            )
            .unwrap(),
            parse_habit(
                "---\ntype: habit\nname: Read\ncreated: 2026-09-07\n---\n",
                "read",
            )
            .unwrap(),
            parse_habit("---\ntype: habit\nname: Old\narchived: true\n---\n", "old").unwrap(),
        ],
        days: vec![
            parse_daily("## Habits\n- [x] Gym\n", date("2026-09-07")),
            parse_daily("## Habits\n- [ ] Exercise\n", date("2026-09-09")),
        ],
        ..Vault::default()
    }
}

#[test]
fn history_covers_exactly_days_oldest_first_without_archived() {
    let h = habit_history(&vault(), date("2026-09-09"), 7);
    assert_eq!(h.len(), 7);
    assert_eq!(h[0].date, date("2026-09-03"));
    assert_eq!(h[6].date, date("2026-09-09"));
    assert!(h.iter().all(|d| d.habits.len() == 2));
}

#[test]
fn schedule_creation_and_alias_completion() {
    let h = habit_history(&vault(), date("2026-09-09"), 7);
    let ex: Vec<(bool, bool)> = h
        .iter()
        .map(|d| (d.habits[0].scheduled, d.habits[0].done))
        .collect();
    // Sep 3 Thu .. Sep 9 Wed: Fri 4, Mon 7, Wed 9 scheduled; Mon 7 done via alias "Gym".
    assert_eq!(
        ex,
        vec![
            (false, false),
            (true, false),
            (false, false),
            (false, false),
            (true, true),
            (false, false),
            (true, false)
        ]
    );
    let read: Vec<bool> = h.iter().map(|d| d.habits[1].scheduled).collect();
    // Created Sep 7: not scheduled before it.
    assert_eq!(read, vec![false, false, false, false, true, true, true]);
}
