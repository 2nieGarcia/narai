use std::fs;
use std::path::PathBuf;

use keel_fs::keep;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("narai-kept-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn puts_back_the_exact_bytes_and_removes_what_it_created() {
    let dir = folder("exact");
    let (tasks, daily, same) = (
        dir.join("tasks.md"),
        dir.join("daily/d.md"),
        dir.join("s.md"),
    );
    let before = b"# Tasks\r\n- [ ] A\r\n- [ ] no newline";
    fs::write(&tasks, before).unwrap();
    fs::write(&same, "same").unwrap();
    let mut kept = keep(&[tasks.clone(), daily.clone(), same.clone()]).unwrap();
    kept.step(|| fs::write(&tasks, "changed").unwrap());
    kept.step(|| {
        fs::create_dir_all(dir.join("daily")).unwrap();
        fs::write(&daily, "new").unwrap();
    });
    let kept = kept.finish();
    fs::write(&same, "edited by someone else").unwrap();

    assert!(kept.restore().is_empty());
    assert_eq!(fs::read(&tasks).unwrap(), before);
    assert!(!daily.exists());
    assert_eq!(fs::read_to_string(&same).unwrap(), "edited by someone else");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn leaves_a_file_changed_since() {
    let dir = folder("since");
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let mut kept = keep(&[a.clone(), b.clone()]).unwrap();
    kept.step(|| {
        fs::write(&a, "a2").unwrap();
        fs::write(&b, "b2").unwrap();
    });
    let kept = kept.finish();
    fs::write(&b, "b3").unwrap();

    assert_eq!(kept.restore(), vec![b.clone()]);
    assert_eq!(fs::read_to_string(&a).unwrap(), "a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b3");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn both_ends_of_a_move_go_back_together_or_not_at_all() {
    let dir = folder("move");
    let (from, to) = (dir.join("from.md"), dir.join("to.md"));
    fs::write(&from, "task").unwrap();
    let mut kept = keep(&[from.clone(), to.clone()]).unwrap();
    kept.together(&[from.clone(), to.clone()]);
    kept.step(|| {
        fs::write(&from, "").unwrap();
        fs::write(&to, "task").unwrap();
    });
    let kept = kept.finish();
    fs::write(&from, "something new").unwrap();

    assert_eq!(kept.restore().len(), 2);
    assert_eq!(fs::read_to_string(&to).unwrap(), "task");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_file_someone_else_wrote_between_two_changes_is_left() {
    let dir = folder("between");
    let day = dir.join("day.md");
    fs::write(&day, "a").unwrap();
    let mut kept = keep(std::slice::from_ref(&day)).unwrap();
    kept.step(|| fs::write(&day, "ab").unwrap());
    fs::write(&day, "ab session").unwrap();
    kept.step(|| fs::write(&day, "ab session c").unwrap());
    let kept = kept.finish();

    assert_eq!(kept.restore(), vec![day.clone()]);
    assert_eq!(fs::read_to_string(&day).unwrap(), "ab session c");
    let _ = fs::remove_dir_all(&dir);
}

// Windows refuses to replace a read-only file; elsewhere the rename goes through.
#[cfg(windows)]
#[test]
fn a_failed_write_does_not_leave_half_a_move_undone() {
    let dir = folder("half");
    let (from, to) = (dir.join("from.md"), dir.join("to.md"));
    fs::write(&from, "task").unwrap();
    // The end that lost nothing goes first, so it is already back when the other fails.
    let mut kept = keep(&[to.clone(), from.clone()]).unwrap();
    kept.together(&[from.clone(), to.clone()]);
    kept.step(|| {
        fs::write(&to, "task").unwrap();
        fs::write(&from, "").unwrap();
    });
    let kept = kept.finish();
    let lock = |on: bool| {
        let mut p = fs::metadata(&from).unwrap().permissions();
        p.set_readonly(on);
        fs::set_permissions(&from, p).unwrap();
    };
    lock(true);
    let left = kept.restore();
    lock(false);
    assert_eq!(left.len(), 2);
    assert_eq!(fs::read_to_string(&to).unwrap(), "task");
    let _ = fs::remove_dir_all(&dir);
}
