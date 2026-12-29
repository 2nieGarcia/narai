//! Bucket operations on disk (spec section 5.1): create, move a task, rename, delete.

use std::fs;
use std::io;
use std::path::Path;

use keel_core::buckets::only_tasks;
use keel_core::checkbox::parse_checkbox;
use keel_core::edits::{
    EditResult, append_entry, locate_task, move_entry, remove_task, task_entry,
};
use keel_core::tasks::parse_tasks;
use keel_core::text::split_lines;

use crate::{Error, decode, edit, io_error, read_bytes, with_retry, write_atomic};

/// Create a file with `text` unless it exists. Creates parent folders. Ok(false) if it existed.
pub fn create_file(path: &Path, text: &str) -> Result<bool, Error> {
    // shortcut: check-then-write, so two devices creating the same bucket in the same instant
    // could both write the same starter text; harmless, since it is only a heading.
    if path.exists() {
        return Ok(false);
    }
    write_atomic(path, text.as_bytes())?;
    Ok(true)
}

/// Why a task could not be moved between bucket files.
#[derive(Debug)]
pub enum MoveError {
    /// The task is no longer in the source file.
    Gone,
    /// Nothing was changed.
    Failed(Error),
    /// The task was written to the target but could not be removed from the source.
    Copied(Error),
}

/// Move one task entry from one bucket file to another. Writes the target first (creating it from
/// `target_initial` if missing; `None` = it must exist), then removes the entry from the source, re-locating it with
/// `keel_core::edits::locate_task`. If the source removal fails after the target write succeeded,
/// returns `MoveError::Copied` so the caller can say the task now exists in both.
pub fn move_task(
    source: &Path,
    line: usize,
    raw_text: &str,
    target: &Path,
    target_initial: Option<&str>,
) -> Result<(), MoveError> {
    move_task_at(source, line, raw_text, target, target_initial, None)
}

/// `move_task`, then place the task as the `index`-th task of the target (`None` = last).
pub fn move_task_at(
    source: &Path,
    line: usize,
    raw_text: &str,
    target: &Path,
    target_initial: Option<&str>,
    index: Option<usize>,
) -> Result<(), MoveError> {
    let bytes = read_bytes(source)
        .map_err(MoveError::Failed)?
        .ok_or(MoveError::Gone)?;
    let text = decode(&bytes).ok_or_else(|| MoveError::Failed(Error::Unreadable(source.into())))?;
    let entry = locate_task(text, line, raw_text)
        .map(|i| task_entry(text, i))
        .filter(|e| !e.is_empty())
        .ok_or(MoveError::Gone)?;

    edit(target, target_initial, |t| {
        let added = append_entry(t, &entry);
        let Some(to) = index else { return added };
        // The appended entry is the last top-level task of the result.
        let doc = split_lines(&added.text);
        let at = (0..doc.lines.len())
            .rev()
            .find(|&i| parse_checkbox(&doc.lines[i].text).is_some_and(|b| b.is_top_level()));
        match at {
            Some(at) => EditResult {
                text: move_entry(&added.text, at, to).text,
                changed: added.changed,
            },
            None => added,
        }
    })
    .map_err(MoveError::Failed)?;
    edit(source, None, |t| match locate_task(t, line, raw_text) {
        Some(i) => remove_task(t, i),
        None => EditResult {
            text: t.to_string(),
            changed: false,
        },
    })
    .map_err(MoveError::Copied)?;
    Ok(())
}

/// Rename/move a bucket: the folder `<from>` (if present) and the file `<from>.md` (if present) to
/// `<to>`. Refuses (Err) when `<to>` or `<to>.md` already exists. Creates `<to>`'s parent folder.
pub fn rename_bucket(tasks_dir: &Path, from: &str, to: &str) -> Result<(), Error> {
    let (from_dir, to_dir) = (tasks_dir.join(from), tasks_dir.join(to));
    let (from_file, to_file) = (
        tasks_dir.join(format!("{from}.md")),
        tasks_dir.join(format!("{to}.md")),
    );
    // Windows paths ignore case, so "school" -> "School" finds its own source as the target.
    let case_only = from.to_lowercase() == to.to_lowercase();
    for target in [&to_dir, &to_file] {
        if !case_only && target.exists() {
            return Err(Error::Exists(target.clone()));
        }
    }
    if !from_dir.exists() && !from_file.exists() {
        return Err(Error::Io(from_file, io::ErrorKind::NotFound.into()));
    }
    if let Some(parent) = to_file.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, e))?;
    }
    let rename = |a: &Path, b: &Path| with_retry(|| fs::rename(a, b)).map_err(|e| io_error(a, e));
    let moved_dir = from_dir.is_dir();
    if moved_dir {
        rename(&from_dir, &to_dir)?;
    }
    if from_file.is_file()
        && let Err(e) = rename(&from_file, &to_file)
    {
        if moved_dir {
            let _ = rename(&to_dir, &from_dir);
        }
        return Err(e);
    }
    Ok(())
}

/// Delete a bucket after moving its tasks into `parent_file`: refuses if the bucket's folder has
/// anything in it, or if its file is not `only_tasks`. Appends every task entry to the parent in one
/// edit, then deletes the bucket file, then the bucket folder if it exists and is empty.
pub fn delete_bucket(
    bucket_file: &Path,
    bucket_dir: &Path,
    parent_file: &Path,
    parent_initial: &str,
) -> Result<(), Error> {
    let has_folder = bucket_dir.is_dir();
    if has_folder
        && fs::read_dir(bucket_dir)
            .map_err(|e| io_error(bucket_dir, e))?
            .next()
            .is_some()
    {
        return Err(Error::NotEmpty(bucket_dir.into()));
    }
    let bytes = read_bytes(bucket_file)?;
    let text = match &bytes {
        Some(b) => decode(b).ok_or_else(|| Error::Unreadable(bucket_file.into()))?,
        None => "",
    };
    if !only_tasks(text) {
        return Err(Error::NotEmpty(bucket_file.into()));
    }
    let entries: Vec<Vec<String>> = parse_tasks(text)
        .iter()
        .map(|t| task_entry(text, t.line_index))
        .collect();
    if !entries.is_empty() {
        edit(parent_file, Some(parent_initial), |t| {
            let mut next = t.to_string();
            for entry in &entries {
                next = append_entry(&next, entry).text;
            }
            EditResult {
                text: next,
                changed: true,
            }
        })?;
    }
    if bytes.is_some() {
        // A sync may have added a task since it was read: keep the file rather than lose it.
        if read_bytes(bucket_file)? != bytes {
            return Err(Error::KeptChanging(bucket_file.into()));
        }
        with_retry(|| fs::remove_file(bucket_file)).map_err(|e| io_error(bucket_file, e))?;
    }
    if has_folder {
        fs::remove_dir(bucket_dir).map_err(|e| io_error(bucket_dir, e))?;
    }
    Ok(())
}
