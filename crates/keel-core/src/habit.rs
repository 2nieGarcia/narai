//! Habit definitions. See section 3 of spec/FORMAT.md.
//!
//! Habit files are cold: they are written when the user edits a habit and never by the act of
//! completing one. That is what keeps them out of sync conflicts.

use std::collections::{BTreeSet, HashSet};

use crate::counters::parse_amount;
use crate::dates::{
    NaiveDate, WEEKDAYS, Weekday, parse_iso_date, parse_time_of_day, parse_weekday,
};
use crate::frontmatter::{Value, as_boolean, as_string, as_string_list, parse_frontmatter};
use crate::text::{Doc, one_line, split_lines};

/// `Daily` means every day; `Days` means only the listed weekdays, in calendar order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schedule {
    Daily,
    Days(Vec<Weekday>),
}

/// What ticks a habit by itself: an amount to reach in a day (spec section 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    /// In thousandths, like `Counter`.
    pub target: u64,
    pub unit: Option<String>,
    /// The name of a counter to follow.
    pub counter: Option<String>,
    /// A bucket path as written (`Tasks` is the root): the target is then minutes of focus on it.
    pub bucket: Option<String>,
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
    /// Read from the body, the only part of it the app looks at.
    pub cue: Option<String>,
    pub goal: Option<Goal>,
}

/// Parse a habit file. Returns `None` when the file is not a habit (missing `type: habit` or
/// `name`), which is how unrelated Markdown living in the vault is ignored rather than misread.
pub fn parse_habit(text: &str, slug: &str) -> Option<Habit> {
    let doc = split_lines(text);
    let fm = parse_frontmatter(&doc)?;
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
        cue: cue_line(&doc).map(|(_, c)| c).filter(|c| !c.is_empty()),
        goal: parse_goal(field("target"), |key| as_string(field(key))),
    })
}

/// No valid target means no goal, and the other keys are then ignored.
fn parse_goal(target: Option<&Value>, field: impl Fn(&str) -> Option<String>) -> Option<Goal> {
    let target = parse_amount(&as_string(target)?).filter(|t| *t > 0)?;
    let text = |key| {
        field(key)
            .map(|v| one_line(&v).trim().to_string())
            .filter(|v| !v.is_empty())
    };
    Some(Goal {
        target,
        unit: text("unit"),
        counter: text("counter"),
        bucket: text("bucket"),
    })
}

/// The body line shown as the habit's cue, as (line index, cue). See section 3 of spec/FORMAT.md.
pub fn cue_line(doc: &Doc) -> Option<(usize, String)> {
    let start = parse_frontmatter(doc)?.end_index + 1;
    let mut fence: Option<&str> = None;
    for (i, line) in doc.lines.iter().enumerate().skip(start) {
        let trimmed = line.text.trim_start();
        let mark = fence_mark(trimmed);
        match fence {
            Some(open) => {
                if mark.starts_with(open) && trimmed[mark.len()..].trim().is_empty() {
                    fence = None;
                }
            }
            None if !mark.is_empty() => fence = Some(mark),
            None => {
                if let Some(cue) = after_cue_prefix(&line.text) {
                    return Some((i, cue.trim().to_string()));
                }
            }
        }
    }
    let first = (start..doc.lines.len()).find(|&i| !doc.lines[i].text.trim().is_empty())?;
    let alone = doc
        .lines
        .get(first + 1)
        .is_none_or(|l| l.text.trim().is_empty());
    let text = &doc.lines[first].text;
    (alone && is_plain_text(text)).then(|| (first, text.trim().to_string()))
}

/// What follows `Cue:` (any case) on a line that starts with it.
pub(crate) fn after_cue_prefix(line: &str) -> Option<&str> {
    let prefix = line.get(..4)?;
    prefix.eq_ignore_ascii_case("cue:").then(|| &line[4..])
}

/// The run of three or more backticks or tildes opening `line`, or "".
fn fence_mark(line: &str) -> &str {
    let Some(c @ ('`' | '~')) = line.chars().next() else {
        return "";
    };
    let run = line.len() - line.trim_start_matches(c).len();
    if run >= 3 { &line[..run] } else { "" }
}

/// Not indented, and not the start of a heading, quote, list, table, fence, HTML or image.
pub(crate) fn is_plain_text(line: &str) -> bool {
    let numbered = line
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .starts_with(['.', ')'])
        && line.starts_with(|c: char| c.is_ascii_digit());
    !(line.starts_with(char::is_whitespace)
        || line.starts_with(['#', '>', '-', '*', '+', '|', '<'])
        || line.starts_with("![")
        || !fence_mark(line).is_empty()
        || numbered)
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
