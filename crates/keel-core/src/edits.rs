//! The write path. See section 9 of spec/FORMAT.md.
//!
//! Every function here takes the file's current text and returns new text. Nothing is serialised
//! from a model: we locate the one line that must change and splice it, so unknown frontmatter,
//! unknown headings, prose, indentation, line endings and the trailing-newline convention all
//! survive untouched.
//!
//! These functions are pure. Reading the file, re-checking it has not changed underneath us, and
//! replacing it atomically are the filesystem layer's job, not this module's.

use crate::checkbox::{parse_checkbox, set_checkbox_done};
use crate::counters::{Counter, counts_in, format_amount, matches, parse_counter};
use crate::daily::{Section, SectionName, entries_in, find_section, focus_in, split_note};
use crate::dates::{NaiveDate, WEEKDAYS};
use crate::frontmatter::{parse_frontmatter, yaml_list, yaml_scalar};
use crate::habit::{Goal, Habit, habit_keys, normalise_key};
use crate::habit::{Schedule, after_cue_prefix, cue_line, is_plain_text, parse_habit};
use crate::tasks::{DueFormat, extract_due, format_due, format_task_line};
use crate::text::{
    Doc, insert_lines, is_continuation, join_lines, one_line, remove_lines, split_lines,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditResult {
    pub text: String,
    /// False when the requested change was already true, so callers can skip the write entirely.
    pub changed: bool,
}

fn unchanged(text: &str) -> EditResult {
    EditResult {
        text: text.to_string(),
        changed: false,
    }
}

fn changed(doc: &Doc) -> EditResult {
    EditResult {
        text: join_lines(doc),
        changed: true,
    }
}

/// The primitive every completion edit goes through: set one checkbox's state and touch nothing
/// else. A line that is not a checkbox is left exactly as it is.
pub fn set_line_done(text: &str, line_index: usize, done: bool) -> EditResult {
    let mut doc = split_lines(text);
    let Some(line) = doc.lines.get_mut(line_index) else {
        return unchanged(text);
    };
    let next = set_checkbox_done(&line.text, done);
    if next == line.text {
        return unchanged(text);
    }
    line.text = next;
    changed(&doc)
}

pub use self::set_line_done as set_task_done;

/// Tick or untick a habit in a daily file, adding the line (and the section) if needed.
///
/// Unticking a habit that was never recorded is a no-op rather than a write: there is nothing to
/// undo, and creating a line to represent "not done" would be noise.
pub fn set_habit_done(text: &str, habit_name: &str, done: bool) -> EditResult {
    set_habit_done_among(text, habit_name, done, &[])
}

/// The same, knowing the other habits: a line that is another habit's full name ("Walk - 5km") is
/// never taken for this habit's line with a note (spec section 7).
pub fn set_habit_done_among(
    text: &str,
    habit_name: &str,
    done: bool,
    habits: &[Habit],
) -> EditResult {
    let mut doc = split_lines(text);
    let key = normalise_key(habit_name);
    let section = find_section(&doc, SectionName::Habits);

    let existing = entries_in(&doc, section.as_ref()).into_iter().find(|e| {
        let full = normalise_key(&e.raw_text);
        full == key
            || (normalise_key(&split_note(&e.raw_text).0) == key
                && !habits.iter().any(|h| habit_keys(h).any(|k| k == full)))
    });
    if let Some(entry) = existing {
        return set_line_done(text, entry.line_index, done);
    }
    if !done {
        return unchanged(text);
    }

    let line = format!("- [x] {}", one_line(habit_name).trim());
    match section {
        None => append_section(&mut doc, "Habits", line),
        Some(section) => {
            let at = insertion_point(&doc, &section);
            insert_lines(&mut doc, at, &[line]);
        }
    }
    changed(&doc)
}

/// The text with every due marker taken out.
fn strip_dues(text: &str) -> String {
    let mut text = text.to_string();
    while let (rest, Some(_)) = extract_due(&text) {
        text = rest;
    }
    text
}

/// A date that was chosen replaces any date typed in the text; the first marker would win otherwise.
fn without_due(text: &str, chosen: Option<NaiveDate>) -> String {
    if chosen.is_some() {
        strip_dues(text)
    } else {
        text.to_string()
    }
}

/// Append a task to tasks.md, after the last existing task line.
pub fn append_task(
    text: &str,
    task_text: &str,
    due: Option<NaiveDate>,
    format: DueFormat,
) -> EditResult {
    let trimmed = task_text.trim();
    if trimmed.is_empty() {
        return unchanged(text);
    }
    let mut doc = split_lines(text);
    let len = doc.lines.len();
    let at = last_top_level_checkbox(&doc, 0, len).map_or(len, |i| end_of_entry(&doc, i, len));
    insert_lines(
        &mut doc,
        at,
        &[format_task_line(&without_due(trimmed, due), due, format)],
    );
    changed(&doc)
}

/// The lines of the task entry at `line_index`: the task line plus its steps and continuation lines
/// (the same span `end_of_entry` uses). Empty when that line is not a top-level task.
pub fn task_entry(text: &str, line_index: usize) -> Vec<String> {
    let doc = split_lines(text);
    entry_span(&doc, line_index).map_or_else(Vec::new, |r| {
        doc.lines[r].iter().map(|l| l.text.clone()).collect()
    })
}

/// The line range of the top-level task entry starting at `index`.
fn entry_span(doc: &Doc, index: usize) -> Option<std::ops::Range<usize>> {
    let line = doc.lines.get(index)?;
    parse_checkbox(&line.text)
        .filter(|b| b.is_top_level())
        .map(|_| index..end_of_entry(doc, index, doc.lines.len()))
}

/// Remove the task entry at `line_index` (task line + its steps/continuation). Unchanged when that
/// line is not a top-level task. Every other line, and every line ending, stays byte-identical.
pub fn remove_task(text: &str, line_index: usize) -> EditResult {
    let mut doc = split_lines(text);
    let Some(span) = entry_span(&doc, line_index) else {
        return unchanged(text);
    };
    remove_lines(&mut doc, span.start, span.end);
    changed(&doc)
}

/// Remove the single line at `line_index`; every other line and line ending stays byte-identical.
pub fn remove_line(text: &str, line_index: usize) -> EditResult {
    let mut doc = split_lines(text);
    if line_index >= doc.lines.len() {
        return unchanged(text);
    }
    remove_lines(&mut doc, line_index, line_index + 1);
    changed(&doc)
}

/// Append an entry (as returned by `task_entry`) after the last task in the file, exactly where
/// `append_task` would put a new task line.
pub fn append_entry(text: &str, entry: &[String]) -> EditResult {
    if entry.is_empty() {
        return unchanged(text);
    }
    let mut doc = split_lines(text);
    let len = doc.lines.len();
    let at = last_top_level_checkbox(&doc, 0, len).map_or(len, |i| end_of_entry(&doc, i, len));
    insert_lines(&mut doc, at, entry);
    changed(&doc)
}

/// Where a new entry goes inside a section: after the last checkbox already there, so existing
/// order is never disturbed; otherwise immediately after the heading.
fn insertion_point(doc: &Doc, section: &Section) -> usize {
    last_top_level_checkbox(doc, section.start_index, section.end_index)
        .map_or(section.start_index, |i| {
            end_of_entry(doc, i, section.end_index)
        })
}

fn last_top_level_checkbox(doc: &Doc, from: usize, to: usize) -> Option<usize> {
    (from..to.min(doc.lines.len()))
        .rev()
        .find(|&i| parse_checkbox(&doc.lines[i].text).is_some_and(|b| b.is_top_level()))
}

/// One past the last line belonging to the entry at `index`, including any indented subtasks or
/// continuation lines. Inserting before those would tear a subtask away from its parent.
fn end_of_entry(doc: &Doc, index: usize, limit: usize) -> usize {
    let end = limit.min(doc.lines.len());
    (index + 1..end)
        .find(|&i| !is_continuation(&doc.lines[i].text))
        .unwrap_or(end)
}

/// Append a new `## <title>` section at end of file, separated by a blank line.
fn append_section(doc: &mut Doc, title: &str, body: String) {
    let mut block = Vec::new();
    if doc.lines.last().is_some_and(|l| !l.text.trim().is_empty()) {
        block.push(String::new());
    }
    block.push(format!("## {title}"));
    block.push(body);
    let len = doc.lines.len();
    insert_lines(doc, len, &block);
}

/// The initial content of a daily file, created lazily on the day's first write.
///
/// Deliberately just a title: sections are added when they first have something in them, so we
/// never leave a trail of empty scaffolding across the vault.
pub fn new_daily_file(date: NaiveDate) -> String {
    format!("# {date}\n")
}
/// Where the task that the view showed at `line_index`, reading `raw_text`, is now.
///
/// The file may have changed since the view was rendered (another device's sync, a hand edit).
/// The line is accepted where it was if it still reads the same; otherwise the one top-level task
/// with exactly that text anywhere in the file. With none or several the answer is `None`, because
/// ticking the wrong task is worse than showing the user a fresh view to try again on.
pub fn locate_task(text: &str, line_index: usize, raw_text: &str) -> Option<usize> {
    let doc = split_lines(text);
    let reads = |i: usize| {
        parse_checkbox(&doc.lines[i].text)
            .is_some_and(|b| b.is_top_level() && b.text.trim() == raw_text)
    };
    if line_index < doc.lines.len() && reads(line_index) {
        return Some(line_index);
    }
    let mut found = (0..doc.lines.len()).filter(|&i| reads(i));
    match (found.next(), found.next()) {
        (Some(i), None) => Some(i),
        _ => None,
    }
}

/// Replace a task's text, keeping its indent, marker, status character and spacing.
pub fn set_task_text(text: &str, line_index: usize, new_text: &str) -> EditResult {
    let new_text = one_line(new_text);
    let new_text = new_text.trim();
    let mut doc = split_lines(text);
    let Some(line) = doc.lines.get_mut(line_index) else {
        return unchanged(text);
    };
    let Some(b) = parse_checkbox(&line.text) else {
        return unchanged(text);
    };
    let pad = if b.pad.is_empty() { " " } else { b.pad };
    let next = format!(
        "{}{}{}[{}]{pad}{new_text}",
        b.indent, b.marker, b.gap, b.status
    );
    if new_text.is_empty() || next == line.text {
        return unchanged(text);
    }
    line.text = next;
    changed(&doc)
}

/// What the habit form collects (spec section 3).
pub struct HabitFields {
    pub name: String,
    pub identity: Option<String>,
    pub minimum: Option<String>,
    /// Already validated `HH:MM`, or `None`.
    pub time: Option<String>,
    pub days: Option<Vec<crate::dates::Weekday>>,
    pub created: NaiveDate,
    pub cue: Option<String>,
    pub goal: Option<Goal>,
}

/// The goal's frontmatter keys, each with its value as YAML.
fn goal_keys(goal: Option<&Goal>) -> [(&'static str, Option<String>); 4] {
    let text =
        |v: fn(&Goal) -> &Option<String>| goal.and_then(|g| v(g).as_deref().map(yaml_scalar));
    [
        ("target", goal.map(|g| format_amount(g.target))),
        ("unit", text(|g| &g.unit)),
        ("counter", text(|g| &g.counter)),
        ("bucket", text(|g| &g.bucket)),
    ]
}

/// A new habit file in the one form this writer emits. The cue becomes the body, which belongs to
/// the user from then on: only `set_cue` touches it, and only its cue line.
pub fn new_habit_file(fields: &HabitFields) -> String {
    let mut lines = vec!["---".to_string(), "type: habit".into()];
    lines.push(format!("name: {}", yaml_scalar(&fields.name)));
    for (key, value) in [("identity", &fields.identity), ("minimum", &fields.minimum)] {
        if let Some(v) = value.as_deref().filter(|v| !v.trim().is_empty()) {
            lines.push(format!("{key}: {}", yaml_scalar(v)));
        }
    }
    if let Some(t) = &fields.time {
        // Quoted so a YAML 1.1 reader does not turn 07:30 into a number.
        lines.push(format!("time: \"{t}\""));
    }
    match &fields.days {
        Some(days) if !days.is_empty() => lines.push(format!("days: {}", days_yaml(days))),
        _ => lines.push("frequency: daily".into()),
    }
    for (key, value) in goal_keys(fields.goal.as_ref()) {
        if let Some(v) = value {
            lines.push(format!("{key}: {v}"));
        }
    }
    lines.push(format!("created: {}", fields.created));
    lines.push("---".into());
    let text = lines.join("\n") + "\n";
    set_cue(&text, fields.cue.as_deref()).text
}

/// Weekdays as the format writes them: `[mon, fri]`, in calendar order.
pub fn days_yaml(days: &[crate::dates::Weekday]) -> String {
    let names: Vec<&str> = WEEKDAYS
        .iter()
        .filter(|(d, _)| days.contains(d))
        .map(|(_, name)| *name)
        .collect();
    format!("[{}]", names.join(", "))
}

/// Set one top-level frontmatter key to `value` (already YAML), or remove it with `None`.
///
/// A textual edit, never a YAML re-serialisation: the key's line and any continuation lines (a
/// block list) are replaced, or a new line goes just before the closing delimiter. Comments,
/// unknown keys, quoting, line endings and the body all survive. A file whose frontmatter does not
/// parse is left alone, so a damaged file is never "repaired".
pub fn set_frontmatter_field(text: &str, key: &str, value: Option<&str>) -> EditResult {
    let mut doc = split_lines(text);
    let Some(fm) = parse_frontmatter(&doc) else {
        return unchanged(text);
    };
    let is_key = |line: &str| {
        line.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with(':'))
    };
    let new_line = value.map(|v| format!("{key}: {v}"));
    match (1..fm.end_index).find(|&i| is_key(&doc.lines[i].text)) {
        Some(i) => {
            let end = (i + 1..fm.end_index)
                .find(|&j| !continues_value(&doc.lines[j].text))
                .unwrap_or(fm.end_index);
            match new_line {
                Some(line) if end == i + 1 && doc.lines[i].text == line => return unchanged(text),
                Some(line) => {
                    doc.lines[i].text = line;
                    doc.lines.drain(i + 1..end);
                }
                None => {
                    doc.lines.drain(i..end);
                }
            }
        }
        None => match new_line {
            Some(line) => insert_lines(&mut doc, fm.end_index, &[line]),
            None => return unchanged(text),
        },
    }
    changed(&doc)
}

/// An indented line or a `- item` of a block list, both still part of the key above.
fn continues_value(line: &str) -> bool {
    (line.starts_with(char::is_whitespace) && !line.trim().is_empty())
        || line == "-"
        || line.starts_with("- ")
}

/// Apply the habit form to an existing habit file. Only fields whose meaning changed are touched,
/// each as one line edit, so the diff is as small as the change. Renaming keeps history matching
/// by moving the old name into `aliases` (spec section 7).
pub fn update_habit_file(text: &str, fields: &HabitFields) -> EditResult {
    let Some(current) = parse_habit(text, "") else {
        return unchanged(text);
    };
    let filled = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let name = fields.name.trim();
    let mut changes: Vec<(&str, Option<String>)> = Vec::new();

    if name != current.name {
        let mut aliases = current.aliases.clone();
        if !aliases
            .iter()
            .any(|a| normalise_key(a) == normalise_key(&current.name))
        {
            aliases.push(current.name.clone());
        }
        aliases.retain(|a| normalise_key(a) != normalise_key(name));
        changes.push(("name", Some(yaml_scalar(name))));
        changes.push((
            "aliases",
            (!aliases.is_empty()).then(|| yaml_list(&aliases)),
        ));
    }
    for (key, now, wanted) in [
        ("identity", &current.identity, filled(&fields.identity)),
        ("minimum", &current.minimum, filled(&fields.minimum)),
    ] {
        if *now != wanted {
            changes.push((key, wanted.as_deref().map(yaml_scalar)));
        }
    }
    if current.time != fields.time {
        changes.push(("time", fields.time.as_ref().map(|t| format!("\"{t}\""))));
    }
    let wanted = match &fields.days {
        Some(days) if !days.is_empty() => Schedule::Days(
            WEEKDAYS
                .iter()
                .map(|(d, _)| *d)
                .filter(|d| days.contains(d))
                .collect(),
        ),
        _ => Schedule::Daily,
    };
    if wanted != current.schedule {
        match &wanted {
            Schedule::Days(days) => {
                changes.push(("days", Some(days_yaml(days))));
                changes.push(("frequency", None));
            }
            Schedule::Daily => {
                changes.push(("frequency", Some("daily".into())));
                changes.push(("days", None));
            }
        }
    }

    // Without a valid target the file has no goal, and its other keys stay until one is set.
    if current.goal != fields.goal {
        let old = goal_keys(current.goal.as_ref());
        for ((key, new), (_, old)) in goal_keys(fields.goal.as_ref()).into_iter().zip(old) {
            if current.goal.is_none() || new != old {
                changes.push((key, new));
            }
        }
    }

    let mut result = unchanged(text);
    for (key, value) in changes {
        let next = set_frontmatter_field(&result.text, key, value.as_deref());
        result = EditResult {
            changed: result.changed || next.changed,
            text: next.text,
        };
    }
    let next = set_cue(&result.text, fields.cue.as_deref());
    EditResult {
        changed: result.changed || next.changed,
        text: next.text,
    }
}

/// Change the cue line in a habit file's body and no other line.
pub fn set_cue(text: &str, cue: Option<&str>) -> EditResult {
    let mut doc = split_lines(text);
    let Some(fm) = parse_frontmatter(&doc) else {
        return unchanged(text);
    };
    let cue = cue
        .map(|c| one_line(c).trim().to_string())
        .filter(|c| !c.is_empty());
    let found = cue_line(&doc);
    let current = found.as_ref().map(|(_, c)| c).filter(|c| !c.is_empty());
    if current == cue.as_ref() {
        return unchanged(text);
    }
    let prefixed = |c: &str| {
        if is_plain_text(c) && after_cue_prefix(c).is_none() {
            c.to_string()
        } else {
            format!("Cue: {c}")
        }
    };
    let blank = |doc: &Doc, i: usize| doc.lines.get(i).is_some_and(|l| l.text.trim().is_empty());
    match (found, cue) {
        (Some((i, old)), Some(cue)) => {
            let line = &mut doc.lines[i].text;
            *line = match after_cue_prefix(line) {
                Some(rest) => {
                    let mut kept = line[..line.len() - rest.trim_start().len()].to_string();
                    if old.is_empty() && !kept.ends_with(char::is_whitespace) {
                        kept.push(' ');
                    }
                    kept + &cue
                }
                None => prefixed(&cue),
            };
        }
        (Some((i, _)), None) => {
            let next_blank = blank(&doc, i + 1);
            let doubled = blank(&doc, i - 1) && (next_blank || i + 1 == doc.lines.len());
            let from = if doubled && !next_blank { i - 1 } else { i };
            let to = if doubled && next_blank { i + 2 } else { i + 1 };
            remove_lines(&mut doc, from, to);
        }
        (None, Some(cue)) => {
            let at = fm.end_index + 1;
            let mut lines = vec![String::new(), prefixed(&cue)];
            if at < doc.lines.len() && !blank(&doc, at) {
                lines.push(String::new());
            }
            insert_lines(&mut doc, at, &lines);
        }
        (None, None) => return unchanged(text),
    }
    changed(&doc)
}

/// A readable file name for a new habit, unique among `taken` (compared case-insensitively, as
/// Windows does) and never one of the names Windows reserves.
pub fn habit_slug(name: &str, taken: &[String]) -> String {
    let mut slug = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    // Windows and Linux both stop at 255 bytes or characters for a name.
    let slug: String = slug.chars().take(80).collect();
    let mut slug = slug.trim_end_matches('-').to_string();
    const RESERVED: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if slug.is_empty() || RESERVED.contains(&slug.as_str()) {
        slug = if slug.is_empty() {
            "habit".into()
        } else {
            format!("{slug}-habit")
        };
    }
    let free = |s: &str| {
        !taken
            .iter()
            .any(|t| t.eq_ignore_ascii_case(s) || t.to_lowercase() == s)
    };
    (1..)
        .map(|n| {
            if n == 1 {
                slug.clone()
            } else {
                format!("{slug}-{n}")
            }
        })
        .find(|s| free(s))
        .unwrap()
}

/// What the counter form collects (spec section 3.1).
pub struct CounterFields {
    pub name: String,
    pub unit: Option<String>,
    pub step: Option<u64>,
    pub quick: Vec<u64>,
    pub target: Option<u64>,
    pub created: NaiveDate,
}

/// A new counter file in the one form this writer emits (spec section 3.1). Numbers are written
/// through `format_amount`, so they carry at most three decimals and no trailing zeros.
pub fn new_counter_file(f: &CounterFields) -> String {
    let mut lines = vec!["---".to_string(), "type: counter".into()];
    lines.push(format!("name: {}", yaml_scalar(&f.name)));
    if let Some(unit) = f.unit.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        lines.push(format!("unit: {}", yaml_scalar(unit)));
    }
    if let Some(step) = f.step {
        lines.push(format!("step: {}", format_amount(step)));
    }
    if !f.quick.is_empty() {
        let items: Vec<String> = f.quick.iter().map(|q| format_amount(*q)).collect();
        lines.push(format!("quick: [{}]", items.join(", ")));
    }
    if let Some(target) = f.target {
        lines.push(format!("target: {}", format_amount(target)));
    }
    lines.push(format!("created: {}", f.created));
    lines.push("---".into());
    lines.join("\n") + "\n"
}

/// Apply the counter form to an existing counter file, one `set_frontmatter_field` per changed key.
/// `created` and the body are never touched, and a rename keeps history matching by moving the old
/// name into `aliases` (spec section 7), exactly as `update_habit_file` does.
pub fn update_counter_file(text: &str, f: &CounterFields) -> EditResult {
    let Some(current) = parse_counter(text, "") else {
        return unchanged(text);
    };
    let filled = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    let name = f.name.trim();
    let mut changes: Vec<(&str, Option<String>)> = Vec::new();

    if name != current.name {
        let mut aliases = current.aliases.clone();
        if !aliases
            .iter()
            .any(|a| normalise_key(a) == normalise_key(&current.name))
        {
            aliases.push(current.name.clone());
        }
        aliases.retain(|a| normalise_key(a) != normalise_key(name));
        changes.push(("name", Some(yaml_scalar(name))));
        changes.push((
            "aliases",
            (!aliases.is_empty()).then(|| yaml_list(&aliases)),
        ));
    }

    if current.unit != filled(&f.unit) {
        changes.push(("unit", filled(&f.unit).as_deref().map(yaml_scalar)));
    }
    if f.step != Some(current.step) {
        changes.push(("step", f.step.map(format_amount)));
    }
    if f.quick != current.quick {
        changes.push((
            "quick",
            (!f.quick.is_empty()).then(|| {
                let items: Vec<String> = f.quick.iter().map(|q| format_amount(*q)).collect();
                format!("[{}]", items.join(", "))
            }),
        ));
    }
    if f.target != current.target {
        changes.push(("target", f.target.map(format_amount)));
    }

    let mut result = unchanged(text);
    for (key, value) in changes {
        let next = set_frontmatter_field(&result.text, key, value.as_deref());
        result = EditResult {
            changed: result.changed || next.changed,
            text: next.text,
        };
    }
    result
}

/// The writer form of a counter line: the current name, the amount with at most three decimals and
/// no trailing zeros, then ` <unit>` when the counter has one.
fn counter_line(counter: &Counter, milli: u64) -> String {
    let mut line = format!("- {}: {}", counter.name, format_amount(milli));
    if let Some(unit) = &counter.unit {
        line.push(' ');
        line.push_str(unit);
    }
    line
}

/// Add `delta` to a counter's count in the `## Counters` section. The first line matching the
/// counter (name or alias) is rewritten; a new line is inserted only when there is none and the
/// delta is positive. A count never goes below zero.
pub fn bump_counter(text: &str, counter: &Counter, delta: i64) -> EditResult {
    let mut doc = split_lines(text);
    let section = find_section(&doc, SectionName::Counters);

    if let Some(existing) = counts_in(&doc, section.as_ref())
        .into_iter()
        .find(|c| matches(counter, &c.name))
    {
        let new = (existing.milli as i128 + delta as i128).max(0) as u64;
        let line = counter_line(counter, new);
        if line == doc.lines[existing.line_index].text {
            return unchanged(text);
        }
        doc.lines[existing.line_index].text = line;
        return changed(&doc);
    }

    if delta <= 0 {
        return unchanged(text);
    }
    let line = counter_line(counter, delta as u64);
    match section {
        None => append_section(&mut doc, "Counters", line),
        Some(section) => {
            let at = (section.start_index..section.end_index)
                .rev()
                .find(|&i| is_list_item(&doc.lines[i].text))
                .map_or(section.start_index, |i| {
                    end_of_entry(&doc, i, section.end_index)
                });
            insert_lines(&mut doc, at, &[line]);
        }
    }
    changed(&doc)
}

/// The writer form of a session line: `- 25m`, `- 25m — 21:46`, `- 25m — label` or
/// `- 25m — 21:46 · label`.
fn focus_line(minutes: u32, label: Option<&str>, start: Option<&str>) -> String {
    let label = label
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty());
    match (start, label) {
        (Some(s), Some(l)) => format!("- {minutes}m — {s} · {l}"),
        (Some(s), None) => format!("- {minutes}m — {s}"),
        (None, Some(l)) => format!("- {minutes}m — {l}"),
        (None, None) => format!("- {minutes}m"),
    }
}

/// False when a session line with this label and start would be read back with another one: with no
/// start, a label that begins with a time takes the start's place.
pub fn label_reads_back(label: Option<&str>, start: Option<&str>) -> bool {
    let day = format!("## Focus\n{}\n", focus_line(1, label, start));
    let doc = split_lines(&day);
    let read = focus_in(&doc, find_section(&doc, SectionName::Focus).as_ref());
    read.first().is_some_and(|e| e.start.as_deref() == start)
}

/// Log a finished lock-in session under `## Focus` (see `focus_line`), after the last session
/// already there, creating the section on the day's first session.
pub fn append_focus(
    text: &str,
    minutes: u32,
    label: Option<&str>,
    start: Option<&str>,
) -> EditResult {
    if minutes == 0 {
        return unchanged(text);
    }
    let line = focus_line(minutes, label, start);
    let mut doc = split_lines(text);
    match find_section(&doc, SectionName::Focus) {
        None => append_section(&mut doc, "Focus", line),
        Some(section) => {
            let at = (section.start_index..section.end_index)
                .rev()
                .find(|&i| is_list_item(&doc.lines[i].text))
                .map_or(section.start_index, |i| {
                    end_of_entry(&doc, i, section.end_index)
                });
            insert_lines(&mut doc, at, &[line]);
        }
    }
    changed(&doc)
}

/// The line of the session the view showed, if it is still that session in `## Focus`.
pub fn locate_focus(
    text: &str,
    line_index: usize,
    minutes: u32,
    label: Option<&str>,
) -> Option<usize> {
    let doc = split_lines(text);
    let section = find_section(&doc, SectionName::Focus)?;
    focus_in(&doc, Some(&section))
        .iter()
        .find(|e| e.line_index == line_index)
        .filter(|e| e.minutes == minutes && e.label.as_deref() == label)
        .map(|e| e.line_index)
}

/// Rewrite one session line in writer form, keeping its start time.
pub fn set_focus(text: &str, line_index: usize, minutes: u32, label: Option<&str>) -> EditResult {
    let mut doc = split_lines(text);
    let start = find_section(&doc, SectionName::Focus)
        .and_then(|s| {
            focus_in(&doc, Some(&s))
                .into_iter()
                .find(|e| e.line_index == line_index)
        })
        .and_then(|e| e.start);
    let Some(line) = doc.lines.get_mut(line_index).filter(|_| minutes > 0) else {
        return unchanged(text);
    };
    let next = focus_line(minutes, label, start.as_deref());
    if next == line.text {
        return unchanged(text);
    }
    line.text = next;
    changed(&doc)
}

/// Remove one session line.
pub fn remove_focus(text: &str, line_index: usize) -> EditResult {
    let mut doc = split_lines(text);
    if line_index >= doc.lines.len() {
        return unchanged(text);
    }
    remove_lines(&mut doc, line_index, line_index + 1);
    changed(&doc)
}

/// A top-level Markdown list item, checkbox or not.
fn is_list_item(line: &str) -> bool {
    let rest = line.strip_prefix(['-', '*', '+']).or_else(|| {
        line.trim_start_matches(|c: char| c.is_ascii_digit())
            .strip_prefix(['.', ')'])
    });
    rest.is_some_and(|r| r.starts_with(char::is_whitespace))
        && !line.starts_with(char::is_whitespace)
}

/// Add steps under the task at `task_line`, after any it already has and with the same indent
/// (four spaces when it has none). Each step becomes one line; empty ones are dropped.
pub fn add_steps(text: &str, task_line: usize, steps: &[String]) -> EditResult {
    let steps: Vec<String> = steps
        .iter()
        .map(|s| one_line(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut doc = split_lines(text);
    let is_task = doc
        .lines
        .get(task_line)
        .and_then(|l| parse_checkbox(&l.text))
        .is_some_and(|b| b.is_top_level());
    if steps.is_empty() || !is_task {
        return unchanged(text);
    }
    let end = end_of_entry(&doc, task_line, doc.lines.len());
    let indent = (task_line + 1..end)
        .rev()
        .find_map(|i| parse_checkbox(&doc.lines[i].text).map(|b| b.indent.to_string()))
        .unwrap_or_else(|| "    ".into());
    let lines: Vec<String> = steps.iter().map(|s| format!("{indent}- [ ] {s}")).collect();
    insert_lines(&mut doc, end, &lines);
    changed(&doc)
}

/// Where a step the view showed is now: under its own task (found as `locate_task` does), and
/// only if exactly one step there reads `step`.
pub fn locate_step(text: &str, task_line: usize, task_raw: &str, step: &str) -> Option<usize> {
    let task = locate_task(text, task_line, task_raw)?;
    let doc = split_lines(text);
    let end = end_of_entry(&doc, task, doc.lines.len());
    let mut found = (task + 1..end)
        .filter(|&i| parse_checkbox(&doc.lines[i].text).is_some_and(|b| b.text.trim() == step));
    match (found.next(), found.next()) {
        (Some(i), None) => Some(i),
        _ => None,
    }
}

/// Move `span` so it sits before original line `dest` (outside `span`). Lines keep their own
/// endings, except that the one with no ending (a file's last line) stays last, so no line is ever
/// glued to the next.
fn relocate(doc: &mut Doc, span: std::ops::Range<usize>, dest: usize) {
    let len = span.len();
    let block: Vec<_> = doc.lines.drain(span.clone()).collect();
    let at = if dest > span.start { dest - len } else { dest };
    doc.lines.splice(at..at, block);
    let last = doc.lines.len() - 1;
    if let Some(p) = doc.lines.iter().position(|l| l.ending.is_empty())
        && p != last
    {
        doc.lines[p].ending = doc.lines[last].ending;
        // A blank last line cannot be unterminated: the file then simply ends with a newline.
        if !doc.lines[last].text.is_empty() {
            doc.lines[last].ending = "";
        }
    }
}

/// Move the top-level task entry at `line_index` so it is the `to_index`-th task of the file
/// (counted among the others; past the end means last). Unchanged when it is already there or the
/// line is not a top-level task.
pub fn move_entry(text: &str, line_index: usize, to_index: usize) -> EditResult {
    let mut doc = split_lines(text);
    let Some(span) = entry_span(&doc, line_index) else {
        return unchanged(text);
    };
    let tasks: Vec<usize> = (0..doc.lines.len())
        .filter(|&i| parse_checkbox(&doc.lines[i].text).is_some_and(|b| b.is_top_level()))
        .collect();
    let others: Vec<usize> = tasks.iter().copied().filter(|&i| i != span.start).collect();
    let to = to_index.min(others.len());
    if tasks.iter().position(|&i| i == span.start) == Some(to) {
        return unchanged(text);
    }
    let dest = match others.get(to) {
        Some(&i) => i,
        None => end_of_entry(&doc, others[to - 1], doc.lines.len()),
    };
    relocate(&mut doc, span, dest);
    changed(&doc)
}

/// Move one step of the task at `task_line` so it is that task's `to_index`-th step (past the end
/// means last). Unchanged when it is already there or `step_line` is not a step of that task.
pub fn move_step(text: &str, task_line: usize, step_line: usize, to_index: usize) -> EditResult {
    let mut doc = split_lines(text);
    let Some(task) = entry_span(&doc, task_line) else {
        return unchanged(text);
    };
    let steps: Vec<usize> = (task.start + 1..task.end)
        .filter(|&i| parse_checkbox(&doc.lines[i].text).is_some())
        .collect();
    let Some(rank) = steps.iter().position(|&i| i == step_line) else {
        return unchanged(text);
    };
    let others: Vec<usize> = steps.iter().copied().filter(|&i| i != step_line).collect();
    let to = to_index.min(others.len());
    if rank == to {
        return unchanged(text);
    }
    let dest = others.get(to).copied().unwrap_or(task.end);
    relocate(&mut doc, step_line..step_line + 1, dest);
    changed(&doc)
}

/// Replace, add or remove the due marker of the checkbox at `line_index`, keeping its indent,
/// marker, status character and the rest of the text. Unchanged when the date is already that.
pub fn set_task_due(
    text: &str,
    line_index: usize,
    due: Option<NaiveDate>,
    format: DueFormat,
) -> EditResult {
    let mut doc = split_lines(text);
    let Some(line) = doc.lines.get_mut(line_index) else {
        return unchanged(text);
    };
    let Some(b) = parse_checkbox(&line.text) else {
        return unchanged(text);
    };
    let (body, old) = extract_due(b.text);
    if old == due {
        return unchanged(text);
    }
    let body = strip_dues(&body);
    let pad = if b.pad.is_empty() { " " } else { b.pad };
    let mut next = format!("{}{}{}[{}]{pad}{body}", b.indent, b.marker, b.gap, b.status);
    if let Some(due) = due {
        next = format!("{} {}", next.trim_end(), format_due(due, format));
    }
    line.text = next;
    changed(&doc)
}
