//! Linked folders: one `narai.md` outside the vault, seen as a bucket.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use keel_core::dates::NaiveDate;
use keel_core::edits::{locate_task, set_task_done};
use keel_fs::{
    Link, LinkState, Snapshot, create_vault, edit, link_state, load, load_links, move_task_at,
};

/// A vault and a project folder under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("keel-fs-links-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        create_vault(&dir.join("vault")).unwrap();
        fs::create_dir_all(dir.join("site")).unwrap();
        TempDir(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap()
    }

    fn link(&self) -> Link {
        Link {
            bucket: "Site".into(),
            folder: self.path("site"),
        }
    }

    fn load(&self) -> (Snapshot, LinkState) {
        let mut s = load(&self.path("vault"), NaiveDate::MIN).unwrap();
        let states = load_links(&mut s, &self.path("vault"), &[self.link()]);
        (s, states[0])
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_linked_file_is_a_bucket_and_keeps_the_others_sorted() {
    let dir = TempDir::new();
    dir.write("vault/tasks/Home.md", "- [ ] Dishes\n");
    dir.write("vault/tasks/Work.md", "- [ ] Report\n");
    dir.write(
        "site/narai.md",
        "# Site\r\n- [ ] Ship it (due 2027-01-02)\r\n    - [x] build\r\n",
    );
    let (s, state) = dir.load();
    assert_eq!(state, LinkState::Ok);
    assert_eq!(s.vault.buckets, ["Home", "Site", "Work"]);
    let task = s.vault.tasks.iter().find(|t| t.bucket == "Site").unwrap();
    assert_eq!(task.due, NaiveDate::from_ymd_opt(2027, 1, 2));
    assert_eq!((task.steps.len(), task.steps[0].done), (1, true));

    edit(&dir.path("site/narai.md"), None, |t| {
        set_task_done(
            t,
            locate_task(t, task.line_index, &task.raw_text).unwrap(),
            true,
        )
    })
    .unwrap();
    assert_eq!(
        dir.read("site/narai.md"),
        "# Site\r\n- [x] Ship it (due 2027-01-02)\r\n    - [x] build\r\n"
    );
}

#[test]
fn a_missing_folder_or_file_leaves_an_empty_bucket_and_creates_nothing() {
    let dir = TempDir::new();
    let (s, state) = dir.load();
    assert_eq!(state, LinkState::NoFile);
    assert_eq!(s.vault.buckets, ["Site"]);
    assert!(s.vault.tasks.is_empty());
    assert!(!dir.path("site/narai.md").exists());
    assert!(
        edit(&dir.path("site/narai.md"), None, |t| set_task_done(
            t, 0, true
        ))
        .is_err()
    );

    fs::remove_dir(dir.path("site")).unwrap();
    let (s, state) = dir.load();
    assert_eq!(state, LinkState::NoFolder);
    assert_eq!(s.vault.buckets, ["Site"]);
    assert!(!dir.path("site").exists());
}

#[test]
fn a_folder_or_bytes_in_place_of_the_file_are_unreadable() {
    let dir = TempDir::new();
    fs::create_dir(dir.path("site/narai.md")).unwrap();
    assert_eq!(dir.load().1, LinkState::Unreadable);
    fs::remove_dir(dir.path("site/narai.md")).unwrap();
    fs::write(dir.path("site/narai.md"), b"- [ ] a\0\n").unwrap();
    let (s, state) = dir.load();
    assert_eq!(state, LinkState::Unreadable);
    assert!(s.vault.tasks.is_empty());
}

#[cfg(unix)]
#[test]
fn a_symlink_is_never_followed() {
    let dir = TempDir::new();
    dir.write("secret.md", "- [ ] secret\n");
    std::os::unix::fs::symlink(dir.path("secret.md"), dir.path("site/narai.md")).unwrap();
    let (s, state) = dir.load();
    assert_eq!(state, LinkState::Unreadable);
    assert!(s.vault.tasks.is_empty());
}

#[test]
fn the_vaults_own_bucket_wins_a_name_clash() {
    for rel in ["vault/tasks/Site.md", "vault/tasks/Site/Ideas.md"] {
        let dir = TempDir::new();
        dir.write("site/narai.md", "- [ ] linked\n");
        dir.write(rel, "- [ ] own\n");
        let (s, state) = dir.load();
        assert_eq!(state, LinkState::Clash, "{rel}");
        assert_eq!(
            link_state(&dir.path("vault"), &dir.link()),
            LinkState::Clash
        );
        assert_eq!(s.vault.tasks.len(), 1);
        assert_eq!(s.vault.tasks[0].text, "own");
        assert_eq!(s.vault.buckets.iter().filter(|b| *b == "Site").count(), 1);
    }
}

#[test]
fn only_narai_md_is_touched_in_the_folder() {
    let dir = TempDir::new();
    dir.write("site/narai.md", "- [ ] a\n");
    dir.write("site/README.md", "- [ ] not a task\n");
    dir.write("site/narai-PC.md", "- [ ] a copy\n");
    let (s, _) = dir.load();
    assert_eq!(s.vault.tasks.len(), 1);
    assert!(s.conflicts.is_empty() && s.unreadable.is_empty());

    dir.write("vault/tasks.md", "- [ ] moved in\n");
    move_task_at(
        &dir.path("vault/tasks.md"),
        0,
        "moved in",
        &dir.path("site/narai.md"),
        None,
        None,
    )
    .unwrap();
    assert_eq!(dir.read("site/narai.md"), "- [ ] a\n- [ ] moved in\n");
    assert_eq!(dir.read("site/README.md"), "- [ ] not a task\n");
    let mut left: Vec<_> = fs::read_dir(dir.path("site"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["README.md", "narai-PC.md", "narai.md"]);
}

#[test]
fn a_branch_switch_while_saving_is_applied_to_the_new_text() {
    let dir = TempDir::new();
    dir.write("site/narai.md", "- [ ] a\n");
    let path = dir.path("site/narai.md");
    let mut first = true;
    edit(&path, None, |t| {
        if std::mem::take(&mut first) {
            fs::write(&path, "- [ ] other branch\n- [ ] a\n").unwrap();
        }
        set_task_done(t, locate_task(t, 0, "a").unwrap(), true)
    })
    .unwrap();
    assert_eq!(dir.read("site/narai.md"), "- [ ] other branch\n- [x] a\n");
}
