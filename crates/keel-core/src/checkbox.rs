//! Checkbox line grammar. See section 8 of spec/FORMAT.md.
//!
//! We capture every piece of surrounding syntax (indent, marker, inner spacing) so that toggling a
//! box can rebuild the line with only the status character changed.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkbox<'a> {
    pub indent: &'a str,
    pub marker: &'a str,
    /// Whitespace between the marker and the opening bracket.
    pub gap: &'a str,
    /// The single character inside the brackets.
    pub status: &'a str,
    /// Whitespace between the closing bracket and the text.
    pub pad: &'a str,
    pub text: &'a str,
    pub done: bool,
}

// `[0-9]`, not `\d`: Rust's `\d` matches any Unicode digit, and list numbers are ASCII.
static CHECKBOX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)([-*+]|[0-9]+[.)])(\s+)\[(.)\](\s*)(.*)$").unwrap());

pub fn parse_checkbox(line: &str) -> Option<Checkbox<'_>> {
    let m = CHECKBOX_RE.captures(line)?;
    let group = |i| m.get(i).map_or("", |g| g.as_str());
    let status = group(4);
    Some(Checkbox {
        indent: group(1),
        marker: group(2),
        gap: group(3),
        status,
        pad: group(5),
        text: group(6),
        // Only `x` and `X` mean done. Every other character is an incomplete custom status.
        done: status == "x" || status == "X",
    })
}

impl Checkbox<'_> {
    /// True when the checkbox is at indent level zero, i.e. a real entry rather than a subtask.
    pub fn is_top_level(&self) -> bool {
        self.indent.is_empty()
    }
}

/// Rebuild a checkbox line with a new completion state, changing nothing else.
///
/// A custom status character (`/`, `>`, ...) already means "not done", so asking for
/// `done: false` leaves it alone rather than flattening it to a space and destroying the user's
/// intent.
pub fn set_checkbox_done(line: &str, done: bool) -> String {
    match parse_checkbox(line) {
        Some(b) if b.done != done => {
            let status = if done { "x" } else { " " };
            format!(
                "{}{}{}[{status}]{}{}",
                b.indent, b.marker, b.gap, b.pad, b.text
            )
        }
        _ => line.to_string(),
    }
}
