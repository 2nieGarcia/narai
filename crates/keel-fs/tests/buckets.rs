//! Buckets on disk (spec section 5.1): loading `tasks/`, moving tasks, renaming and deleting buckets.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use keel_core::dates::NaiveDate;
use keel_fs::{
    Error, MoveError, create_file, create_vault, delete_bucket, load, move_task, move_task_at,
    rename_bucket,
};

/// A unique vault under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("keel-fs-buckets-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        create_vault(&dir).unwrap();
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
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn snapshot(dir: &TempDir) -> keel_fs::Snapshot {
    load(&dir.0, NaiveDate::MIN).unwrap()
}

#[test]
fn no_tasks_folder_means_no_buckets() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] a\n");
    let s = snapshot(&dir);
    assert!(s.vault.buckets.is_empty());
    assert_eq!(s.vault.tasks.len(), 1);
    assert_eq!(s.vault.tasks[0].bucket, "");
}

#[test]
fn nested_files_set_bucket_fields_and_implicit_parents() {
    let dir = TempDir::new();
    dir.write("tasks.md", "- [ ] root\n");
    dir.write(
        "tasks/School/Math.md",
        "# Math\n- [ ] hw\n    - [ ] q1\n- [x] quiz\n",
    );
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["School", "School/Math"]);
    let got: Vec<(&str, &str)> = s
        .vault
        .tasks
        .iter()
        .map(|t| (t.text.as_str(), t.bucket.as_str()))
        .collect();
    assert_eq!(
        got,
        [("root", ""), ("hw", "School/Math"), ("quiz", "School/Math")]
    );
    assert_eq!(s.vault.tasks[1].steps.len(), 1);
    assert_eq!(s.vault.tasks[1].line_index, 1);
}

#[test]
fn an_empty_bucket_file_is_a_bucket() {
    let dir = TempDir::new();
    dir.write("tasks/Home.md", "");
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["Home"]);
    assert!(s.vault.tasks.is_empty());
}

#[test]
fn a_folder_alone_is_a_bucket() {
    let dir = TempDir::new();
    fs::create_dir_all(dir.path("tasks/Work/Clients")).unwrap();
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["Work", "Work/Clients"]);
}

#[test]
fn conflict_copies_under_tasks_are_surfaced_not_parsed() {
    let dir = TempDir::new();
    dir.write("tasks/School/Math.md", "- [ ] hw\n");
    dir.write(
        "tasks/School/Math.sync-conflict-20260908-141530-ABCDEFG.md",
        "- [ ] stale\n",
    );
    let s = snapshot(&dir);
    assert_eq!(
        s.conflicts,
        ["tasks/School/Math.sync-conflict-20260908-141530-ABCDEFG.md"]
    );
    assert_eq!(s.vault.tasks.len(), 1);
    assert_eq!(s.vault.buckets, ["School", "School/Math"]);
}

#[test]
fn non_markdown_files_are_ignored() {
    let dir = TempDir::new();
    dir.write("tasks/notes.txt", "- [ ] nope\n");
    dir.write("tasks/School/a.png", "x");
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["School"]);
    assert!(s.vault.tasks.is_empty());
}

#[test]
fn an_unreadable_bucket_file_is_quarantined() {
    let dir = TempDir::new();
    fs::create_dir_all(dir.path("tasks")).unwrap();
    fs::write(dir.path("tasks/Bad.md"), [0xff, 0xfe, 0x00]).unwrap();
    let s = snapshot(&dir);
    assert_eq!(s.unreadable, ["tasks/Bad.md"]);
}

#[test]
fn create_file_creates_parents_and_never_overwrites() {
    let dir = TempDir::new();
    let path = dir.path("tasks/A/B.md");
    assert!(create_file(&path, "# B\n").unwrap());
    assert!(!create_file(&path, "other").unwrap());
    assert_eq!(dir.read("tasks/A/B.md"), "# B\n");
}

#[test]
fn move_root_to_bucket_creates_the_target_and_takes_the_steps() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] a\n    - [ ] s\n- [ ] b\n");
    move_task(
        &dir.path("tasks.md"),
        1,
        "a",
        &dir.path("tasks/School.md"),
        Some("# School\n"),
    )
    .unwrap();
    assert_eq!(dir.read("tasks.md"), "# Tasks\n- [ ] b\n");
    assert_eq!(
        dir.read("tasks/School.md"),
        "# School\n- [ ] a\n    - [ ] s\n"
    );
}

#[test]
fn move_bucket_to_root_leaves_other_lines_alone() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] root\n\nnotes\n");
    dir.write(
        "tasks/School.md",
        "# School\r\n- [ ] x\r\n- [ ] hw\r\n  more\r\n- [ ] y\r\n",
    );
    move_task(
        &dir.path("tasks/School.md"),
        2,
        "hw",
        &dir.path("tasks.md"),
        Some("# Tasks\n"),
    )
    .unwrap();
    assert_eq!(
        dir.read("tasks/School.md"),
        "# School\r\n- [ ] x\r\n- [ ] y\r\n"
    );
    assert_eq!(
        dir.read("tasks.md"),
        "# Tasks\n- [ ] root\n- [ ] hw\n  more\n\nnotes\n"
    );
}

#[test]
fn move_relocates_a_task_whose_line_shifted() {
    let dir = TempDir::new();
    dir.write("tasks.md", "- [ ] new first\n- [ ] a\n");
    move_task(
        &dir.path("tasks.md"),
        0,
        "a",
        &dir.path("tasks/X.md"),
        Some("# X\n"),
    )
    .unwrap();
    assert_eq!(dir.read("tasks.md"), "- [ ] new first\n");
}

#[test]
fn move_of_a_missing_task_is_gone_and_writes_nothing() {
    let dir = TempDir::new();
    dir.write("tasks.md", "- [ ] a\n");
    let r = move_task(
        &dir.path("tasks.md"),
        0,
        "zzz",
        &dir.path("tasks/X.md"),
        Some("# X\n"),
    );
    assert!(matches!(r, Err(MoveError::Gone)));
    assert!(!dir.path("tasks/X.md").exists());
    assert_eq!(dir.read("tasks.md"), "- [ ] a\n");
    let r = move_task(
        &dir.path("nope.md"),
        0,
        "a",
        &dir.path("tasks/X.md"),
        Some("# X\n"),
    );
    assert!(matches!(r, Err(MoveError::Gone)));
}

#[test]
fn rename_moves_file_and_folder_together() {
    let dir = TempDir::new();
    dir.write("tasks/School.md", "# School\n");
    dir.write("tasks/School/Math.md", "# Math\n- [ ] hw\n");
    rename_bucket(&dir.path("tasks"), "School", "Uni/Year1").unwrap();
    assert!(!dir.path("tasks/School.md").exists());
    assert!(!dir.path("tasks/School").exists());
    assert_eq!(dir.read("tasks/Uni/Year1.md"), "# School\n");
    assert_eq!(dir.read("tasks/Uni/Year1/Math.md"), "# Math\n- [ ] hw\n");
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["Uni", "Uni/Year1", "Uni/Year1/Math"]);
}

#[test]
fn rename_can_change_only_the_capitalisation() {
    let dir = TempDir::new();
    dir.write("tasks/school.md", "# school\n");
    dir.write("tasks/school/math.md", "- [ ] hw\n");
    rename_bucket(&dir.path("tasks"), "school", "School").unwrap();
    let s = snapshot(&dir);
    assert_eq!(s.vault.buckets, ["School", "School/math"]);
    assert_eq!(dir.read("tasks/School/math.md"), "- [ ] hw\n");
}

#[test]
fn rename_refuses_an_existing_target() {
    let dir = TempDir::new();
    dir.write("tasks/A.md", "# A\n");
    dir.write("tasks/B.md", "# B\n");
    assert!(matches!(
        rename_bucket(&dir.path("tasks"), "A", "B"),
        Err(Error::Exists(_))
    ));
    fs::create_dir_all(dir.path("tasks/C")).unwrap();
    assert!(matches!(
        rename_bucket(&dir.path("tasks"), "A", "C"),
        Err(Error::Exists(_))
    ));
    assert_eq!(dir.read("tasks/A.md"), "# A\n");
}

#[test]
fn delete_moves_tasks_up_and_removes_file_and_empty_folder() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] r\n");
    dir.write(
        "tasks/School.md",
        "# School\n\n- [ ] a\n    - [x] s\n- [ ] b\n",
    );
    fs::create_dir_all(dir.path("tasks/School")).unwrap();
    delete_bucket(
        &dir.path("tasks/School.md"),
        &dir.path("tasks/School"),
        &dir.path("tasks.md"),
        "# Tasks\n",
    )
    .unwrap();
    assert_eq!(
        dir.read("tasks.md"),
        "# Tasks\n- [ ] r\n- [ ] a\n    - [x] s\n- [ ] b\n"
    );
    assert!(!dir.path("tasks/School.md").exists());
    assert!(!dir.path("tasks/School").exists());
}

#[test]
fn delete_refuses_a_folder_with_anything_in_it() {
    let dir = TempDir::new();
    dir.write("tasks/School.md", "- [ ] a\n");
    dir.write("tasks/School/Math.md", "- [ ] b\n");
    let r = delete_bucket(
        &dir.path("tasks/School.md"),
        &dir.path("tasks/School"),
        &dir.path("tasks.md"),
        "# Tasks\n",
    );
    assert!(matches!(r, Err(Error::NotEmpty(_))));
    assert!(dir.path("tasks/School.md").exists());
    assert!(!dir.path("tasks.md").exists());
}

#[test]
fn delete_refuses_a_file_with_a_plain_paragraph() {
    let dir = TempDir::new();
    dir.write(
        "tasks/School.md",
        "# School\nremember the library\n- [ ] a\n",
    );
    let r = delete_bucket(
        &dir.path("tasks/School.md"),
        &dir.path("tasks/School"),
        &dir.path("tasks.md"),
        "# Tasks\n",
    );
    assert!(matches!(r, Err(Error::NotEmpty(_))));
    assert!(dir.path("tasks/School.md").exists());
    assert!(!dir.path("tasks.md").exists());
}

#[test]
fn delete_a_folder_only_bucket() {
    let dir = TempDir::new();
    fs::create_dir_all(dir.path("tasks/Empty")).unwrap();
    delete_bucket(
        &dir.path("tasks/Empty.md"),
        &dir.path("tasks/Empty"),
        &dir.path("tasks.md"),
        "# Tasks\n",
    )
    .unwrap();
    assert!(!dir.path("tasks/Empty").exists());
    assert!(!dir.path("tasks.md").exists());
}

#[test]
fn move_task_at_places_the_task_at_the_index() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] a\n    - [ ] s\n- [ ] b\n");
    dir.write("tasks/S.md", "# S\n- [ ] x\n- [ ] y\n");
    move_task_at(
        &dir.path("tasks.md"),
        1,
        "a",
        &dir.path("tasks/S.md"),
        Some("# S\n"),
        Some(1),
    )
    .unwrap();
    assert_eq!(dir.read("tasks.md"), "# Tasks\n- [ ] b\n");
    assert_eq!(
        dir.read("tasks/S.md"),
        "# S\n- [ ] x\n- [ ] a\n    - [ ] s\n- [ ] y\n"
    );
}
