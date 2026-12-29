//! keel-fs: the only part of Narai that touches the disk.
//!
//! It loads a vault folder into keel-core's model and edits files under the rules in
//! docs/ARCHITECTURE.md ("Sync is a filesystem problem"): read-verify-write, atomic replace with
//! retries for Windows' transient locks, unreadable files quarantined and never written, conflict
//! copies surfaced and never touched, and no file held open longer than one read or write.

mod bucket_ops;
mod kept;
mod links;

pub use bucket_ops::{
    MoveError, create_file, delete_bucket, move_task, move_task_at, rename_bucket,
};
pub use kept::{Kept, keep};
pub use links::{LINKED_FILE, Link, LinkState, clashes, link_state, load_links};

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread::sleep;
use std::time::Duration;

use chrono::{DateTime, NaiveDateTime, TimeZone, Timelike};

use keel_core::conflicts::{detect_conflict, is_task_copy, possible_originals};
use keel_core::counters::parse_counter;
use keel_core::daily::parse_daily;
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::EditResult;
use keel_core::frontmatter::parse_frontmatter;
use keel_core::habit::parse_habit;
use keel_core::tasks::parse_tasks;
use keel_core::text::split_lines;
use keel_core::vault::{Config, Vault, parse_config};

/// Everything the app needs from one read of the vault.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub vault: Vault,
    pub config: Config,
    /// Sync conflict copies of vault files, relative to the vault root. Never parsed or touched.
    pub conflicts: Vec<String>,
    /// Files that could not be read safely, relative to the vault root. Never written.
    pub unreadable: Vec<String>,
    /// The vault declares a format version this build cannot read, so nothing may be written.
    pub read_only: bool,
}

#[derive(Debug)]
pub enum Error {
    /// The folder does not exist or has no `habits/` directory (spec section 2).
    NotAVault(PathBuf),
    /// Not valid UTF-8, or contains NUL bytes: probably truncated or corrupted by a sync.
    Unreadable(PathBuf),
    /// The file changed underneath every attempt to edit it.
    KeptChanging(PathBuf),
    /// Another program kept the file locked (or it is read-only) past the retry budget.
    Locked(PathBuf),
    /// A move or rename would land on something that is already there.
    Exists(PathBuf),
    /// A bucket cannot be deleted while this file or folder holds anything but tasks.
    NotEmpty(PathBuf),
    Io(PathBuf, io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotAVault(p) => {
                write!(f, "{} is not a Narai vault (no habits folder)", p.display())
            }
            Error::Unreadable(p) => write!(
                f,
                "{} looks damaged, so Narai will not change it",
                p.display()
            ),
            Error::KeptChanging(p) => {
                write!(f, "{} kept changing while Narai tried to save", p.display())
            }
            Error::Locked(p) => write!(
                f,
                "{} is locked by another program or read-only",
                p.display()
            ),
            Error::Exists(p) => write!(f, "{} already exists", p.display()),
            Error::NotEmpty(p) => write!(f, "{} holds more than tasks", p.display()),
            Error::Io(p, e) if e.kind() == io::ErrorKind::NotFound => write!(
                f,
                "{} is no longer in your folder",
                p.file_name().unwrap_or(p.as_os_str()).to_string_lossy()
            ),
            Error::Io(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for Error {}

/// Attempts at read-verify-write before giving up on a file that keeps changing.
const MAX_ATTEMPTS: usize = 3;
/// Lock retries back off 50, 100, 200, 400, 800 ms: about 1.5 s of waiting in total.
const FIRST_DELAY: Duration = Duration::from_millis(50);
const LAST_DELAY: Duration = Duration::from_millis(800);

/// The hour a new day starts, 0-11 (0 = midnight). Process-wide, so every reader and writer of
/// "today" agrees on the date.
static DAY_START: AtomicU32 = AtomicU32::new(0);

/// Set the hour a new day starts; anything past 11 counts as 11.
pub fn set_day_start(hour: u32) {
    DAY_START.store(hour.min(11), Ordering::Relaxed);
}

/// Today on the local calendar, the only date this format knows about (spec section 6). Before the
/// day-start hour it is still the previous date.
pub fn today() -> NaiveDate {
    day_of(
        chrono::Local::now().naive_local(),
        DAY_START.load(Ordering::Relaxed),
    )
}

/// The date `now` belongs to when days start at `hour`.
fn day_of(now: NaiveDateTime, hour: u32) -> NaiveDate {
    if now.hour() < hour {
        now.date().pred_opt().unwrap_or(now.date())
    } else {
        now.date()
    }
}

/// Local minus UTC, in minutes, right now (for reading calendar feeds).
pub fn utc_offset_minutes() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

/// The first moment of `date` here, as RFC 3339.
pub fn day_begins(date: NaiveDate) -> String {
    midnight_in(&chrono::Local, date)
}

/// An RFC 3339 time on the local clock: its date and the minute after midnight.
pub fn local_clock(rfc3339: &str) -> Option<(NaiveDate, u16)> {
    clock_in(&chrono::Local, rfc3339)
}

/// Where the clocks skip midnight, the day begins at the first hour there is.
fn midnight_in<Z: TimeZone>(zone: &Z, date: NaiveDate) -> String
where
    Z::Offset: std::fmt::Display,
{
    (0..4)
        .find_map(|h| {
            zone.from_local_datetime(&date.and_hms_opt(h, 0, 0)?)
                .earliest()
        })
        .map(|t| t.to_rfc3339())
        .unwrap_or_default()
}

fn clock_in<Z: TimeZone>(zone: &Z, rfc3339: &str) -> Option<(NaiveDate, u16)> {
    let then = DateTime::parse_from_rfc3339(rfc3339).ok()?;
    let here = then.with_timezone(zone).naive_local();
    Some((here.date(), (here.hour() * 60 + here.minute()) as u16))
}

/// The local time of day as `HH:MM`, for the display-only start of a focus session (spec section 6).
pub fn now_hhmm() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// Start a vault at `root`. A vault is identified by its `habits/` folder; everything else is
/// created lazily on first use (spec section 2).
pub fn create_vault(root: &Path) -> Result<(), Error> {
    let habits = root.join("habits");
    fs::create_dir_all(&habits).map_err(|e| Error::Io(habits, e))
}

/// Read the vault. Daily files dated before `since` are listed but never opened, so startup costs
/// the same with ten years of history as with one month. That matters on Windows, where each open
/// costs ~70 µs warm and over a millisecond for a file not yet scanned, and in OneDrive Files
/// On-Demand folders, where opening a file downloads it. Callers pass
/// `keel_core::vault::history_start(today)`.
pub fn load(root: &Path, since: NaiveDate) -> Result<Snapshot, Error> {
    if !root.join("habits").is_dir() {
        return Err(Error::NotAVault(root.to_path_buf()));
    }
    let mut s = Snapshot::default();

    for (name, path) in md_files(&root.join("habits"))? {
        let rel = format!("habits/{name}");
        if detect_conflict(&name, false).is_some() {
            s.conflicts.push(rel);
            continue;
        }
        match read_text(&path) {
            Read::Missing => {}
            Read::Unreadable => s.unreadable.push(rel),
            Read::Text(text) => {
                let doc = split_lines(&text);
                let opens_frontmatter = doc.lines.first().is_some_and(|l| l.text.trim() == "---");
                if opens_frontmatter && parse_frontmatter(&doc).is_none() {
                    s.unreadable.push(rel);
                } else if let Some(habit) = parse_habit(&text, name.strip_suffix(".md").unwrap()) {
                    s.vault.habits.push(habit);
                }
            }
        }
    }

    let known: Vec<_> = (s.vault.habits.iter())
        .map(|h| (h.slug.clone(), h.name.clone()))
        .collect();
    s.vault.habits.retain(|h| {
        let copy = is_named_copy(&h.slug, &h.name, &known);
        if copy {
            s.conflicts.push(format!("habits/{}.md", h.slug));
        }
        !copy
    });

    // A missing counters/ folder is fine: it simply means no counters yet (spec section 3.1).
    for (name, path) in md_files(&root.join("counters"))? {
        let rel = format!("counters/{name}");
        if detect_conflict(&name, false).is_some() {
            s.conflicts.push(rel);
            continue;
        }
        match read_text(&path) {
            Read::Missing => {}
            Read::Unreadable => s.unreadable.push(rel),
            Read::Text(text) => {
                let doc = split_lines(&text);
                let opens_frontmatter = doc.lines.first().is_some_and(|l| l.text.trim() == "---");
                if opens_frontmatter && parse_frontmatter(&doc).is_none() {
                    s.unreadable.push(rel);
                } else if let Some(counter) =
                    parse_counter(&text, name.strip_suffix(".md").unwrap())
                {
                    s.vault.counters.push(counter);
                }
            }
        }
    }

    let known: Vec<_> = (s.vault.counters.iter())
        .map(|c| (c.slug.clone(), c.name.clone()))
        .collect();
    s.vault.counters.retain(|c| {
        let copy = is_named_copy(&c.slug, &c.name, &known);
        if copy {
            s.conflicts.push(format!("counters/{}.md", c.slug));
        }
        !copy
    });

    for (name, path) in md_files(&root.join("daily"))? {
        let rel = format!("daily/{name}");
        if detect_conflict(&name, true).is_some() {
            s.conflicts.push(rel);
            continue;
        }
        // Anything else in daily/ is not ours to read.
        let Some(date) = name.strip_suffix(".md").and_then(parse_iso_date) else {
            continue;
        };
        if date < since {
            continue;
        }
        match read_text(&path) {
            Read::Missing => {}
            Read::Unreadable => s.unreadable.push(rel),
            Read::Text(text) => s.vault.days.push(parse_daily(&text, date)),
        }
    }

    // The root may be a whole Obsidian vault: only conflict copies of our own files concern us.
    for (name, path) in md_files(root)? {
        let original = detect_conflict(&name, false).and_then(|c| c.original_name);
        if matches!(original.as_deref(), Some("tasks.md" | "habits.config.md"))
            || (name.starts_with("tasks-")
                && matches!(read_text(&path), Read::Text(text) if copies_a_task_file(root, &name, &text)))
        {
            s.conflicts.push(name);
        }
    }

    match read_text(&root.join("tasks.md")) {
        Read::Missing => {}
        Read::Unreadable => s.unreadable.push("tasks.md".into()),
        Read::Text(text) => s.vault.tasks = parse_tasks(&text),
    }

    let mut buckets = BTreeSet::new();
    walk_buckets(&root.join("tasks"), "", 0, &mut s, &mut buckets);
    // Every ancestor of a bucket is a bucket too.
    let ancestors: Vec<String> = buckets
        .iter()
        .flat_map(|b| b.match_indices('/').map(|(i, _)| b[..i].to_string()))
        .collect();
    buckets.extend(ancestors);
    s.vault.buckets = buckets.into_iter().collect();

    let config = match read_text(&root.join("habits.config.md")) {
        Read::Missing => Some(Config::default()),
        Read::Text(text) => parse_config(&text),
        Read::Unreadable => None,
    };
    match config {
        Some(config) => {
            s.read_only = config.format_version > 1;
            s.config = config;
        }
        // A version we cannot read is not assumed to be one we can write.
        None => {
            s.unreadable.push("habits.config.md".into());
            s.read_only = true;
        }
    }

    Ok(s)
}

/// A habit or counter with the name of the one its file would be a copy of (spec section 10).
fn is_named_copy(slug: &str, name: &str, known: &[(String, String)]) -> bool {
    possible_originals(slug).any(|o| known.iter().any(|(s, n)| s == o && n == name))
}

/// `text`, read from `dir`/`name`, is another device's copy of a task file beside it.
fn copies_a_task_file(dir: &Path, name: &str, text: &str) -> bool {
    let stem = name.strip_suffix(".md").unwrap_or(name);
    possible_originals(stem).any(|o| {
        matches!(read_text(&dir.join(format!("{o}.md"))), Read::Text(original) if is_task_copy(text, &original))
    })
}

const MAX_BUCKET_DEPTH: usize = 32;

/// Walk `tasks/` (spec section 5.1): folders are buckets, `.md` files are buckets whose tasks are
/// loaded, conflict copies are only listed. Symlinks and other files are skipped. `rel` is the
/// bucket path of `dir`, "" at the top.
fn walk_buckets(
    dir: &Path,
    rel: &str,
    depth: usize,
    s: &mut Snapshot,
    buckets: &mut BTreeSet<String>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e)))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, entry) in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if kind.is_dir() {
            if depth < MAX_BUCKET_DEPTH {
                buckets.insert(path_rel.clone());
                walk_buckets(&entry.path(), &path_rel, depth + 1, s, buckets);
            }
        } else if kind.is_file() && name.ends_with(".md") {
            let file_rel = format!("tasks/{path_rel}");
            if detect_conflict(&name, false).is_some() {
                s.conflicts.push(file_rel);
                continue;
            }
            match read_text(&entry.path()) {
                Read::Missing => {}
                Read::Unreadable => s.unreadable.push(file_rel),
                Read::Text(text) if copies_a_task_file(dir, &name, &text) => {
                    s.conflicts.push(file_rel);
                }
                Read::Text(text) => {
                    let bucket = path_rel.strip_suffix(".md").unwrap_or(&path_rel);
                    buckets.insert(bucket.to_string());
                    for mut task in parse_tasks(&text) {
                        task.bucket = bucket.to_string();
                        s.vault.tasks.push(task);
                    }
                }
            }
        }
    }
}

// A shortcut, the timer and the screen can save at the same moment: one at a time, or a check
// and its rename could straddle another thread's write.
fn one_writer() -> MutexGuard<'static, ()> {
    static ONE_WRITER: Mutex<()> = Mutex::new(());
    ONE_WRITER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Apply `intent` to the file at `path` and save the result. Returns whether anything was written.
///
/// `initial` is the content to start from when the file does not exist yet; it is only written if
/// the intent actually changes it, so a no-op never creates a file. If the file changes while the
/// intent runs (another device's sync landing), the intent is re-applied to the fresh content
/// rather than overwriting it.
pub fn edit(
    path: &Path,
    initial: Option<&str>,
    mut intent: impl FnMut(&str) -> EditResult,
) -> Result<bool, Error> {
    let _guard = one_writer();
    for _ in 0..MAX_ATTEMPTS {
        let before = read_bytes(path)?;
        let text = match &before {
            Some(bytes) => decode(bytes).ok_or_else(|| Error::Unreadable(path.to_path_buf()))?,
            None => initial
                .ok_or_else(|| Error::Io(path.to_path_buf(), io::ErrorKind::NotFound.into()))?,
        };
        let result = intent(text);
        if !result.changed {
            return Ok(false);
        }
        if read_bytes(path)? != before {
            continue;
        }
        write_atomic(path, result.text.as_bytes())?;
        return Ok(true);
    }
    Err(Error::KeptChanging(path.to_path_buf()))
}

/// Remove a file, waiting out the same transient locks as writes. A file already gone is fine.
pub fn delete_file(path: &Path) -> Result<(), Error> {
    match with_retry(|| fs::remove_file(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io_error(path, e)),
        _ => Ok(()),
    }
}

enum Read {
    Missing,
    Unreadable,
    Text(String),
}

fn read_text(path: &Path) -> Read {
    match read_bytes(path) {
        Ok(None) => Read::Missing,
        Ok(Some(bytes)) => decode(&bytes).map_or(Read::Unreadable, |t| Read::Text(t.to_string())),
        // Locked past the retries, permission denied, or a cloud placeholder whose sync client is
        // not running yet: show it as unreadable rather than failing the whole vault.
        Err(_) => Read::Unreadable,
    }
}

/// Text we are willing to edit: valid UTF-8 with no NUL bytes.
fn decode(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes)
        .ok()
        .filter(|t| !t.contains('\0'))
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match with_retry(|| fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_error(path, e)),
    }
}

/// Temp file in the same directory, flushed to disk, then renamed over the target, so a reader
/// (or a sync client) only ever sees the old file or the new one, never half of one.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    // `decode` would refuse this file from then on, and everything in it would be out of reach.
    if bytes.contains(&0) {
        let why = "the text holds a character that can't be saved";
        return Err(io_error(
            path,
            io::Error::new(io::ErrorKind::InvalidInput, why),
        ));
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| io_error(path, e))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.keel-tmp"));
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        with_retry(|| fs::rename(&tmp, path))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| io_error(path, e))
}

fn io_error(path: &Path, e: io::Error) -> Error {
    if is_transient_lock(&e) {
        Error::Locked(path.to_path_buf())
    } else {
        Error::Io(path.to_path_buf(), e)
    }
}

/// Windows reports a file held open by another program (OneDrive, antivirus, an editor) as access
/// denied, a sharing violation (32) or a lock violation (33). These usually clear within a second.
fn is_transient_lock(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33))
}

fn with_retry<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut delay = FIRST_DELAY;
    loop {
        match op() {
            Err(e) if is_transient_lock(&e) && delay <= LAST_DELAY => {
                sleep(delay);
                delay *= 2;
            }
            other => return other,
        }
    }
}

/// `*.md` files directly inside `dir`, sorted by name. A missing directory has none.
fn md_files(dir: &Path) -> Result<Vec<(String, PathBuf)>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::Io(dir.to_path_buf(), e)),
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .filter(|(name, _)| name.ends_with(".md"))
        .collect();
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_runs_from_its_start_hour() {
        let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let at = |date: NaiveDate, h, min| date.and_hms_opt(h, min, 0).unwrap();
        let mar1 = day(2026, 3, 1);
        assert_eq!(day_of(at(mar1, 1, 30), 4), day(2026, 2, 28));
        assert_eq!(day_of(at(mar1, 3, 59), 4), day(2026, 2, 28));
        assert_eq!(day_of(at(mar1, 4, 0), 4), mar1);
        assert_eq!(day_of(at(day(2026, 1, 1), 0, 0), 4), day(2025, 12, 31));
        assert_eq!(day_of(at(mar1, 0, 0), 0), mar1);
    }
}

#[cfg(test)]
mod day_tests {
    use chrono::{FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, TimeZone};

    use super::*;

    /// Like Santiago: clocks jump from 00:00 to 01:00 on 2026-09-06, UTC-4 before, UTC-3 after.
    #[derive(Clone)]
    struct Zone;

    fn hours(h: i32) -> FixedOffset {
        FixedOffset::east_opt(h * 3600).unwrap()
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    impl TimeZone for Zone {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            Zone
        }
        fn offset_from_local_date(&self, d: &NaiveDate) -> MappedLocalTime<FixedOffset> {
            self.offset_from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
        }
        fn offset_from_local_datetime(&self, l: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
            if *l < at("2026-09-06 00:00") {
                MappedLocalTime::Single(hours(-4))
            } else if *l < at("2026-09-06 01:00") {
                MappedLocalTime::None
            } else {
                MappedLocalTime::Single(hours(-3))
            }
        }
        fn offset_from_utc_date(&self, d: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
        }
        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            hours(if *utc < at("2026-09-06 04:00") {
                -4
            } else {
                -3
            })
        }
    }

    #[test]
    fn a_day_starts_at_its_first_hour_that_exists() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 9, d).unwrap();
        assert_eq!(midnight_in(&Zone, day(5)), "2026-09-05T00:00:00-04:00");
        assert_eq!(midnight_in(&Zone, day(6)), "2026-09-06T01:00:00-03:00");
        assert_eq!(midnight_in(&Zone, day(7)), "2026-09-07T00:00:00-03:00");
    }

    #[test]
    fn a_time_reads_on_the_local_clock_of_its_moment() {
        let read = |s| clock_in(&Zone, s).map(|(d, m)| (d.to_string(), m));
        let is = |d: &str, m| Some((d.to_string(), m));
        assert_eq!(read("2026-09-06T03:30:00Z"), is("2026-09-05", 23 * 60 + 30));
        assert_eq!(read("2026-09-06T04:00:00Z"), is("2026-09-06", 60));
        assert_eq!(read("2026-09-07T09:00:00+08:00"), is("2026-09-06", 22 * 60));
        assert_eq!(read("soon"), None);
    }
}
