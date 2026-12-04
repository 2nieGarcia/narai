//! Daily files. See section 4 of spec/FORMAT.md.
//!
//! The daily file is the canonical record of what happened on one day. Everything here is
//! read-only analysis; edits live in edits.rs.

use std::sync::LazyLock;

use regex::Regex;

use crate::checkbox::parse_checkbox;
use crate::counters::{CountLine, counts_in};
use crate::dates::{NaiveDate, parse_time_of_day};
use crate::text::{Doc, split_lines};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionName {
    Habits,
    Tasks,
    Notes,
    Focus,
    Counters,
}

impl SectionName {
    fn heading(self) -> &'static str {
        match self {
            Self::Habits => "habits",
            Self::Tasks => "tasks",
            Self::Notes => "notes",
            Self::Focus => "focus",
            Self::Counters => "counters",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading_index: usize,
    pub level: usize,
    /// First line of content, i.e. `heading_index + 1`.
    pub start_index: usize,
    /// One past the last line of content.
    pub end_index: usize,
}

/// A checkbox entry found in a daily file, with the line it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Full text after the checkbox, before any note is split off.
    pub raw_text: String,
    pub done: bool,
    pub line_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyLog {
    pub date: NaiveDate,
    pub habits: Vec<Entry>,
    pub tasks: Vec<Entry>,
    pub notes: String,
    /// Lock-in sessions logged under `## Focus`, in file order.
    pub focus: Vec<FocusEntry>,
    /// Count lines logged under `## Counters`, in file order.
    pub counts: Vec<CountLine>,
}

/// One logged lock-in session: a duration, plus an optional local start time of day (spec section 4).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct FocusEntry {
    /// Index of the line in the file, as `split_lines` counts.
    pub line_index: usize,
    pub minutes: u32,
    pub label: Option<String>,
    /// Local wall-clock `HH:MM` the session started, when the line says so. A display hint.
    pub start: Option<String>,
}

static HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*$").unwrap());
static DASH_NOTE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)\s+(?:—|–|-{1,2})\s+(.*)$").unwrap());
static COLON_NOTE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([^:]+):\s+(.*)$").unwrap());

/// The level and text of a Markdown heading line.
fn heading(line: &str) -> Option<(usize, &str)> {
    let m = HEADING_RE.captures(line)?;
    Some((m[1].len(), m.get(2)?.as_str()))
}

/// Locate a named section by heading text, case-insensitively, at any heading level. The section
/// runs until the next heading of the same or shallower level, so subheadings nest correctly.
pub fn find_section(doc: &Doc, name: SectionName) -> Option<Section> {
    let (heading_index, level) = doc.lines.iter().enumerate().find_map(|(i, line)| {
        let (level, text) = heading(&line.text)?;
        (text.to_lowercase() == name.heading()).then_some((i, level))
    })?;
    let end_index = (heading_index + 1..doc.lines.len())
        .find(|&j| heading(&doc.lines[j].text).is_some_and(|(l, _)| l <= level))
        .unwrap_or(doc.lines.len());
    Some(Section {
        heading_index,
        level,
        start_index: heading_index + 1,
        end_index,
    })
}

/// Top-level checkbox entries within a section. Nested checkboxes are preserved but ignored.
pub(crate) fn entries_in(doc: &Doc, section: Option<&Section>) -> Vec<Entry> {
    let Some(section) = section else {
        return Vec::new();
    };
    (section.start_index..section.end_index)
        .filter_map(|i| {
            let b = parse_checkbox(&doc.lines[i].text).filter(|b| b.is_top_level())?;
            Some(Entry {
                raw_text: b.text.trim().to_string(),
                done: b.done,
                line_index: i,
            })
        })
        .collect()
}

pub fn parse_daily(text: &str, date: NaiveDate) -> DailyLog {
    let doc = split_lines(text);
    let notes = find_section(&doc, SectionName::Notes).map_or(String::new(), |s| {
        let lines: Vec<&str> = doc.lines[s.start_index..s.end_index]
            .iter()
            .map(|l| l.text.as_str())
            .collect();
        lines.join("\n").trim().to_string()
    });
    DailyLog {
        date,
        habits: entries_in(&doc, find_section(&doc, SectionName::Habits).as_ref()),
        tasks: entries_in(&doc, find_section(&doc, SectionName::Tasks).as_ref()),
        notes,
        focus: focus_in(&doc, find_section(&doc, SectionName::Focus).as_ref()),
        counts: counts_in(&doc, find_section(&doc, SectionName::Counters).as_ref()),
    }
}

/// Split an entry into its habit name and an optional free-text note.
///
/// Callers should try matching the full text first and only fall back to the split form, so a
/// habit whose own name contains a dash or colon still resolves (spec section 7).
pub fn split_note(raw_text: &str) -> (String, Option<String>) {
    for re in [&*DASH_NOTE_RE, &*COLON_NOTE_RE] {
        if let Some(m) = re.captures(raw_text)
            && !m[1].trim().is_empty()
        {
            return (m[1].trim().to_string(), Some(m[2].trim().to_string()));
        }
    }
    (raw_text.trim().to_string(), None)
}

// Writers emit `- 25m` or `- 25m — label`; readers also accept `min`, any case, and the note
// separators habit lines use (spec section 4).
static FOCUS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^[-*+]\s+([0-9]{1,4})\s*(?:minutes|mins|min|m)(?:\s*(?:—|–|-{1,2}|:)\s*(.*?))?\s*$",
    )
    .unwrap()
});

/// Lock-in sessions in a `## Focus` section. Lines that do not read as a session are preserved
/// and simply not counted.
pub(crate) fn focus_in(doc: &Doc, section: Option<&Section>) -> Vec<FocusEntry> {
    let Some(section) = section else {
        return Vec::new();
    };
    (section.start_index..section.end_index)
        .filter_map(|i| {
            let m = FOCUS_RE.captures(&doc.lines[i].text)?;
            let note = m.get(2).map_or("", |l| l.as_str().trim());
            let (start, label) = match (parse_time_of_day(note), note.split_once(" · ")) {
                (Some(t), _) => (Some(t), ""),
                (None, Some((t, rest))) if parse_time_of_day(t).is_some() => {
                    (parse_time_of_day(t), rest.trim())
                }
                _ => (None, note),
            };
            let label = Some(label).filter(|l| !l.is_empty());
            Some(FocusEntry {
                line_index: i,
                minutes: m[1].parse().ok()?,
                label: label.map(String::from),
                start,
            })
        })
        .collect()
}
