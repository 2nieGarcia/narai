//! Habits with a target, on the app's side (spec sections 3 and 4).

use std::path::Path;

use keel_core::counters::{self, Counter};
use keel_core::dates::{NaiveDate, parse_iso_date};
use keel_core::edits::{self, EditResult};
use keel_core::frontmatter::yaml_scalar;
use keel_core::goals::{counter_in_the_way, progress_counter, tick_reached};
use keel_core::habit::{Goal, Habit};
use keel_core::vault::Vault;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager as _, State};

use super::{DAY_CHANGED, Keel, Screen, after_rename, build_screen, writable_vault};

/// A habit that just ticked itself, for the message with Undo.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ticked {
    pub name: String,
    pub slug: String,
    /// YYYY-MM-DD.
    pub date: String,
}

/// Hold ticks made where there is no app handle until `announce`.
pub fn queue(keel: &Keel, habits: &[Habit], date: NaiveDate, names: Vec<String>) {
    let mut queued = keel.ticked.lock().unwrap();
    for name in names {
        if let Some(h) = habits.iter().find(|h| !h.archived && h.name == name) {
            queued.push(Ticked {
                slug: h.slug.clone(),
                date: date.to_string(),
                name,
            });
        }
    }
}

pub fn announce(app: &AppHandle) {
    let ticked = std::mem::take(&mut *app.state::<Keel>().ticked.lock().unwrap());
    for t in ticked {
        let _ = app.emit("habit-ticked", t);
    }
}

/// Add `delta` milli to a count in the day's file, ticking what that reaches in the same edit.
pub fn bump(
    keel: &Keel,
    root: &Path,
    vault: &Vault,
    date: NaiveDate,
    counter: &Counter,
    delta: i64,
) -> Result<(), String> {
    let path = root.join("daily").join(format!("{date}.md"));
    let mut names = Vec::new();
    keel_fs::edit(&path, Some(&edits::new_daily_file(date)), |text| {
        let bumped = edits::bump_counter(text, counter, delta);
        let (ticked, reached) =
            tick_reached(text, &bumped.text, date, &vault.habits, &vault.counters);
        names = reached;
        EditResult {
            changed: bumped.changed || ticked.changed,
            ..ticked
        }
    })
    .map_err(|e| e.to_string())?;
    queue(keel, &vault.habits, date, names);
    Ok(())
}

/// A press on a habit's own progress, or on the counter it follows.
#[tauri::command]
pub fn habit_bump(
    app: AppHandle,
    keel: State<Keel>,
    date: String,
    slug: String,
    delta: i64,
) -> Result<Screen, String> {
    let today = keel_fs::today();
    if parse_iso_date(&date) != Some(today) {
        return Err(DAY_CHANGED.into());
    }
    let (root, snapshot) = writable_vault(&keel)?;
    let vault = &snapshot.vault;
    let habit = vault.habits.iter().find(|h| h.slug == slug);
    let counter = progress_counter(habit.ok_or("Unknown habit.")?, &vault.counters)
        .ok_or("This habit has no target to count towards.")?;
    bump(&keel, &root, vault, today, &counter, delta)?;
    announce(&app);
    Ok(build_screen(&app, &keel))
}

/// The goal fields of the habit form, as typed.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct GoalForm {
    target: Option<String>,
    unit: Option<String>,
    counter: Option<String>,
    bucket: Option<String>,
}

/// The goal to save. No form keeps the habit's present goal; a blank target clears it.
pub fn wanted(
    form: Option<GoalForm>,
    slug: Option<&str>,
    name: &str,
    vault: &Vault,
) -> Result<Option<Goal>, String> {
    let filled = |v: Option<String>| v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let active = |name: &str| {
        vault
            .counters
            .iter()
            .any(|c| !c.archived && counters::matches(c, name))
    };
    let saved = vault.habits.iter().find(|h| Some(h.slug.as_str()) == slug);
    let old = saved.and_then(|h| h.goal.clone());
    let goal = match form {
        None => old,
        Some(form) => match filled(form.target) {
            None => None,
            Some(target) => {
                let target = counters::parse_amount(&target)
                    .filter(|t| *t > 0)
                    .ok_or("Use a number above 0.")?;
                let goal = Goal {
                    target,
                    unit: filled(form.unit),
                    counter: filled(form.counter),
                    bucket: filled(form.bucket),
                };
                // One that was already there stays: the other PC may have it.
                let kept =
                    |of: fn(&Goal) -> &Option<String>| old.as_ref().map(of) == Some(of(&goal));
                if !kept(|g| &g.counter) && goal.counter.as_deref().is_some_and(|c| !active(c)) {
                    return Err("That counter is not there any more.".into());
                }
                if let Some(b) = &goal.bucket {
                    if !kept(|g| &g.bucket) && b != "Tasks" && !vault.buckets.contains(b) {
                        return Err("That bucket is not there any more.".into());
                    }
                    if target % 1000 != 0 || target > 1_440_000 {
                        return Err("Use whole minutes, at most 1440.".into());
                    }
                    let taken = vault.counters.iter().find(|c| counters::matches(c, name));
                    if let Some(c) =
                        taken.or_else(|| saved.and_then(|h| counter_in_the_way(h, &vault.counters)))
                    {
                        return Err(format!(
                            "The counter {} has this habit's name, now or before. Rename the counter, so the minutes don't end up in its count.",
                            c.name
                        ));
                    }
                }
                Some(goal)
            }
        },
    };
    let own_line = goal.as_ref().is_some_and(|g| {
        g.bucket.is_some() || !(g.counter.as_deref().is_some_and(active) || active(name))
    });
    if own_line && !counters::name_reads_back(name) {
        return Err(
            "A habit with a target can't have a number right after a colon. Leave out the colon."
                .into(),
        );
    }
    Ok(goal)
}

/// Point the habits that count a renamed bucket, or one inside it, at its new path. The rename has
/// happened by now, so every habit is tried and the ones that failed are named.
pub fn follow_rename(root: &Path, habits: &[Habit], from: &str, to: &str) -> Result<(), String> {
    let mut failed = Vec::new();
    for habit in habits {
        let Some(bucket) = habit.goal.as_ref().and_then(|g| g.bucket.as_deref()) else {
            continue;
        };
        let moved = after_rename(bucket, from, to);
        if bucket == "Tasks" || moved == bucket {
            continue;
        }
        let path = root.join("habits").join(format!("{}.md", habit.slug));
        let value = yaml_scalar(&moved);
        let edit = keel_fs::edit(&path, None, |t| {
            edits::set_frontmatter_field(t, "bucket", Some(&value))
        });
        if edit.is_err() {
            failed.push(habit.name.as_str());
        }
    }
    if failed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The bucket was renamed, but these habits still count the old one: {}. Pick the bucket again in each.",
        failed.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keel_core::counters::parse_counter;
    use keel_core::habit::parse_habit;

    fn form(target: &str, bucket: &str) -> Option<GoalForm> {
        Some(GoalForm {
            target: Some(target.into()),
            bucket: Some(bucket.into()),
            ..GoalForm::default()
        })
    }

    #[test]
    fn a_goal_not_sent_is_kept_and_a_blank_one_is_cleared() {
        let text = "---\ntype: habit\nname: Study\ntarget: 30\nbucket: School\n---\n";
        let vault = Vault {
            habits: vec![parse_habit(text, "study").unwrap()],
            buckets: vec!["School".into()],
            ..Vault::default()
        };
        let save = |f| wanted(f, Some("study"), "Study", &vault);
        assert_eq!(save(None), Ok(vault.habits[0].goal.clone()));
        assert_eq!(save(form(" ", "School")), Ok(None));
        assert_eq!(save(form("45", "Tasks")).unwrap().unwrap().target, 45_000);
        for (target, bucket) in [("0", ""), ("x", ""), ("1.5", "School"), ("1441", "School")] {
            assert!(save(form(target, bucket)).is_err(), "{target} {bucket}");
        }
        assert!(save(form("5", "Gone")).is_err());
        assert!(wanted(form("5", ""), None, "Water: 2 litres", &vault).is_err());

        let vault = Vault {
            counters: vec![
                parse_counter("---\ntype: counter\nname: Study\n---\n", "study").unwrap(),
            ],
            buckets: vec![],
            ..vault
        };
        let err = wanted(form("30", "School"), Some("study"), "Learn", &vault).unwrap_err();
        assert!(err.starts_with("The counter Study has"), "{err}");
        let vault = Vault {
            counters: vec![],
            ..vault
        };
        // School is only on the other PC: the rest of the habit can still be saved here.
        assert!(wanted(form("45", "School"), Some("study"), "Study", &vault).is_ok());
    }

    #[test]
    fn a_renamed_bucket_takes_its_habits_along() {
        let root = std::env::temp_dir().join(format!("narai-goal-rename-{}", std::process::id()));
        std::fs::create_dir_all(root.join("habits")).unwrap();
        let text =
            "---\r\ntype: habit\r\nname: Study\r\ntarget: 30\r\nbucket: School/Math\r\n---\r\n";
        let file = root.join("habits/study.md");
        std::fs::write(&file, text).unwrap();
        let habits = [parse_habit(text, "study").unwrap()];
        follow_rename(&root, &habits, "School", "Uni").unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text.replace("School/Math", "Uni/Math")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
