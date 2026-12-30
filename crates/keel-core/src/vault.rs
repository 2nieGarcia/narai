//! The parsed vault and the read models the app renders from it.
//!
//! Everything here is a pure function of file contents already parsed by the other modules, plus
//! a `today` the caller supplies. Nothing is cached: the app rebuilds this on every load, which is
//! what keeps it structurally incapable of drifting from the files (docs/ARCHITECTURE.md).

use std::collections::{HashMap, HashSet};

use crate::counters::{Counter, count_on};
use crate::daily::{DailyLog, FocusEntry};
use crate::dates::{Datelike, NaiveDate, add_days, days_ending_at};
use crate::frontmatter::{as_string, parse_frontmatter};
use crate::goals::progress_counter;
use crate::habit::{Habit, find_duplicate_keys};
use crate::resolve::resolve_entries;
use crate::schedule::{Consistency, consistency, is_scheduled_on, should_nudge};
use crate::tasks::{DueFormat, Task};
use crate::text::split_lines;

/// How many days the stats window covers.
pub const STATS_WINDOW_DAYS: usize = 30;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vault {
    pub habits: Vec<Habit>,
    /// Daily logs in any order.
    pub days: Vec<DailyLog>,
    pub counters: Vec<Counter>,
    /// Every task in tasks.md, in file order.
    pub tasks: Vec<Task>,
    /// Every bucket path, sorted, implicit parents included.
    pub buckets: Vec<String>,
}

/// Vault-level settings from habits.config.md. Absence of the file or of a key means the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub format_version: u32,
    pub due_format: DueFormat,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            format_version: 1,
            due_format: DueFormat::Plain,
        }
    }
}

/// Read habits.config.md. `None` means the file says something we cannot read, which callers
/// must treat as "do not write": a version we cannot read is not silently version 1.
pub fn parse_config(text: &str) -> Option<Config> {
    let doc = split_lines(text);
    let has_frontmatter = doc.lines.first().is_some_and(|l| l.text.trim() == "---");
    let Some(fm) = parse_frontmatter(&doc) else {
        return if has_frontmatter {
            None
        } else {
            Some(Config::default())
        };
    };
    let format_version = match as_string(fm.data.get("format_version")) {
        None => 1,
        Some(v) => v.parse().ok()?,
    };
    let due_format = match as_string(fm.data.get("task_date_format")) {
        Some(f) if f.eq_ignore_ascii_case("emoji") => DueFormat::Emoji,
        _ => DueFormat::Plain,
    };
    Some(Config {
        format_version,
        due_format,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct HabitToday {
    pub slug: String,
    pub name: String,
    pub identity: Option<String>,
    pub minimum: Option<String>,
    pub time: Option<String>,
    pub done: bool,
    /// The never-miss-twice nudge (see `should_nudge`).
    pub nudge: bool,
    pub goal: Option<GoalToday>,
}

/// A habit's target and today's progress towards it. Amounts are thousandths, like a counter's.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct GoalToday {
    pub count: u64,
    pub target: u64,
    pub unit: Option<String>,
    pub step: u64,
    /// Filled by focus sessions on `bucket`.
    pub minutes: bool,
    /// The slug of the counter it follows.
    pub counter: Option<String>,
    pub bucket: Option<String>,
}

fn goal_today(habit: &Habit, counters: &[Counter], log: Option<&DailyLog>) -> Option<GoalToday> {
    let goal = habit.goal.as_ref()?;
    let c = progress_counter(habit, counters)?;
    Some(GoalToday {
        count: log.map_or(0, |log| count_on(log, &c)),
        target: goal.target,
        minutes: goal.bucket.is_some(),
        counter: (!c.slug.is_empty()).then_some(c.slug),
        bucket: goal.bucket.clone(),
        unit: c.unit,
        step: c.step,
    })
}

/// A non-archived counter as today's screen renders it: its definition plus today's count and the
/// trailing seven days, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CounterToday {
    pub slug: String,
    pub name: String,
    pub unit: Option<String>,
    pub step: u64,
    pub quick: Vec<u64>,
    pub target: Option<u64>,
    pub count: u64,
    pub week: Vec<u64>,
}

/// A habit line that matched no habit definition. Surfaced, never deleted (spec section 7).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct OrphanLine {
    pub date: NaiveDate,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct TodayView {
    pub date: NaiveDate,
    /// Minutes of lock-in logged today.
    pub focus_minutes: u32,
    /// Lock-in minutes of the last 7 days, oldest first, today last.
    pub focus_week: Vec<u32>,
    /// Today's sessions in file order, so the screen can edit or delete one.
    pub focus_log: Vec<FocusEntry>,
    pub habits: Vec<HabitToday>,
    pub counters: Vec<CounterToday>,
    pub tasks: Vec<Task>,
    /// Every bucket path, sorted, implicit parents included.
    pub buckets: Vec<String>,
    pub orphans: Vec<OrphanLine>,
    pub duplicate_names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct HabitStats {
    pub slug: String,
    pub name: String,
    /// Days before this were not "missed": the habit did not exist yet.
    pub created: Option<NaiveDate>,
    pub consistency: Consistency,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct FocusDay {
    pub date: NaiveDate,
    pub minutes: u32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Stats {
    pub habits: Vec<HabitStats>,
    /// One entry per day of the window, oldest first.
    pub focus_days: Vec<FocusDay>,
    /// Lock-in minutes since Monday.
    pub week_minutes: u32,
    /// Lock-in sessions in the window.
    pub sessions: usize,
    /// The format records no completion dates for tasks, so "done this week" cannot be known.
    pub open_tasks: usize,
}

/// The dates on which each habit (by slug) has a ticked line, resolved through names and aliases.
fn completions(vault: &Vault) -> HashMap<&str, HashSet<NaiveDate>> {
    let mut done: HashMap<&str, HashSet<NaiveDate>> = HashMap::new();
    for day in &vault.days {
        for m in resolve_entries(&day.habits, &vault.habits).matched {
            if m.entry.done {
                done.entry(m.habit.slug.as_str())
                    .or_default()
                    .insert(day.date);
            }
        }
    }
    done
}

/// True when any habit line in the loaded days belongs to this habit, so deleting it would orphan them.
pub fn habit_has_history(vault: &Vault, slug: &str) -> bool {
    vault.days.iter().any(|day| {
        resolve_entries(&day.habits, &vault.habits)
            .matched
            .iter()
            .any(|m| m.habit.slug == slug)
    })
}

pub fn today_view(vault: &Vault, today: NaiveDate) -> TodayView {
    let done = completions(vault);
    let none = HashSet::new();
    let log = vault.days.iter().find(|d| d.date == today);
    let mut habits: Vec<HabitToday> = vault
        .habits
        .iter()
        .filter(|h| is_scheduled_on(h, today))
        .map(|h| {
            let completed = done.get(h.slug.as_str()).unwrap_or(&none);
            HabitToday {
                slug: h.slug.clone(),
                name: h.name.clone(),
                identity: h.identity.clone(),
                minimum: h.minimum.clone(),
                time: h.time.clone(),
                done: completed.contains(&today),
                nudge: should_nudge(h, completed, today),
                goal: goal_today(h, &vault.counters, log),
            }
        })
        .collect();
    // Timed habits first, earliest first; untimed keep their order (the sort is stable).
    habits.sort_by(|a, b| match (&a.time, &b.time) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    });

    // Open tasks due by today come first, soonest first; then other open tasks, then done ones.
    // The sort is stable, so everything else keeps its file order.
    let mut tasks = vault.tasks.clone();
    tasks.sort_by_key(|t| match (t.done, t.due) {
        (false, Some(due)) if due <= today => (0, Some(due)),
        (false, _) => (1, None),
        (true, _) => (2, None),
    });

    let mut days: Vec<&DailyLog> = vault.days.iter().collect();
    days.sort_by_key(|d| d.date);
    let orphans = days
        .iter()
        .flat_map(|day| {
            resolve_entries(&day.habits, &vault.habits)
                .orphans
                .into_iter()
                .map(|o| OrphanLine {
                    date: day.date,
                    text: o.name,
                })
        })
        .collect();

    let dates = days_ending_at(today, 7);
    let counters: Vec<CounterToday> = vault
        .counters
        .iter()
        .filter(|c| !c.archived)
        .map(|c| {
            let week: Vec<u64> = dates
                .iter()
                .map(|date| {
                    vault
                        .days
                        .iter()
                        .find(|d| d.date == *date)
                        .map_or(0, |log| count_on(log, c))
                })
                .collect();
            CounterToday {
                slug: c.slug.clone(),
                name: c.name.clone(),
                unit: c.unit.clone(),
                step: c.step,
                quick: c.quick.clone(),
                target: c.target,
                count: week[6],
                week,
            }
        })
        .collect();

    let focus_week: Vec<u32> = dates
        .iter()
        .map(|date| {
            let logs = vault.days.iter().filter(|d| d.date == *date);
            logs.flat_map(|d| &d.focus).map(|f| f.minutes).sum()
        })
        .collect();

    TodayView {
        date: today,
        focus_minutes: focus_week[6],
        focus_week,
        focus_log: vault
            .days
            .iter()
            .filter(|d| d.date == today)
            .flat_map(|d| d.focus.clone())
            .collect(),
        habits,
        counters,
        tasks,
        buckets: vault.buckets.clone(),
        orphans,
        duplicate_names: find_duplicate_keys(&vault.habits),
    }
}

/// The last `STATS_WINDOW_DAYS` days: consistency per non-archived habit, and lock-in time.
/// Deliberately no streaks (docs/ARCHITECTURE.md).
pub fn stats(vault: &Vault, today: NaiveDate) -> Stats {
    let done = completions(vault);
    let none = HashSet::new();
    let habits = vault
        .habits
        .iter()
        .filter(|h| !h.archived)
        .map(|h| HabitStats {
            slug: h.slug.clone(),
            name: h.name.clone(),
            created: h.created,
            consistency: consistency(
                h,
                done.get(h.slug.as_str()).unwrap_or(&none),
                today,
                STATS_WINDOW_DAYS,
            ),
        })
        .collect();

    let minutes_on = |date: NaiveDate| -> u32 {
        vault
            .days
            .iter()
            .filter(|d| d.date == date)
            .flat_map(|d| &d.focus)
            .map(|f| f.minutes)
            .sum()
    };
    let focus_days: Vec<FocusDay> = days_ending_at(today, STATS_WINDOW_DAYS)
        .into_iter()
        .map(|date| FocusDay {
            date,
            minutes: minutes_on(date),
        })
        .collect();
    let monday = add_days(today, -(today.weekday().num_days_from_monday() as i64));
    let start = focus_days[0].date;

    Stats {
        habits,
        week_minutes: focus_days
            .iter()
            .filter(|d| d.date >= monday)
            .map(|d| d.minutes)
            .sum(),
        focus_days,
        sessions: vault
            .days
            .iter()
            .filter(|d| d.date >= start && d.date <= today)
            .map(|d| d.focus.len())
            .sum(),
        open_tasks: vault.tasks.iter().filter(|t| !t.done).count(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct HabitDay {
    pub slug: String,
    pub scheduled: bool,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DayHabits {
    pub date: NaiveDate,
    pub habits: Vec<HabitDay>,
}

/// Every non-archived habit on each of the last `days` days, oldest first.
pub fn habit_history(vault: &Vault, today: NaiveDate, days: u32) -> Vec<DayHabits> {
    let done = completions(vault);
    let live: Vec<&Habit> = vault.habits.iter().filter(|h| !h.archived).collect();
    (0..days)
        .rev()
        .map(|back| {
            let date = add_days(today, -(back as i64));
            let habits = live
                .iter()
                .map(|h| HabitDay {
                    slug: h.slug.clone(),
                    scheduled: is_scheduled_on(h, date),
                    done: done.get(h.slug.as_str()).is_some_and(|d| d.contains(&date)),
                })
                .collect();
            DayHabits { date, habits }
        })
        .collect()
}

/// The first day the views need: the stats window, which also covers the nudge lookback.
pub fn history_start(today: NaiveDate) -> NaiveDate {
    add_days(today, 1 - STATS_WINDOW_DAYS as i64)
}
