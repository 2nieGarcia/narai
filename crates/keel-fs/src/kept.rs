//! Undo for a list of changes: the bytes of each file before, and put back only what nothing else
//! has touched since.

use std::path::{Path, PathBuf};

use crate::{Error, delete_file, one_writer, read_bytes, write_atomic};

/// A file's bytes; `None` = there is no file.
type Bytes = Option<Vec<u8>>;

#[derive(Debug)]
struct File {
    path: PathBuf,
    before: Bytes,
    /// What the changes left there. `None` = not known, or something else wrote in between: such a
    /// file is never put back.
    after: Option<Bytes>,
}

/// Files as they were before a list of changes.
#[derive(Debug, Default)]
pub struct Kept {
    files: Vec<File>,
    together: Vec<Vec<PathBuf>>,
}

/// Read each file before it is changed.
pub fn keep(paths: &[PathBuf]) -> Result<Kept, Error> {
    let mut kept = Kept::default();
    for path in paths {
        if !kept.files.iter().any(|f| &f.path == path) {
            let before = read_bytes(path)?;
            kept.files.push(File {
                path: path.clone(),
                after: Some(before.clone()),
                before,
            });
        }
    }
    Ok(kept)
}

fn holds(path: &Path, bytes: &Bytes) -> bool {
    read_bytes(path).is_ok_and(|now| now == *bytes)
}

fn put(path: &Path, bytes: &Bytes) -> bool {
    match bytes {
        Some(bytes) => write_atomic(path, bytes).is_ok(),
        None => delete_file(path).is_ok(),
    }
}

impl Kept {
    /// Nothing changed, so there is nothing to put back.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// These files hold one change between them (a move), so they go back together or not at all:
    /// half a move undone could drop the task from both.
    pub fn together(&mut self, paths: &[PathBuf]) {
        self.together.push(paths.to_vec());
    }

    /// Run one change of the list. A file that something else wrote since the last one is out: its
    /// new bytes would pass for the list's own, and Undo would erase them.
    pub fn step<T>(&mut self, change: impl FnOnce() -> T) -> T {
        for f in &mut self.files {
            f.after = f.after.take().filter(|last| holds(&f.path, last));
        }
        let out = change();
        for f in &mut self.files {
            if f.after.is_some() {
                f.after = read_bytes(&f.path).ok();
            }
        }
        out
    }

    /// Call once every change is written: only the files that changed are kept.
    #[must_use]
    pub fn finish(mut self) -> Kept {
        self.files.retain(|f| f.after.as_ref() != Some(&f.before));
        self
    }

    /// `left` and every file tied to one in it by a move, directly or along other moves.
    fn spread(&self, left: &mut Vec<PathBuf>) {
        let mut held = 0;
        while held != left.len() {
            held = left.len();
            for group in &self.together {
                if group.iter().any(|p| left.contains(p)) {
                    for f in &self.files {
                        if group.contains(&f.path) && !left.contains(&f.path) {
                            left.push(f.path.clone());
                        }
                    }
                }
            }
        }
    }

    /// Put back every file that still holds what the changes left there, and remove the ones they
    /// created. Returns the files left alone because something else changed them since.
    pub fn restore(&self) -> Vec<PathBuf> {
        let _guard = one_writer();
        let untouched = |f: &File| f.after.as_ref().is_some_and(|a| holds(&f.path, a));
        let mut left: Vec<PathBuf> = (self.files.iter())
            .filter(|f| !untouched(f))
            .map(|f| f.path.clone())
            .collect();
        self.spread(&mut left);
        let mut back = Vec::new();
        for f in &self.files {
            if left.contains(&f.path) {
                continue;
            }
            // Looked at again right before the write, as `edit` does.
            if untouched(f) && put(&f.path, &f.before) {
                back.push(f);
                continue;
            }
            // The other half of a move must not stay undone alone.
            left.push(f.path.clone());
            self.spread(&mut left);
            for done in back.iter().filter(|b: &&&File| left.contains(&b.path)) {
                if let Some(after) = &done.after
                    && holds(&done.path, &done.before)
                {
                    put(&done.path, after);
                }
            }
            back.retain(|b| !left.contains(&b.path));
        }
        left
    }
}
