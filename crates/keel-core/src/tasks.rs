//! The flat task list. See section 5 of spec/FORMAT.md.
//!
//! Open and completed tasks live in the same file and completion flips the box in place. Nothing
//! here ever moves a line, because a move that syncs halfway becomes a duplicate or a deletion.

use std::sync::LazyLock;

use regex::Regex;

use crate::checkbox::parse_checkbox;
use crate::dates::{NaiveDate, parse_iso_date};
use crate::text::{is_continuation, one_line, split_lines};

/// Which due-date form a writer emits, from `task_date_format` in habits.config.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DueFormat {
    /// `(due 2026-09-12)`
    #[default]
    Plain,
    /// The Obsidian Tasks form: a calendar emoji before the date.
    Emoji,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Task {
    /// Task text with the due-date marker removed.
    pub text: String,
    /// Full text as written, including the due-date marker.
    pub raw_text: String,
    pub done: bool,
    pub due: Option<NaiveDate>,
    /// Tags in `text`, without the `#`.
    pub tags: Vec<String>,
    pub line_index: usize,
    pub steps: Vec<Step>,
    /// Bucket path ("" for tasks.md). Set by the loader; parse_tasks leaves it empty.
    pub bucket: String,
}

/// One small step of a task: an indented checkbox directly under it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Step {
    pub text: String,
    pub done: bool,
    pub line_index: usize,
}

const CALENDAR: &str = "\u{1F4C5}";

// A tolerant reader accepts all three forms; a conservative writer emits one (spec section 5).
static DUE_PATTERNS: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        Regex::new(r"(?i)\s*\(due\s+([0-9]{4}-[0-9]{2}-[0-9]{2})\)").unwrap(),
        Regex::new(r"\s*\x{1F4C5}\s*([0-9]{4}-[0-9]{2}-[0-9]{2})").unwrap(),
        Regex::new(r"(?i)\s*\[due::\s*([0-9]{4}-[0-9]{2}-[0-9]{2})\]").unwrap(),
    ]
});

/// Split a task's text into the text without its due-date marker, and the due date. A
/// date-shaped string that is not a real calendar date is left in the text.
pub fn extract_due(raw_text: &str) -> (String, Option<NaiveDate>) {
    for pattern in DUE_PATTERNS.iter() {
        let Some(m) = pattern.captures(raw_text) else {
            continue;
        };
        let Some(due) = parse_iso_date(&m[1]) else {
            continue;
        };
        let whole = m.get(0).unwrap();
        let text = format!("{}{}", &raw_text[..whole.start()], &raw_text[whole.end()..]);
        return (text.trim().to_string(), Some(due));
    }
    (raw_text.trim().to_string(), None)
}

// The way Obsidian writes tags (spec section 5).
static TAG_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)#([\p{L}\p{M}\p{Nd}_/-]+)").unwrap());

/// The tags in a task's text, without the `#`, in order. A repeat in any case is dropped.
pub fn extract_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for m in TAG_PATTERN.captures_iter(text) {
        let tag = &m[1];
        let lower = tag.to_lowercase();
        if !tag.chars().all(char::is_numeric) && !tags.iter().any(|t| t.to_lowercase() == lower) {
            tags.push(tag.to_string());
        }
    }
    tags
}

pub(crate) fn format_due(due: NaiveDate, format: DueFormat) -> String {
    match format {
        DueFormat::Plain => format!("(due {due})"),
        DueFormat::Emoji => format!("{CALENDAR} {due}"),
    }
}

/// Render a full task line. Used when appending; never used to rewrite an existing line.
pub fn format_task_line(text: &str, due: Option<NaiveDate>, format: DueFormat) -> String {
    match due {
        Some(due) => format!(
            "- [ ] {} {}",
            one_line(text).trim(),
            format_due(due, format)
        ),
        None => format!("- [ ] {}", one_line(text).trim()),
    }
}

/// Every top-level checkbox in the file is a task. There is no required heading, so a user can
/// organise tasks.md with their own headings without the parser losing track.
pub fn parse_tasks(text: &str) -> Vec<Task> {
    let mut tasks: Vec<Task> = Vec::new();
    // Whether the current line still belongs to the last task (its steps and wrapped text).
    let mut in_task = false;
    for (i, line) in split_lines(text).lines.iter().enumerate() {
        match parse_checkbox(&line.text) {
            Some(b) if b.is_top_level() => {
                let raw_text = b.text.trim().to_string();
                let (text, due) = extract_due(&raw_text);
                let done = b.done;
                let tags = extract_tags(&text);
                tasks.push(Task {
                    text,
                    raw_text,
                    done,
                    due,
                    tags,
                    line_index: i,
                    steps: Vec::new(),
                    bucket: String::new(),
                });
                in_task = true;
            }
            Some(b) if in_task => {
                if let Some(task) = tasks.last_mut() {
                    let step = Step {
                        text: b.text.trim().to_string(),
                        done: b.done,
                        line_index: i,
                    };
                    task.steps.push(step);
                }
            }
            _ => in_task = in_task && is_continuation(&line.text),
        }
    }
    tasks
}
