//! When is a habit due, and how consistent has it been?
//!
//! No raw streak counter. A number that resets to zero is the mechanism that turns one missed day
//! into quitting. We expose a completion rate, a day-by-day window, and a single "never miss
//! twice" nudge instead.

use std::collections::HashSet;

use crate::dates::{Datelike, NaiveDate, add_days, days_ending_at};
use crate::habit::{Habit, Schedule};

/// How far back "never miss twice" looks for the previous scheduled day.
const NUDGE_LOOKBACK_DAYS: i64 = 14;

/// Archived habits are never scheduled, and a habit is not scheduled before it existed.
pub fn is_scheduled_on(habit: &Habit, date: NaiveDate) -> bool {
    if habit.archived || habit.created.is_some_and(|created| date < created) {
        return false;
    }
    match &habit.schedule {
        Schedule::Daily => true,
        Schedule::Days(days) => days.contains(&date.weekday()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DayStatus {
    pub date: NaiveDate,
    pub scheduled: bool,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Consistency {
    pub days: Vec<DayStatus>,
    /// Scheduled days within the window.
    pub scheduled: usize,
    /// Scheduled days that were completed.
    pub completed: usize,
    /// `completed / scheduled`, or 0 when nothing was scheduled. Never NaN.
    pub rate: f64,
}

pub fn consistency(
    habit: &Habit,
    completed: &HashSet<NaiveDate>,
    end: NaiveDate,
    window_days: usize,
) -> Consistency {
    let days: Vec<DayStatus> = days_ending_at(end, window_days)
        .into_iter()
        .map(|date| DayStatus {
            date,
            scheduled: is_scheduled_on(habit, date),
            completed: completed.contains(&date),
        })
        .collect();
    let scheduled = days.iter().filter(|d| d.scheduled).count();
    let done = days.iter().filter(|d| d.scheduled && d.completed).count();
    let rate = if scheduled == 0 {
        0.0
    } else {
        done as f64 / scheduled as f64
    };
    Consistency {
        days,
        scheduled,
        completed: done,
        rate,
    }
}

/// The most recent scheduled day strictly before `date`, within a two-week lookback.
pub fn previous_scheduled_day(habit: &Habit, date: NaiveDate) -> Option<NaiveDate> {
    (1..=NUDGE_LOOKBACK_DAYS)
        .map(|i| add_days(date, -i))
        .find(|d| is_scheduled_on(habit, *d))
}

/// "Never miss twice": the one place this app is allowed to be assertive.
///
/// Fires only when today is scheduled, today is not yet done, and the previous scheduled day was
/// missed. It disappears the moment the habit is completed, so it can never accumulate into a
/// running tally of failure.
pub fn should_nudge(habit: &Habit, completed: &HashSet<NaiveDate>, today: NaiveDate) -> bool {
    is_scheduled_on(habit, today)
        && !completed.contains(&today)
        && previous_scheduled_day(habit, today).is_some_and(|prev| !completed.contains(&prev))
}
