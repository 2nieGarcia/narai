//! YAML frontmatter, read-only.
//!
//! We parse frontmatter but never re-serialise it. Section 9 of spec/FORMAT.md requires that
//! unrecognised keys and the user's original formatting survive a write, and no YAML dumper
//! preserves comments, key order and quoting styles faithfully. Editing frontmatter is therefore a
//! textual line edit, not a load-modify-dump cycle.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use yaml_rust2::{Yaml, YamlLoader};

use crate::text::Doc;

/// A frontmatter value, reduced to what the format reads. Numbers keep their written form as
/// `Str`, which is how every reader below treats them anyway.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    Str(String),
    List(Vec<Value>),
    /// A nested mapping, or anything else no field of this format accepts.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frontmatter {
    pub data: BTreeMap<String, Value>,
    /// Index of the opening `---` line.
    pub start_index: usize,
    /// Index of the closing delimiter line.
    pub end_index: usize,
}

static DELIMITER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(-{3}|\.{3})\s*$").unwrap());

/// Extract frontmatter, or `None` when the document has none.
///
/// Malformed YAML also returns `None` rather than an error: an unparseable file must be surfaced
/// as read-only, never repaired by overwriting (spec section 9).
pub fn parse_frontmatter(doc: &Doc) -> Option<Frontmatter> {
    if doc.lines.first()?.text.trim() != "---" {
        return None;
    }
    let end_index = 1 + doc.lines[1..]
        .iter()
        .position(|l| DELIMITER_RE.is_match(&l.text))?;
    let body: Vec<&str> = doc.lines[1..end_index]
        .iter()
        .map(|l| l.text.as_str())
        .collect();
    // YAML 1.2 core schema: `2026-09-08` stays a string, and so do `yes` and `no`.
    let docs = YamlLoader::load_from_str(&body.join("\n")).ok()?;
    let data = match docs.as_slice() {
        [] | [Yaml::Null | Yaml::BadValue] => BTreeMap::new(),
        [Yaml::Hash(hash)] => hash
            .iter()
            .filter_map(|(k, v)| match value(k) {
                Value::Str(key) => Some((key, value(v))),
                Value::Bool(key) => Some((key.to_string(), value(v))),
                _ => None,
            })
            .collect(),
        _ => return None,
    };
    Some(Frontmatter {
        data,
        start_index: 0,
        end_index,
    })
}

fn value(yaml: &Yaml) -> Value {
    match yaml {
        Yaml::String(s) | Yaml::Real(s) => Value::Str(s.clone()),
        Yaml::Integer(i) => Value::Str(i.to_string()),
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Null => Value::Null,
        Yaml::Array(items) => Value::List(items.iter().map(value).collect()),
        _ => Value::Other,
    }
}

/// Coerce a frontmatter value to a trimmed string, or `None` when absent, empty or not scalar.
pub fn as_string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Coerce a frontmatter value to a string list, accepting a bare scalar as a single-item list.
pub fn as_string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().filter_map(|v| as_string(Some(v))).collect(),
        other => as_string(other).into_iter().collect(),
    }
}

pub fn as_boolean(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Str(s)) => s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// Write `text` as a one-line YAML value: plain when YAML reads it back as the same text,
/// otherwise double-quoted. Decided by parsing it back, not by re-implementing YAML's rules.
pub fn yaml_scalar(text: &str) -> String {
    let text = one_line(text);
    if reads_back(&text, &Value::Str(text.clone())) {
        text
    } else {
        quote(&text)
    }
}

/// Write items as a one-line YAML flow list, quoting them only when the plain form misreads.
pub fn yaml_list(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|i| one_line(i)).collect();
    let plain = format!("[{}]", items.join(", "));
    let expected = Value::List(items.iter().cloned().map(Value::Str).collect());
    if reads_back(&plain, &expected) {
        plain
    } else {
        format!(
            "[{}]",
            items
                .iter()
                .map(|i| quote(i))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn one_line(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .filter(|c| *c == '\t' || !c.is_control())
        .collect();
    text.trim().to_string()
}

/// A double-quoted scalar. Unusual whitespace is escaped so no YAML reader can take it for a
/// line break or trim it away.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() || (c.is_whitespace() && c != ' ') || c == '\u{FEFF}' => {
                out.push_str(&format!("\\u{:04X}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn reads_back(yaml: &str, expected: &Value) -> bool {
    let Ok(docs) = YamlLoader::load_from_str(&format!("k: {yaml}")) else {
        return false;
    };
    match docs.as_slice() {
        [Yaml::Hash(hash)] => {
            hash.get(&Yaml::String("k".into())).map(value).as_ref() == Some(expected)
        }
        _ => false,
    }
}
