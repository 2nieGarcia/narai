//! Habits with a target tick themselves. See sections 3 and 4 of spec/FORMAT.md.

use crate::counters::{Counter, count_on, matches, name_reads_back};
use crate::daily::parse_daily;
use crate::dates::NaiveDate;
use crate::edits::{EditResult, bump_counter, set_habit_done_among};
use crate::habit::{Habit, habit_keys, normalise_key};
use crate::resolve::resolve_entries;
use crate::schedule::is_scheduled_on;

/// The counter whose line holds this habit's progress: the one it follows, else one made from the
/// habit itself. `None` without a goal, or when the habit's own line would be a counter's.
pub fn progress_counter(habit: &Habit, counters: &[Counter]) -> Option<Counter> {
    let goal = habit.goal.as_ref()?;
    let minutes = goal.bucket.is_some();
    if !minutes {
        let active = |name: &str| {
            counters
                .iter()
                .find(|c| !c.archived && matches(c, name))
                .cloned()
        };
        // Its old names too: a renamed habit goes on following the counter it shared a name with.
        let named = goal.counter.as_deref().and_then(active);
        if let Some(counter) = named.or_else(|| own_names(habit).find_map(active)) {
            return Some(counter);
        }
    } else if counter_in_the_way(habit, counters).is_some() {
        return None;
    }
    // A name that reads as a count would never be found again, and every press would add a line.
    name_reads_back(&habit.name).then(|| Counter {
        slug: String::new(),
        name: habit.name.clone(),
        aliases: habit.aliases.clone(),
        unit: if minutes {
            Some("min".into())
        } else {
            goal.unit.clone()
        },
        step: if minutes { 5000 } else { 1000 },
        quick: Vec::new(),
        target: Some(goal.target),
        created: habit.created,
        archived: false,
    })
}

fn own_names(habit: &Habit) -> impl Iterator<Item = &str> {
    std::iter::once(&habit.name)
        .chain(&habit.aliases)
        .map(String::as_str)
}

/// The counter that has one of this habit's names. Minutes under that name would be added to its
/// count.
pub fn counter_in_the_way<'c>(habit: &Habit, counters: &'c [Counter]) -> Option<&'c Counter> {
    counters
        .iter()
        .find(|c| own_names(habit).any(|name| matches(c, name)))
}

/// True when the Habits section has any line for this habit, ticked or not, under any of its names.
fn has_line(text: &str, date: NaiveDate, habit: &Habit, habits: &[Habit]) -> bool {
    let mine = |line: &str| habit_keys(habit).any(|k| k == normalise_key(line));
    parse_daily(text, date).habits.iter().any(|entry| {
        mine(&entry.raw_text)
            || resolve_entries(std::slice::from_ref(entry), habits)
                .matched
                .iter()
                .any(|m| mine(&m.habit.name))
    })
}

/// Add `- [x]` for every habit whose progress the write from `before` to `text` took to its target,
/// if it is due that day and has no line yet. Returns the new text and the names ticked.
pub fn tick_reached(
    before: &str,
    text: &str,
    date: NaiveDate,
    habits: &[Habit],
    counters: &[Counter],
) -> (EditResult, Vec<String>) {
    let (old, new) = (parse_daily(before, date), parse_daily(text, date));
    let mut result = EditResult {
        text: text.to_string(),
        changed: false,
    };
    let mut ticked = Vec::new();
    for habit in habits.iter().filter(|h| is_scheduled_on(h, date)) {
        let (Some(goal), Some(c)) = (&habit.goal, progress_counter(habit, counters)) else {
            continue;
        };
        let reached = count_on(&old, &c) < goal.target && count_on(&new, &c) >= goal.target;
        if !reached || has_line(&result.text, date, habit, habits) {
            continue;
        }
        let next = set_habit_done_among(&result.text, &habit.name, true, habits);
        if next.changed {
            result = next;
            ticked.push(habit.name.clone());
        }
    }
    (result, ticked)
}

/// The habits a session on `bucket` counts for: those whose bucket is it or holds it. `""` is the
/// root, which only `Tasks` names.
pub fn minutes_for<'h>(
    bucket: Option<&str>,
    habits: &'h [Habit],
) -> impl Iterator<Item = &'h Habit> {
    habits.iter().filter(move |h| {
        let wanted = h.goal.as_ref().and_then(|g| g.bucket.as_deref());
        let (false, Some(bucket), Some(wanted)) = (h.archived, bucket, wanted) else {
            return false;
        };
        match wanted {
            "Tasks" => bucket.is_empty(),
            _ => bucket
                .strip_prefix(wanted)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        }
    })
}

/// Add a session's minutes (fewer than 0 takes them back) to the habits it counts for, and tick
/// those it completes. A count stops at 0 and a tick is never removed.
pub fn add_minutes(
    text: &str,
    date: NaiveDate,
    bucket: Option<&str>,
    minutes: i64,
    habits: &[Habit],
    counters: &[Counter],
) -> (EditResult, Vec<String>) {
    let mut next = text.to_string();
    for habit in minutes_for(bucket, habits) {
        if let Some(c) = progress_counter(habit, counters) {
            next = bump_counter(&next, &c, minutes * 1000).text;
        }
    }
    let (ticked, names) = tick_reached(text, &next, date, habits, counters);
    let changed = ticked.text != text;
    (EditResult { changed, ..ticked }, names)
}
