//! Habit definitions. See section 3 of spec/FORMAT.md.
//!
//! Habit files are cold: they are written when the user edits a habit and never by the act of
//! completing one. That is what keeps them out of sync conflicts.

use std::collections::{BTreeSet, HashSet};

use crate::dates::{
    NaiveDate, WEEKDAYS, Weekday, parse_iso_date, parse_time_of_day, parse_weekday,
};
use crate::frontmatter::{Value, as_boolean, as_string, as_string_list, parse_frontmatter};
use crate::text::split_lines;

/// `Daily` means every day; `Days` means only the listed weekdays, in calendar order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schedule {
    Daily,
    Days(Vec<Weekday>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Habit {
    /// Filename stem. Not semantically meaningful; `name` is the identity.
    pub slug: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub schedule: Schedule,
    pub identity: Option<String>,
    pub minimum: Option<String>,
    /// Local `HH:MM` hint for display and ordering; never an instant.
    pub time: Option<String>,
    pub created: Option<NaiveDate>,
    pub archived: bool,
}

/// Parse a habit file. Returns `None` when the file is not a habit (missing `type: habit` or
/// `name`), which is how unrelated Markdown living in the vault is ignored rather than misread.
pub fn parse_habit(text: &str, slug: &str) -> Option<Habit> {
    let fm = parse_frontmatter(&split_lines(text))?;
    let field = |key: &str| fm.data.get(key);
    if !as_string(field("type"))?.eq_ignore_ascii_case("habit") {
        return None;
    }
    Some(Habit {
        slug: slug.to_string(),
        name: as_string(field("name"))?,
        aliases: as_string_list(field("aliases")),
        schedule: parse_schedule(field("days")),
        identity: as_string(field("identity")),
        minimum: as_string(field("minimum")),
        time: as_string(field("time")).and_then(|t| parse_time_of_day(&t)),
        created: as_string(field("created")).and_then(|c| parse_iso_date(&c)),
        archived: as_boolean(field("archived")),
    })
}

/// `days` wins over `frequency` when both are present, and an unrecognised or absent frequency
/// falls back to daily. A tolerant reader must not drop a habit just because its schedule is odd.
fn parse_schedule(days: Option<&Value>) -> Schedule {
    let listed: Vec<Weekday> = as_string_list(days)
        .iter()
        .filter_map(|d| parse_weekday(&d.chars().take(3).collect::<String>().to_lowercase()))
        .collect();
    if listed.is_empty() {
        return Schedule::Daily;
    }
    // Deduplicate and store in calendar order so comparisons and display are stable.
    Schedule::Days(
        WEEKDAYS
            .iter()
            .map(|(day, _)| *day)
            .filter(|d| listed.contains(d))
            .collect(),
    )
}

/// All names this habit answers to, for matching completion lines (spec section 7).
pub fn habit_keys(habit: &Habit) -> impl Iterator<Item = String> + '_ {
    std::iter::once(&habit.name)
        .chain(&habit.aliases)
        .map(|k| normalise_key(k))
}

pub fn normalise_key(value: &str) -> String {
    value.trim().to_lowercase()
}

/// Names and aliases must be unique across non-archived habits. Returns the keys that collide, so
/// the app can refuse to create an ambiguous habit rather than silently mis-attributing history.
pub fn find_duplicate_keys(habits: &[Habit]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut duplicates = BTreeSet::new();
    for habit in habits.iter().filter(|h| !h.archived) {
        for key in habit_keys(habit) {
            if !seen.insert(key.clone()) {
                duplicates.insert(key);
            }
        }
    }
    duplicates.into_iter().collect()
}
