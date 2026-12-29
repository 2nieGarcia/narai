//! Linked folders: a bucket whose file is the `narai.md` of a folder outside the vault. That one
//! file is all Narai reads or writes there.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use keel_core::tasks::parse_tasks;

use crate::{Read, Snapshot, read_text};

/// The only file of a linked folder.
pub const LINKED_FILE: &str = "narai.md";

#[derive(Clone, Debug)]
pub struct Link {
    pub bucket: String,
    pub folder: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Ok,
    NoFolder,
    NoFile,
    Unreadable,
    Clash,
}

/// The vault has a bucket of its own by this name, which wins over a link.
pub fn clashes(root: &Path, bucket: &str) -> bool {
    let tasks = root.join("tasks");
    tasks.join(bucket).is_dir() || tasks.join(format!("{bucket}.md")).exists()
}

pub fn link_state(root: &Path, link: &Link) -> LinkState {
    read_link(root, link).0
}

/// Whether the folder is there, found out in under a second: a network drive that is gone can block
/// for half a minute, and this runs on the main thread. One that hangs counts as gone until its
/// first look ends.
fn answers(folder: &Path) -> bool {
    static HANGING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let hanging = || HANGING.lock().unwrap_or_else(|e| e.into_inner());
    if hanging().contains(folder) {
        return false;
    }
    let (tell, told) = mpsc::channel();
    let looked = folder.to_path_buf();
    std::thread::spawn(move || {
        let there = looked.is_dir();
        let mut hanging = HANGING.lock().unwrap_or_else(|e| e.into_inner());
        hanging.remove(&looked);
        let _ = tell.send(there);
    });
    told.recv_timeout(Duration::from_millis(700))
        .unwrap_or_else(|_| {
            let mut hanging = hanging();
            // It may have answered between the two lines above.
            told.try_recv().unwrap_or_else(|_| {
                hanging.insert(folder.to_path_buf());
                false
            })
        })
}

/// The state of a link and, when it is `Ok`, the text of its file.
fn read_link(root: &Path, link: &Link) -> (LinkState, String) {
    if clashes(root, &link.bucket) {
        return (LinkState::Clash, String::new());
    }
    if !answers(&link.folder) {
        return (LinkState::NoFolder, String::new());
    }
    let file = link.folder.join(LINKED_FILE);
    let state = match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => LinkState::NoFile,
        // A symlink could point anywhere, so it is never followed.
        Ok(meta) if meta.is_file() => match read_text(&file) {
            Read::Text(text) => return (LinkState::Ok, text),
            Read::Missing => LinkState::NoFile,
            Read::Unreadable => LinkState::Unreadable,
        },
        _ => LinkState::Unreadable,
    };
    (state, String::new())
}

/// Add every linked bucket and its tasks to `snapshot`; the answers are in the order of `links`.
pub fn load_links(snapshot: &mut Snapshot, root: &Path, links: &[Link]) -> Vec<LinkState> {
    links
        .iter()
        .map(|link| {
            let (state, text) = read_link(root, link);
            if state != LinkState::Clash {
                if let Err(at) = snapshot.vault.buckets.binary_search(&link.bucket) {
                    snapshot.vault.buckets.insert(at, link.bucket.clone());
                }
                for mut task in parse_tasks(&text) {
                    task.bucket = link.bucket.clone();
                    snapshot.vault.tasks.push(task);
                }
            }
            state
        })
        .collect()
}
