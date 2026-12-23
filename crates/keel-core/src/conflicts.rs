//! Recognising sync conflict artifacts. See section 10 of spec/FORMAT.md.
//!
//! These files are never parsed as vault content and never deleted automatically. The app's only
//! job is to notice them and tell the user, because a conflict copy silently accumulating in a
//! folder is how people discover months later that they lost a week.

use std::sync::LazyLock;

use regex::Regex;

use crate::tasks::parse_tasks;
use crate::text::split_lines;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictSource {
    Syncthing,
    Dropbox,
    Nextcloud,
    OneDrive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictFile {
    pub file_name: String,
    pub source: ConflictSource,
    /// The file this is a conflicting copy of, when it can be recovered from the name.
    pub original_name: Option<String>,
}

// Order matters: the Dropbox pattern is a superset of the Nextcloud one, so the more specific
// pattern must be tried first or Nextcloud copies would be mislabelled as Dropbox.
static PATTERNS: LazyLock<[(ConflictSource, Regex); 3]> = LazyLock::new(|| {
    let re = |pattern| Regex::new(pattern).unwrap();
    [
        (
            ConflictSource::Syncthing,
            re(r"^(.*)\.sync-conflict-[0-9]{8}-[0-9]{6}-[^.]+(\.[^.]+)?$"),
        ),
        (
            ConflictSource::Nextcloud,
            re(r"^(.*) \(conflicted copy [0-9]{4}-[0-9]{2}-[0-9]{2}[^)]*\)(\.[^.]+)?$"),
        ),
        (
            ConflictSource::Dropbox,
            re(r"^(.*) \(conflicted copy .+\)(\.[^.]+)?$"),
        ),
    ]
});

/// OneDrive appends `-DEVICENAME` before the extension, which is indistinguishable from a filename
/// a user chose. Any device name is flagged inside `daily/`, where names are strictly dates.
static ONEDRIVE_DAILY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9]{4}-[0-9]{2}-[0-9]{2})-(.+)(\.md)$").unwrap());

/// Elsewhere only Windows' own default PC names count ("DESKTOP-4F7K2QX"): nobody names a bucket that.
static ONEDRIVE_PC_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.+)-(?:DESKTOP|LAPTOP|WIN)-[A-Z0-9]{7,}(\.md)$").unwrap());

pub fn detect_conflict(file_name: &str, in_daily_dir: bool) -> Option<ConflictFile> {
    let found = |source, original_name| {
        Some(ConflictFile {
            file_name: file_name.to_string(),
            source,
            original_name,
        })
    };
    for (source, re) in PATTERNS.iter() {
        if let Some(m) = re.captures(file_name) {
            let stem = m.get(1).map_or("", |g| g.as_str());
            let ext = m.get(2).map_or("", |g| g.as_str());
            return found(*source, (!stem.is_empty()).then(|| format!("{stem}{ext}")));
        }
    }
    if in_daily_dir && let Some(m) = ONEDRIVE_DAILY_RE.captures(file_name) {
        return found(
            ConflictSource::OneDrive,
            Some(format!("{}{}", &m[1], &m[3])),
        );
    }
    if let Some(m) = ONEDRIVE_PC_RE.captures(file_name) {
        return found(
            ConflictSource::OneDrive,
            Some(format!("{}{}", &m[1], &m[2])),
        );
    }
    None
}

pub fn is_conflict_file(file_name: &str, in_daily_dir: bool) -> bool {
    detect_conflict(file_name, in_daily_dir).is_some()
}

/// A Windows computer name: 1 to 15 letters, digits and hyphens, and never digits alone.
fn is_device_name(s: &str) -> bool {
    (1..=15).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !s.bytes().all(|b| b.is_ascii_digit())
}

/// The names `stem` could be a copy of if the rest of it is a computer's name: "Work-MY-PC" gives
/// "Work" and "Work-MY". The name proves nothing ("Work-Home" is a fine bucket), so the caller also
/// compares what is inside.
pub fn possible_originals(stem: &str) -> impl Iterator<Item = &str> {
    stem.match_indices('-')
        .map(|(i, _)| (&stem[..i], &stem[i + 1..]))
        .filter(|(name, device)| !name.is_empty() && is_device_name(device))
        .map(|(name, _)| name)
}

/// Whether a task file is a copy of `original`: the same first heading, which Narai sets to the
/// bucket's own name, and more than half of its tasks.
pub fn is_task_copy(text: &str, original: &str) -> bool {
    let heading = |t: &str| {
        let doc = split_lines(t);
        let line = doc.lines.iter().find(|l| !l.text.trim().is_empty())?;
        line.text.strip_prefix("# ").map(|h| h.trim().to_string())
    };
    let Some(title) = heading(text) else {
        return false;
    };
    if heading(original) != Some(title) {
        return false;
    }
    let theirs = parse_tasks(original);
    let mine = parse_tasks(text);
    let shared = mine
        .iter()
        .filter(|t| theirs.iter().any(|o| o.raw_text == t.raw_text))
        .count();
    shared * 2 > mine.len()
}
