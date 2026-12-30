//! keel-fs against real folders: loading, quarantine, conflict copies, and the write discipline
//! from docs/ARCHITECTURE.md ("Sync is a filesystem problem").

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use keel_core::dates::{NaiveDate, add_days, parse_iso_date};
use keel_core::edits::{append_task, new_daily_file, set_habit_done};
use keel_core::tasks::DueFormat;
use keel_core::vault::{history_start, today_view};
use keel_fs::{Error, create_vault, delete_file, edit, load};

/// A unique empty directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("keel-fs-test-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/vault")
}

fn date(s: &str) -> NaiveDate {
    parse_iso_date(s).unwrap()
}

fn files_in(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

#[test]
fn load_reads_counters_and_todays_count() {
    let dir = TempDir::new();
    dir.write("habits/h.md", "---\ntype: habit\nname: H\n---\n");
    dir.write(
        "counters/water.md",
        "---\ntype: counter\nname: Water\nunit: glasses\n---\n",
    );
    dir.write("daily/2026-12-04.md", "## Counters\n- Water: 3 glasses\n");

    let snapshot = load(&dir.0, NaiveDate::MIN).unwrap();
    assert_eq!(snapshot.vault.counters.len(), 1);
    assert_eq!(snapshot.vault.counters[0].name, "Water");
    assert_eq!(snapshot.vault.counters[0].unit.as_deref(), Some("glasses"));

    let view = today_view(&snapshot.vault, date("2026-12-04"));
    assert_eq!(view.counters.len(), 1);
    assert_eq!(view.counters[0].name, "Water");
    assert_eq!(view.counters[0].count, 3000);
    assert_eq!(view.counters[0].week.len(), 7);
    assert_eq!(*view.counters[0].week.last().unwrap(), 3000);
}

#[test]
fn load_reads_the_fixture_vault() {
    let snapshot = load(&fixture(), NaiveDate::MIN).unwrap();
    let names: Vec<&str> = snapshot
        .vault
        .habits
        .iter()
        .map(|h| h.name.as_str())
        .collect();
    // Sorted by file name; not-a-habit.md is ignored, never misread.
    assert_eq!(names, vec!["Exercise", "Meditate", "Read"]);
    assert_eq!(snapshot.vault.days.len(), 2);
    assert_eq!(snapshot.vault.tasks.len(), 4);
    assert!(snapshot.conflicts.is_empty());
    assert!(snapshot.unreadable.is_empty());
    assert!(!snapshot.read_only);
}

#[test]
fn load_refuses_a_folder_that_is_not_a_vault() {
    let dir = TempDir::new();
    assert!(matches!(
        load(&dir.0, NaiveDate::MIN),
        Err(Error::NotAVault(_))
    ));
    assert!(matches!(
        load(&dir.path("missing"), NaiveDate::MIN),
        Err(Error::NotAVault(_))
    ));
}

#[test]
fn create_vault_makes_only_the_habits_folder() {
    let dir = TempDir::new();
    create_vault(&dir.path("Narai")).unwrap();
    assert!(dir.path("Narai/habits").is_dir());
    assert_eq!(files_in(&dir.path("Narai")), 1);
    let snapshot = load(&dir.path("Narai"), NaiveDate::MIN).unwrap();
    assert!(snapshot.vault.habits.is_empty() && snapshot.vault.days.is_empty());
}

#[test]
fn copies_from_a_pc_with_its_own_name_are_reported_and_look_alikes_stay() {
    let dir = TempDir::new();
    let habit = |name: &str| format!("---\ntype: habit\nname: {name}\n---\n");
    let counter = |name: &str| format!("---\ntype: counter\nname: {name}\n---\n");
    dir.write("habits/read.md", habit("Read"));
    dir.write("habits/read-MYPC.md", habit("Read"));
    dir.write("habits/read-aloud.md", habit("Read aloud"));
    dir.write("counters/water.md", counter("Water"));
    dir.write("counters/water-Den-PC.md", counter("Water"));
    dir.write("tasks.md", "# Tasks\n- [ ] A\n- [ ] B\n");
    dir.write("tasks-MYPC.md", "# Tasks\n- [x] A\n- [ ] B\n- [ ] C\n");
    dir.write("tasks-ideas.md", "# Tasks\nJust notes.\n");
    let work = "# Work\n- [ ] Send invoice\n- [ ] Reply\n";
    dir.write("tasks/Work.md", work);
    dir.write(
        "tasks/Work-MYPC.md",
        "# Work\n- [x] Send invoice\n- [ ] Reply\n- [ ] New\n",
    );
    // Made in Narai with the same tasks, renamed from Work before a new Work, and a year.
    dir.write(
        "tasks/Work-Home.md",
        "# Work-Home\n- [ ] Send invoice\n- [ ] Reply\n",
    );
    dir.write("tasks/Work-Old.md", "# Work\n- [ ] Something else\n");
    dir.write("tasks/Work-2025.md", work);

    let s = load(&dir.0, date("2026-01-01")).unwrap();
    assert_eq!(
        s.conflicts,
        [
            "habits/read-MYPC.md",
            "counters/water-Den-PC.md",
            "tasks-MYPC.md",
            "tasks/Work-MYPC.md"
        ]
    );
    let names: Vec<&str> = s.vault.habits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["Read aloud", "Read"]);
    assert_eq!(s.vault.counters.len(), 1);
    assert_eq!(
        s.vault.buckets,
        ["Work", "Work-2025", "Work-Home", "Work-Old"]
    );
    assert!(dir.path("tasks/Work-MYPC.md").exists());
}

#[test]
fn load_surfaces_conflict_copies_of_vault_files_without_parsing_them() {
    let dir = TempDir::new();
    dir.write("habits/read.md", "---\ntype: habit\nname: Read\n---\n");
    dir.write("daily/2026-09-08.md", "## Habits\n- [x] Read\n");
    dir.write(
        "daily/2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md",
        "## Habits\n",
    );
    dir.write(
        "daily/2026-09-09-DESKTOP-A1B2C3.md",
        "## Habits\n- [x] Read\n",
    );
    dir.write("tasks (conflicted copy antonio 2026-09-08).md", "- [ ] A\n");
    // Someone else's note in the same Obsidian vault is none of our business.
    dir.write("Meeting (conflicted copy antonio 2026-09-08).md", "notes\n");

    let snapshot = load(&dir.0, NaiveDate::MIN).unwrap();
    assert_eq!(
        snapshot.conflicts,
        vec![
            "daily/2026-09-08.sync-conflict-20260908-141530-ABCDEFG.md",
            "daily/2026-09-09-DESKTOP-A1B2C3.md",
            "tasks (conflicted copy antonio 2026-09-08).md",
        ]
    );
    assert_eq!(snapshot.vault.days.len(), 1);
}

#[test]
fn load_quarantines_files_that_cannot_be_read_safely() {
    let dir = TempDir::new();
    dir.write("habits/read.md", "---\ntype: habit\nname: Read\n---\n");
    // Truncated mid-sync: the frontmatter never closes.
    dir.write("habits/broken.md", "---\ntype: habit\nname: Exer");
    // Cut inside a UTF-8 sequence.
    dir.write("daily/2026-09-08.md", b"## Habits\n- [x] Read \xE2\x80\n");
    // Zero-filled, a classic cloud-placeholder failure.
    dir.write("daily/2026-09-09.md", [0u8; 64]);

    let snapshot = load(&dir.0, NaiveDate::MIN).unwrap();
    assert_eq!(
        snapshot.unreadable,
        vec![
            "habits/broken.md",
            "daily/2026-09-08.md",
            "daily/2026-09-09.md"
        ]
    );
    assert_eq!(snapshot.vault.habits.len(), 1);
    assert!(snapshot.vault.days.is_empty());
}

#[test]
fn load_treats_a_newer_or_unreadable_format_version_as_read_only() {
    let dir = TempDir::new();
    create_vault(&dir.0).unwrap();
    assert!(!load(&dir.0, NaiveDate::MIN).unwrap().read_only);

    dir.write("habits.config.md", "---\nformat_version: 2\n---\n");
    assert!(load(&dir.0, NaiveDate::MIN).unwrap().read_only);

    dir.write("habits.config.md", "---\nformat_version: [2\n---\n");
    let snapshot = load(&dir.0, NaiveDate::MIN).unwrap();
    assert!(snapshot.read_only);
    assert_eq!(snapshot.unreadable, vec!["habits.config.md"]);
}

#[test]
fn load_never_opens_daily_files_from_before_since() {
    let dir = TempDir::new();
    create_vault(&dir.0).unwrap();
    // Damaged, but old: opening it would put it in `unreadable`.
    dir.write("daily/2026-08-01.md", b"\xFF\xFE old");
    dir.write("daily/2026-09-07.md", "## Habits\n- [x] Read\n");
    dir.write("daily/2026-09-08.md", "## Habits\n- [x] Read\n");

    let snapshot = load(&dir.0, date("2026-09-08")).unwrap();
    let days: Vec<NaiveDate> = snapshot.vault.days.iter().map(|d| d.date).collect();
    assert_eq!(days, vec![date("2026-09-08")]);
    assert!(snapshot.unreadable.is_empty(), "{:?}", snapshot.unreadable);
}

#[test]
fn edit_writes_only_the_intended_change_keeping_bom_crlf_and_no_final_newline() {
    let dir = TempDir::new();
    let text = "\u{FEFF}# 2026-09-08\r\n\r\n## Habits\r\n- [ ] Read";
    dir.write("daily/2026-09-08.md", text);
    let path = dir.path("daily/2026-09-08.md");

    assert!(edit(&path, None, |t| set_habit_done(t, "Read", true)).unwrap());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        text.replace("[ ]", "[x]")
    );
    assert_eq!(files_in(&dir.path("daily")), 1, "no temp file left behind");
}

#[test]
fn edit_reapplies_the_intent_when_the_file_changes_underneath() {
    let dir = TempDir::new();
    dir.write("daily/2026-09-08.md", "## Habits\n- [ ] Read\n");
    let path = dir.path("daily/2026-09-08.md");

    let mut calls = 0;
    let wrote = edit(&path, None, |text| {
        calls += 1;
        if calls == 1 {
            // Another device's change syncs in while we are computing ours.
            fs::write(&path, "## Habits\n- [ ] Read\n- [x] Exercise\n").unwrap();
        }
        set_habit_done(text, "Read", true)
    })
    .unwrap();

    assert!(wrote);
    assert_eq!(calls, 2);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "## Habits\n- [x] Read\n- [x] Exercise\n"
    );
}

#[test]
fn edit_skips_the_write_when_nothing_would_change() {
    let dir = TempDir::new();
    dir.write("daily/2026-09-08.md", "## Habits\n- [x] Read\n");
    let path = dir.path("daily/2026-09-08.md");
    let before = fs::metadata(&path).unwrap().modified().unwrap();

    assert!(!edit(&path, None, |t| set_habit_done(t, "Read", true)).unwrap());
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
}

#[test]
fn edit_creates_a_missing_file_and_folder_only_when_there_is_something_to_write() {
    let dir = TempDir::new();
    create_vault(&dir.0).unwrap();
    let path = dir.path("daily/2026-09-08.md");
    let initial = new_daily_file(date("2026-09-08"));

    assert!(!edit(&path, Some(&initial), |t| set_habit_done(t, "Read", false)).unwrap());
    assert!(
        !dir.path("daily").exists(),
        "an untick on an empty day must not create anything"
    );

    assert!(edit(&path, Some(&initial), |t| set_habit_done(t, "Read", true)).unwrap());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# 2026-09-08\n\n## Habits\n- [x] Read\n"
    );
}

#[test]
fn edit_never_writes_a_file_it_cannot_read_safely() {
    let dir = TempDir::new();
    dir.write("tasks.md", b"- [ ] caf\xC3");
    let path = dir.path("tasks.md");

    let result = edit(&path, None, |t| {
        append_task(t, "Another", None, DueFormat::Plain)
    });
    assert!(matches!(result, Err(Error::Unreadable(_))));
    assert_eq!(fs::read(&path).unwrap(), b"- [ ] caf\xC3");
}

#[cfg(windows)]
mod windows_locks {
    use std::os::windows::fs::OpenOptionsExt;
    use std::thread;
    use std::time::Duration;

    use super::*;

    const FILE_SHARE_READ: u32 = 0x1;

    /// Open `path` the way an antivirus scan, sync client or editor would.
    fn lock(path: &Path, share_mode: u32) -> fs::File {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(share_mode)
            .open(path)
            .unwrap()
    }

    /// Lock `path`, then let go after `duration`.
    fn hold(path: &Path, share_mode: u32, duration: Duration) -> thread::JoinHandle<()> {
        let file = lock(path, share_mode);
        thread::spawn(move || {
            thread::sleep(duration);
            drop(file);
        })
    }

    #[test]
    fn edit_waits_out_a_short_exclusive_lock() {
        let dir = TempDir::new();
        dir.write("daily/2026-09-08.md", "## Habits\n- [ ] Read\n");
        let path = dir.path("daily/2026-09-08.md");

        let holder = hold(&path, 0, Duration::from_millis(200));
        assert!(edit(&path, None, |t| set_habit_done(t, "Read", true)).unwrap());
        holder.join().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "## Habits\n- [x] Read\n"
        );
    }

    #[test]
    fn edit_waits_out_a_lock_that_allows_reading_but_not_replacing() {
        let dir = TempDir::new();
        dir.write("daily/2026-09-08.md", "## Habits\n- [ ] Read\n");
        let path = dir.path("daily/2026-09-08.md");

        let holder = hold(&path, FILE_SHARE_READ, Duration::from_millis(200));
        assert!(edit(&path, None, |t| set_habit_done(t, "Read", true)).unwrap());
        holder.join().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "## Habits\n- [x] Read\n"
        );
        assert_eq!(files_in(&dir.path("daily")), 1, "no temp file left behind");
    }

    #[test]
    fn edit_gives_up_on_a_lock_that_outlasts_the_retries_and_leaves_the_file_intact() {
        let dir = TempDir::new();
        dir.write("daily/2026-09-08.md", "## Habits\n- [ ] Read\n");
        let path = dir.path("daily/2026-09-08.md");

        // Held until the edit returns: a fixed time can run out first on a busy PC.
        let held = lock(&path, FILE_SHARE_READ);
        let result = edit(&path, None, |t| set_habit_done(t, "Read", true));
        drop(held);

        assert!(matches!(result, Err(Error::Locked(_))), "{result:?}");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "## Habits\n- [ ] Read\n"
        );
        assert_eq!(files_in(&dir.path("daily")), 1, "no temp file left behind");
    }
}

#[test]
#[ignore = "timing budget; run with: cargo test -p keel-fs --release -- --ignored"]
fn ten_years_of_daily_files_load_and_render_within_the_startup_budget() {
    use std::time::{Duration, Instant};

    let dir = TempDir::new();
    for i in 0..5 {
        dir.write(
            &format!("habits/h{i}.md"),
            format!("---\ntype: habit\nname: Habit {i}\n---\n"),
        );
    }
    let first = date("2016-01-01");
    for d in 0..3650 {
        let day = add_days(first, d);
        let text = format!(
            "# {day}\n\n## Habits\n- [x] Habit 0\n- [ ] Habit 1\n- [x] Habit 2 - a note\n\n## Notes\nA few words about the day.\n"
        );
        dir.write(&format!("daily/{day}.md"), text);
    }

    // At sign-in these files have sat on disk for days. Just-written files instead sit in the
    // antivirus scan queue (measured: the first open waited ~3 s for 3,650 fresh files, the next
    // ~9 ms), so read everything once first to measure Narai rather than Defender's backlog.
    for entry in fs::read_dir(dir.path("daily")).unwrap() {
        fs::read(entry.unwrap().path()).unwrap();
    }

    let today = add_days(first, 3650);
    let started = Instant::now();
    let snapshot = load(&dir.0, history_start(today)).unwrap();
    let view = today_view(&snapshot.vault, today);
    let elapsed = started.elapsed();

    // Only the window's 29 existing files are opened, so ten years cost what one month does.
    assert_eq!(snapshot.vault.days.len(), 29);
    assert_eq!(view.habits.len(), 5);
    assert!(
        elapsed < Duration::from_millis(100),
        "load + today_view took {elapsed:?}"
    );
}

#[test]
fn delete_file_removes_it_and_tolerates_one_already_gone() {
    let dir = TempDir::new();
    dir.write("habits/read.md", "x");
    delete_file(&dir.path("habits/read.md")).unwrap();
    assert!(!dir.path("habits/read.md").exists());
    delete_file(&dir.path("habits/read.md")).unwrap();
}

#[test]
fn edits_from_many_threads_all_land() {
    let dir = TempDir::new();
    let path = dir.path("tasks.md");
    std::thread::scope(|s| {
        for t in 0..6 {
            let path = &path;
            s.spawn(move || {
                for i in 0..15 {
                    edit(path, Some(""), |text| {
                        append_task(text, &format!("task {t}-{i}"), None, DueFormat::Plain)
                    })
                    .unwrap();
                }
            });
        }
    });
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("- [ ] task ").count(), 90);
}

/// A file with a NUL in it is refused from then on, so one must never be written.
#[test]
fn a_nul_character_is_refused_and_the_file_stays() {
    let dir = TempDir::new();
    dir.write("tasks.md", "# Tasks\n- [ ] Milk\n");
    let path = dir.path("tasks.md");
    let add = |text: &str| {
        edit(&path, None, |t| {
            append_task(t, text, None, DueFormat::default())
        })
    };
    assert!(add("a\0b").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Tasks\n- [ ] Milk\n");
    assert!(add("Bread").unwrap());
}
