//! What an assistant may do, as one list (docs/ACTIONS.md). Every write goes through the same code
//! as the buttons.

use keel_core::dates::due_word;
use keel_core::matching::{NoMatch, find_one};
use keel_core::tasks::Task;
use serde_json::{Value, json};

use super::*;

const MAX_TEXT: usize = 500;
const MAX_STEPS: usize = 20;
const MAX_AMOUNT: f64 = 1_000_000_000.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    // Braces, not a unit variant: serde lets a unit variant take any field.
    GetToday {},
    AddTask {
        text: String,
        bucket: Option<String>,
        due: Option<String>,
    },
    EditTask {
        task: String,
        bucket: Option<String>,
        new_text: Option<String>,
        new_due: Option<String>,
        new_bucket: Option<String>,
    },
    SetTaskDone {
        task: String,
        bucket: Option<String>,
        done: bool,
    },
    AddSteps {
        task: String,
        bucket: Option<String>,
        steps: Vec<String>,
    },
    SetHabitDone {
        habit: String,
        done: bool,
    },
    AddToCounter {
        counter: String,
        amount: f64,
    },
    StartTimer {
        minutes: Option<u64>,
        label: Option<String>,
        bucket: Option<String>,
    },
    ControlTimer {
        command: TimerCommand,
    },
    LogTime {
        minutes: u32,
        label: Option<String>,
        start: Option<String>,
    },
    EditSession {
        start: String,
        minutes: Option<u32>,
        label: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerCommand {
    Pause,
    Resume,
    Stop,
}

#[derive(Debug)]
pub struct Answer {
    /// One plain sentence.
    pub text: String,
    pub data: Option<Value>,
}

fn said(text: String) -> Result<Answer, String> {
    Ok(Answer { text, data: None })
}

/// Name, description and JSON Schema of the fields for every action.
pub fn schemas() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let flag = |about: &str| json!({ "type": "boolean", "description": about });
    let minutes = |about: &str| json!({ "type": "integer", "minimum": 1, "maximum": 600, "description": about });
    let one = |name: &str, about: &str, fields: Value, required: &[&str]| {
        json!({
            "name": name,
            "description": about,
            "schema": {
                "type": "object",
                "properties": fields,
                "required": required,
                "additionalProperties": false,
            },
        })
    };
    let task = || text("The name of the task, or a part of it.");
    let in_bucket = || text("The bucket the task is in, to tell two tasks apart.");
    json!([
        one(
            "get_today",
            "Read today's habits, open tasks, counters, buckets, sessions and timer.",
            json!({}),
            &[],
        ),
        one(
            "add_task",
            "Add a task.",
            json!({
                "text": text("What has to be done."),
                "bucket": text("An existing bucket; leave out for Tasks."),
                "due": text("YYYY-MM-DD, today, tomorrow or a weekday."),
            }),
            &["text"],
        ),
        one(
            "edit_task",
            "Change an open task's name, due date or bucket.",
            json!({
                "task": task(),
                "bucket": in_bucket(),
                "new_text": text("The new name."),
                "new_due": text("YYYY-MM-DD, today, tomorrow, a weekday, or none to clear it."),
                "new_bucket": text("The existing bucket to move it to."),
            }),
            &["task"],
        ),
        one(
            "set_task_done",
            "Tick a task off, or open it again.",
            json!({
                "task": task(),
                "bucket": in_bucket(),
                "done": flag("True to tick it off, false to open it again."),
            }),
            &["task", "done"],
        ),
        one(
            "add_steps",
            "Add small steps under an open task.",
            json!({
                "task": task(),
                "bucket": in_bucket(),
                "steps": {
                    "type": "array",
                    "items": { "type": "string" },
                    "minItems": 1,
                    "maxItems": MAX_STEPS,
                },
            }),
            &["task", "steps"],
        ),
        one(
            "set_habit_done",
            "Tick or untick one of today's habits.",
            json!({
                "habit": text("The name of the habit."),
                "done": flag("True to tick it, false to untick it."),
            }),
            &["habit", "done"],
        ),
        one(
            "add_to_counter",
            "Add to today's count of a counter, or take away with a negative amount.",
            json!({
                "counter": text("The name of the counter."),
                "amount": { "type": "number", "description": "Up to 3 decimals, not 0." },
            }),
            &["counter", "amount"],
        ),
        one(
            "start_timer",
            "Start a lock-in session.",
            json!({
                "minutes": minutes("How long; leave out to count up."),
                "label": text("What the session is for."),
                "bucket": text("The existing bucket to work in."),
            }),
            &[],
        ),
        one(
            "control_timer",
            "Pause, resume or stop the running session; stop logs it.",
            json!({ "command": { "type": "string", "enum": ["pause", "resume", "stop"] } }),
            &["command"],
        ),
        one(
            "log_time",
            "Log time already spent today.",
            json!({
                "minutes": minutes("How long it lasted."),
                "label": text("What it was for."),
                "start": text("When it started, HH:MM."),
            }),
            &["minutes"],
        ),
        one(
            "edit_session",
            "Change the length or label of one of today's sessions.",
            json!({
                "start": text("When that session started, HH:MM."),
                "minutes": minutes("The new length."),
                "label": text("The new label."),
            }),
            &["start"],
        ),
    ])
}

/// What one change of a list would do, worked out without writing.
#[derive(Debug)]
pub struct Planned {
    /// A proposal in plain words, or why it can't be done.
    pub text: String,
    pub problem: bool,
    /// False for the timer and the current bucket: no file holds them.
    pub undoable: bool,
    /// The files it may write.
    pub files: Vec<PathBuf>,
    /// The two files of a move, which are undone together.
    pub together: Vec<PathBuf>,
}

/// What `perform` would do with each, in the same order. Nothing is written.
pub fn plan(keel: &Keel, list: &[Action]) -> Result<Vec<Planned>, String> {
    let (vault, _) = writable_vault(keel)?;
    let links = keel.links();
    let today = keel_fs::today();
    // Today's note, and its neighbours in case the day turns while the list runs.
    let notes: Vec<PathBuf> = [today.pred_opt(), Some(today), today.succ_opt()]
        .into_iter()
        .flatten()
        .map(|d| vault.join("daily").join(format!("{d}.md")))
        .collect();
    Ok(list
        .iter()
        .map(|action| {
            let undoable = !matches!(
                action,
                Action::StartTimer { .. } | Action::ControlTimer { .. }
            );
            let mut buckets = Vec::new();
            let planned = perform(keel, action.clone(), Some(&mut buckets)).and_then(|answer| {
                let files = (buckets.iter())
                    .map(|b| bucket_target(&links, &vault, Some(b)).map(|t| t.0))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((answer.text, files))
            });
            match planned {
                Ok((text, mut files)) => {
                    let together = match files.len() {
                        0 | 1 => Vec::new(),
                        _ => files.clone(),
                    };
                    files.extend(notes.iter().cloned());
                    Planned {
                        text: shown_plainly(&text),
                        problem: false,
                        undoable,
                        files,
                        together,
                    }
                }
                Err(text) => Planned {
                    text: shown_plainly(&text),
                    problem: true,
                    undoable,
                    files: Vec::new(),
                    together: Vec::new(),
                },
            }
        })
        .collect())
}

/// "Friday 1 Jan", with the year when it is past or nearly a year off.
fn day(date: NaiveDate) -> String {
    let away = (date - keel_fs::today()).num_days();
    let year = if (0..300).contains(&away) { "" } else { " %Y" };
    date.format(&format!("%A %-d %b{year}")).to_string()
}

/// Do one action. The open windows reload afterwards.
pub fn run(app: &AppHandle, action: Action) -> Result<Answer, String> {
    let keel = app.state::<Keel>();
    let reads = matches!(action, Action::GetToday {});
    let answer = match action {
        Action::StartTimer {
            minutes,
            label,
            bucket,
        } => start_timer(&keel, minutes, label, bucket, None, |m, l| {
            start_focus(app, m, l)
        }),
        Action::ControlTimer {
            command: TimerCommand::Stop,
        } => stop_timer(&keel, || finish_focus(app, true)),
        Action::ControlTimer {
            command: TimerCommand::Resume,
        } => hold_timer(&keel, false, false).inspect(|_| close_card(app)),
        other => perform(&keel, other, None),
    };
    // Also after a failure: an edit can stop halfway.
    goals::announce(app);
    if !reads {
        let _ = app.emit("focus-changed", ());
    }
    answer
}

#[cfg(test)]
pub fn perform_for_tests(keel: &Keel, action: Action) -> Result<Answer, String> {
    perform(keel, action, None)
}

/// Every action that needs no window. With `plan`, nothing is written: the answer says what would
/// happen and `plan` gets the buckets whose files would change. Timer actions can only be planned.
fn perform(keel: &Keel, action: Action, plan: Option<&mut Vec<String>>) -> Result<Answer, String> {
    match action {
        Action::GetToday {} => get_today(keel),
        Action::AddTask { text, bucket, due } => add(keel, &text, bucket, due, plan),
        Action::EditTask {
            task,
            bucket,
            new_text,
            new_due,
            new_bucket,
        } => change_task(
            keel,
            &task,
            bucket.as_deref(),
            new_text,
            new_due,
            new_bucket,
            plan,
        ),
        Action::SetTaskDone { task, bucket, done } => {
            let (_, snapshot) = writable_vault(keel)?;
            let t = find_task(&snapshot, &task, bucket.as_deref(), !done)?;
            if let Some(touched) = plan {
                touched.push(t.bucket.clone());
                let (verb, again) = if done {
                    ("Tick off", "")
                } else {
                    ("Open", " again")
                };
                let place = bucket_name(&t.bucket);
                return said(format!("{verb} \"{}\"{again} in {place}", t.text));
            }
            edit_task(
                keel,
                Some(&t.bucket),
                t.line_index,
                &t.raw_text,
                |file, i| edits::set_task_done(file, i, done),
            )?;
            let verb = if done { "Ticked off" } else { "Opened" };
            let again = if done { "" } else { " again" };
            said(format!("{verb} \"{}\"{again}.", t.text))
        }
        Action::AddSteps {
            task,
            bucket,
            steps,
        } => {
            if steps.is_empty() || steps.len() > MAX_STEPS {
                return Err(format!("Give from 1 to {MAX_STEPS} steps."));
            }
            let steps = steps
                .iter()
                .map(|s| clean(s, "A step"))
                .collect::<Result<Vec<_>, _>>()?;
            let (_, snapshot) = writable_vault(keel)?;
            let t = find_task(&snapshot, &task, bucket.as_deref(), false)?;
            let s = if steps.len() == 1 { "step" } else { "steps" };
            if let Some(touched) = plan {
                touched.push(t.bucket.clone());
                let list = steps.join(", ");
                let place = bucket_name(&t.bucket);
                return said(format!(
                    "Add {} {s} to \"{}\" in {place}: {list}",
                    steps.len(),
                    t.text
                ));
            }
            edit_task(
                keel,
                Some(&t.bucket),
                t.line_index,
                &t.raw_text,
                |file, i| edits::add_steps(file, i, &steps),
            )?;
            said(format!("Added {} {s} to \"{}\".", steps.len(), t.text))
        }
        Action::SetHabitDone { habit, done } => habit_done(keel, &habit, done, plan),
        Action::AddToCounter { counter, amount } => count(keel, &counter, amount, plan),
        Action::LogTime {
            minutes,
            label,
            start,
        } => log_time(keel, minutes, label, start, plan),
        Action::EditSession {
            start,
            minutes,
            label,
        } => change_session(keel, &start, minutes, label, plan),
        Action::ControlTimer {
            command: TimerCommand::Pause,
        } => hold_timer(keel, true, plan.is_some()),
        Action::ControlTimer {
            command: TimerCommand::Resume,
        } => hold_timer(keel, false, plan.is_some()),
        Action::StartTimer {
            minutes,
            label,
            bucket,
        } if plan.is_some() => start_timer(keel, minutes, label, bucket, plan, |_, _| Ok(())),
        Action::ControlTimer {
            command: TimerCommand::Stop,
        } if plan.is_some() => {
            if keel.session.lock().unwrap().is_none() {
                return Err("No session is running.".into());
            }
            said("Stop the session and log it".into())
        }
        Action::StartTimer { .. }
        | Action::ControlTimer {
            command: TimerCommand::Stop,
        } => Err("That needs the Narai window.".into()),
    }
}

/// Characters that change how a line reads without being seen: direction marks and zero widths. The
/// joiners stay, since emoji and some scripts need them.
fn is_hidden(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// Text for the prompt box, where a hidden character has to be seen.
pub fn shown_plainly(text: &str) -> String {
    text.replace(is_hidden, "\u{fffd}")
}

/// A typed field: one trimmed line, not empty, not huge.
fn clean(text: &str, what: &str) -> Result<String, String> {
    let line = text
        .replace("\r\n", " ")
        .replace(char::is_control, " ")
        .replace(is_hidden, "");
    let line = line.trim();
    if line.is_empty() {
        return Err(format!("{what} can't be empty."));
    }
    if line.chars().count() > MAX_TEXT {
        return Err(format!("{what} can be {MAX_TEXT} characters at most."));
    }
    Ok(line.to_string())
}

fn session_minutes(minutes: u32) -> Result<(), String> {
    if (1..=600).contains(&minutes) {
        Ok(())
    } else {
        Err("A session lasts a whole number of minutes, from 1 to 600.".into())
    }
}

fn bucket_name(bucket: &str) -> &str {
    if bucket.is_empty() { "Tasks" } else { bucket }
}

/// The existing bucket `wanted` means, "" being Tasks. Never creates one.
fn find_bucket(buckets: &[String], wanted: &str) -> Result<String, String> {
    let all: Vec<String> = std::iter::once(String::new())
        .chain(buckets.iter().cloned())
        .collect();
    let lower = wanted.trim().to_lowercase();
    // A full path wins, or a top bucket could never be named beside a nested namesake.
    if let Some(b) = all.iter().find(|b| bucket_name(b).to_lowercase() == lower) {
        return Ok(b.clone());
    }
    let names = |b: &String| {
        let full = bucket_name(b);
        let last = full.rsplit('/').next().unwrap_or(full);
        vec![full.to_string(), last.to_string()]
    };
    let list = |found: Vec<&String>| {
        let names: Vec<_> = found.into_iter().map(|b| bucket_name(b)).collect();
        names.join(", ")
    };
    find_one(wanted, &all, names).cloned().map_err(|e| match e {
        NoMatch::NotFound => format!(
            "There's no bucket called \"{}\". Buckets: {}.",
            wanted.trim(),
            list(all.iter().collect())
        ),
        NoMatch::Ambiguous(found) => format!(
            "More than one bucket matches \"{}\": {}.",
            wanted.trim(),
            list(found)
        ),
    })
}

/// The one open (or, with `done`, ticked) task called `wanted`, in `bucket` if given.
fn find_task(
    snapshot: &keel_fs::Snapshot,
    wanted: &str,
    bucket: Option<&str>,
    done: bool,
) -> Result<Task, String> {
    let bucket = bucket
        .map(|b| find_bucket(&snapshot.vault.buckets, b))
        .transpose()?;
    let tasks: Vec<Task> = snapshot
        .vault
        .tasks
        .iter()
        .filter(|t| t.done == done && bucket.as_ref().is_none_or(|b| *b == t.bucket))
        .cloned()
        .collect();
    let kind = if done { "ticked" } else { "open" };
    find_one(wanted, &tasks, |t| vec![t.text.clone()])
        .cloned()
        .map_err(|e| match e {
            NoMatch::NotFound => {
                let place = bucket
                    .as_ref()
                    .map_or(String::new(), |b| format!(" in {}", bucket_name(b)));
                format!("No {kind} task called \"{}\"{place}.", wanted.trim())
            }
            NoMatch::Ambiguous(found) => {
                let list: Vec<_> = found
                    .iter()
                    .map(|t| format!("\"{}\" in {}", t.text, bucket_name(&t.bucket)))
                    .collect();
                format!(
                    "More than one {kind} task matches \"{}\", so nothing changed: {}.",
                    wanted.trim(),
                    list.join(", ")
                )
            }
        })
}

fn read_due(word: &str) -> Result<NaiveDate, String> {
    due_word(word, keel_fs::today()).ok_or_else(|| {
        format!(
            "\"{}\" is not a day Narai knows. Use YYYY-MM-DD, today, tomorrow or a weekday.",
            word.trim()
        )
    })
}

pub fn get_today(keel: &Keel) -> Result<Answer, String> {
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let today = keel_fs::today();
    // Not writable_vault: a folder that can only be read can still be read.
    let (snapshot, _) = load_all(keel, &vault, history_start(today)).map_err(|e| e.to_string())?;
    let view = today_view(&snapshot.vault, today);
    let habits: Vec<_> = view
        .habits
        .iter()
        .map(|h| json!({ "name": h.name, "done": h.done }))
        .collect();
    let tasks: Vec<_> = view
        .tasks
        .iter()
        .filter(|t| !t.done)
        .map(|t| {
            let steps: Vec<_> = t
                .steps
                .iter()
                .map(|s| json!({ "text": s.text, "done": s.done }))
                .collect();
            json!({ "text": t.text, "bucket": bucket_name(&t.bucket), "due": t.due, "steps": steps })
        })
        .collect();
    let counters: Vec<_> = view
        .counters
        .iter()
        .map(|c| {
            json!({
                "name": c.name,
                "count": counters::format_amount(c.count),
                "unit": c.unit,
                "target": c.target.map(counters::format_amount),
            })
        })
        .collect();
    let sessions: Vec<_> = view
        .focus_log
        .iter()
        .map(|f| json!({ "start": f.start, "minutes": f.minutes, "label": f.label }))
        .collect();
    let timer = match keel.session.lock().unwrap().as_ref() {
        Some(s) => {
            let status = s.status(Instant::now());
            json!({
                "running": true,
                "paused": status.paused || status.drift_paused,
                "label": status.label,
                "elapsed_minutes": status.elapsed_ms / 60_000,
                "planned_minutes": status.planned_minutes,
            })
        }
        None => json!({
            "running": false,
            "paused": false,
            "label": null,
            "elapsed_minutes": 0,
            "planned_minutes": null,
        }),
    };
    let text = format!(
        "Today is {today}. Habits left: {}. Open tasks: {}. Minutes logged: {}.",
        view.habits.iter().filter(|h| !h.done).count(),
        tasks.len(),
        view.focus_minutes
    );
    Ok(Answer {
        text,
        data: Some(json!({
            "date": today,
            "habits": habits,
            "tasks": tasks,
            "counters": counters,
            "buckets": view.buckets,
            "sessions": sessions,
            "timer": timer,
        })),
    })
}

fn add(
    keel: &Keel,
    text: &str,
    bucket: Option<String>,
    due: Option<String>,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    let text = clean(text, "A task")?;
    let due = due.as_deref().map(read_due).transpose()?;
    let (_, snapshot) = writable_vault(keel)?;
    let bucket = find_bucket(
        &snapshot.vault.buckets,
        bucket.as_deref().unwrap_or("Tasks"),
    )?;
    if let Some(touched) = plan {
        named_task(&text)?;
        let due = due.map_or(String::new(), |d| format!(", due {}", day(d)));
        let place = bucket_name(&bucket);
        touched.push(bucket.clone());
        return said(format!("Add \"{text}\" to {place}{due}"));
    }
    let due = due.map(|d| d.to_string());
    new_task(keel, &text, due.as_deref(), Some(&bucket))?;
    let due = due.map_or(String::new(), |d| format!(", due {d}"));
    said(format!(
        "Added \"{text}\" to {}{due}.",
        bucket_name(&bucket)
    ))
}

fn change_task(
    keel: &Keel,
    task: &str,
    bucket: Option<&str>,
    new_text: Option<String>,
    new_due: Option<String>,
    new_bucket: Option<String>,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    // Everything is checked before the first write.
    if new_text.is_none() && new_due.is_none() && new_bucket.is_none() {
        return Err("Say what to change: the name, the due date or the bucket.".into());
    }
    let new_text = new_text.map(|t| clean(&t, "A task")).transpose()?;
    if let Some(t) = &new_text {
        named_task(t)?;
    }
    // Outer None leaves the date alone, inner None clears it.
    let new_due = match new_due.as_deref().map(str::trim) {
        None => None,
        Some(w) if w.is_empty() || w.eq_ignore_ascii_case("none") => Some(None),
        Some(w) => Some(Some(read_due(w)?)),
    };
    let (_, snapshot) = writable_vault(keel)?;
    let t = find_task(&snapshot, task, bucket, false)?;
    let to = new_bucket
        .map(|b| find_bucket(&snapshot.vault.buckets, &b))
        .transpose()?
        .filter(|b| *b != t.bucket);

    if let Some(touched) = plan {
        touched.push(t.bucket.clone());
        touched.extend(to.clone());
        // Where it is now too: two tasks can have one name.
        let name = format!("\"{}\" in {}", t.text, bucket_name(&t.bucket));
        return said(match (&new_text, new_due, &to) {
            (None, None, None) => format!("{name} is already in that bucket, so nothing changes"),
            (None, None, Some(to)) => format!("Move {name} to {}", bucket_name(to)),
            (None, Some(Some(d)), None) => format!("Move {name} to {}", day(d)),
            (None, Some(None), None) => format!("Clear the due date of {name}"),
            _ => {
                let mut will = Vec::new();
                if let Some(new) = &new_text {
                    will.push(format!("rename it to \"{new}\""));
                }
                match new_due {
                    Some(Some(d)) => will.push(format!("set it due {}", day(d))),
                    Some(None) => will.push("clear its due date".to_string()),
                    None => {}
                }
                if let Some(to) = &to {
                    will.push(format!("move it to {}", bucket_name(to)));
                }
                format!("For {name}: {}", will.join(", "))
            }
        });
    }

    let mut changed = Vec::new();
    let raw = std::cell::RefCell::new(t.raw_text.clone());
    if new_text.is_some() || new_due.is_some() {
        // One write for both, so the two can't half happen.
        edit_task(
            keel,
            Some(&t.bucket),
            t.line_index,
            &t.raw_text,
            |file, i| {
                let mut next = file.to_string();
                let mut wrote = false;
                let mut typed = None;
                if let Some(new) = &new_text {
                    let edit = edits::set_task_text(&next, i, new);
                    (next, wrote) = (edit.text, edit.changed);
                    typed = extract_due(new).1;
                }
                // The new name keeps the old date unless a date was given.
                let due = new_due.unwrap_or(typed.or(t.due));
                let edit = edits::set_task_due(&next, i, due, snapshot.config.due_format);
                wrote |= edit.changed;
                let after = keel_core::tasks::parse_tasks(&edit.text);
                if let Some(now) = after.into_iter().find(|a| a.line_index == i) {
                    *raw.borrow_mut() = now.raw_text;
                }
                EditResult {
                    text: edit.text,
                    changed: wrote,
                }
            },
        )?;
        if let Some(new) = &new_text {
            changed.push(format!("renamed it to \"{new}\""));
        }
        match new_due {
            Some(Some(d)) => changed.push(format!("set it due {d}")),
            Some(None) => changed.push("cleared its due date".to_string()),
            None => {}
        }
    }
    if let Some(to) = &to {
        let raw = raw.into_inner();
        move_to(keel, Some(&t.bucket), t.line_index, &raw, Some(to), None).map_err(|e| {
            if changed.is_empty() {
                e
            } else {
                format!(
                    "For \"{}\" Narai {}, but could not move it: {e}",
                    t.text,
                    changed.join(" and ")
                )
            }
        })?;
        changed.push(format!("moved it to {}", bucket_name(to)));
    }
    if changed.is_empty() {
        return said(format!("\"{}\" is already in that bucket.", t.text));
    }
    said(format!(
        "For \"{}\" Narai {}.",
        t.text,
        changed.join(" and ")
    ))
}

fn habit_done(
    keel: &Keel,
    wanted: &str,
    done: bool,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    let (_, snapshot) = writable_vault(keel)?;
    let today = keel_fs::today();
    let listed = today_view(&snapshot.vault, today).habits;
    let aliases = |slug: &str| {
        let habit = snapshot.vault.habits.iter().find(|h| h.slug == slug);
        habit.map(|h| h.aliases.clone()).unwrap_or_default()
    };
    let names = |h: &keel_core::vault::HabitToday| {
        let mut all = aliases(&h.slug);
        all.push(h.name.clone());
        all
    };
    let habit = find_one(wanted, &listed, names).map_err(|e| {
        let (lead, found) = match e {
            NoMatch::NotFound => ("is not one of today's habits", listed.iter().collect()),
            NoMatch::Ambiguous(found) => ("matches more than one habit", found),
        };
        let found: Vec<_> = found.iter().map(|h| h.name.as_str()).collect();
        let found = if found.is_empty() {
            "none".to_string()
        } else {
            found.join(", ")
        };
        format!("\"{}\" {lead}: {found}.", wanted.trim())
    })?;
    let state = if done { "done" } else { "not done" };
    if habit.done == done {
        return said(format!("{} is already {state} today.", habit.name));
    }
    if plan.is_some() {
        let verb = if done { "Tick" } else { "Untick" };
        return said(format!("{verb} {}", habit.name));
    }
    tick_habit(keel, today, &habit.name, done)?;
    said(format!("Marked {} {state} today.", habit.name))
}

fn count(
    keel: &Keel,
    wanted: &str,
    amount: f64,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    let milli = amount * 1000.0;
    if !amount.is_finite() || amount == 0.0 || amount.abs() > MAX_AMOUNT {
        return Err("Give an amount other than 0, and not a huge one.".into());
    }
    if (milli - milli.round()).abs() > 1e-3 {
        return Err("An amount has 3 decimals at most.".into());
    }
    let (_, snapshot) = writable_vault(keel)?;
    let active: Vec<_> = snapshot
        .vault
        .counters
        .iter()
        .filter(|c| !c.archived)
        .collect();
    let names = |c: &&counters::Counter| {
        let mut all = c.aliases.clone();
        all.push(c.name.clone());
        all
    };
    let counter = find_one(wanted, &active, names).map_err(|e| {
        let (lead, found) = match e {
            NoMatch::NotFound => ("is not a counter. Counters", active.iter().collect()),
            NoMatch::Ambiguous(found) => ("matches more than one counter", found),
        };
        let found: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
        let found = if found.is_empty() {
            "none".to_string()
        } else {
            found.join(", ")
        };
        format!("\"{}\" {lead}: {found}.", wanted.trim())
    })?;
    if plan.is_some() {
        let n = counters::format_amount(milli.round().abs() as u64);
        let unit = counter
            .unit
            .as_deref()
            .map_or(String::new(), |u| format!(" {u}"));
        let (verb, to) = if amount > 0.0 {
            ("Add", "to")
        } else {
            ("Take", "from")
        };
        return said(format!("{verb} {n}{unit} {to} {}", counter.name));
    }
    let (title, _) = bump_today(keel, &counter.slug, milli.round() as i64)?;
    said(format!("Today's count is now {title}."))
}

fn start_timer(
    keel: &Keel,
    minutes: Option<u64>,
    label: Option<String>,
    bucket: Option<String>,
    plan: Option<&mut Vec<String>>,
    start: impl FnOnce(Option<u64>, Option<String>) -> Result<(), String>,
) -> Result<Answer, String> {
    if keel.session.lock().unwrap().is_some() {
        return Err("A session is already running.".into());
    }
    if let Some(m) = minutes {
        session_minutes(u32::try_from(m).unwrap_or(u32::MAX))?;
    }
    let label = label.map(|l| clean(&l, "A label")).transpose()?;
    let (_, snapshot) = writable_vault(keel)?;
    // A lock-in works in the current bucket, as picked on the screen.
    let bucket = bucket
        .map(|b| find_bucket(&snapshot.vault.buckets, &b))
        .transpose()?;
    if plan.is_some() {
        let what = label.map_or(String::new(), |l| format!(" for \"{l}\""));
        let place = bucket.map_or(String::new(), |b| format!(" in {}", bucket_name(&b)));
        return said(match minutes {
            Some(m) => format!("Start a {m} minute session{what}{place}"),
            None => format!("Start a session{what}{place}, counting up"),
        });
    }
    if let Some(bucket) = bucket {
        keel.update(|s| s.current_bucket = Some(bucket))?;
    }
    start(minutes, label.clone())?;
    let what = label.map_or(String::new(), |l| format!(" for \"{l}\""));
    said(match minutes {
        Some(m) => format!("Started a {m} minute session{what}."),
        None => format!("Started a session{what}, counting up."),
    })
}

fn hold_timer(keel: &Keel, pause: bool, dry: bool) -> Result<Answer, String> {
    let mut session = keel.session.lock().unwrap();
    let s = session.as_mut().ok_or("No session is running.")?;
    let held = s.is_paused() || s.is_drift_paused();
    if pause {
        if s.is_paused() {
            return Err("The session is already paused.".into());
        }
        if dry {
            return said("Pause the session".into());
        }
        s.pause(Instant::now());
        said("Paused the session.".into())
    } else {
        if !held {
            return Err("The session is already running.".into());
        }
        if dry {
            return said("Resume the session".into());
        }
        s.resume(Instant::now());
        said("Resumed the session.".into())
    }
}

fn stop_timer(keel: &Keel, finish: impl FnOnce() -> Result<u32, String>) -> Result<Answer, String> {
    let label = match keel.session.lock().unwrap().as_ref() {
        Some(s) => s.label.clone(),
        None => return Err("No session is running.".into()),
    };
    let waiting = keel.settings.lock().unwrap().waiting_sessions.len();
    let minutes = finish()?;
    let what = label.map_or(String::new(), |l| format!(" for \"{l}\""));
    said(if minutes == 0 {
        "Stopped the session. It was under a minute, so nothing was logged.".into()
    } else if keel.settings.lock().unwrap().waiting_sessions.len() > waiting {
        format!(
            "Stopped the session. {minutes} minutes{what} will be logged when your folder is back."
        )
    } else {
        format!("Stopped the session and logged {minutes} minutes{what}.")
    })
}

/// The start to write for `minutes` logged at `now`, on a day that began at `day_start` o'clock.
fn logged_start(
    now: &str,
    day_start: u32,
    minutes: u32,
    start: Option<&str>,
) -> Result<Option<String>, String> {
    let day_began = format!("{day_start:02}:00");
    let since_day = minutes_since(&day_began, now).ok_or("That is not a time.")?;
    let Some(start) = start else {
        let clock = day_start * 60 + since_day.saturating_sub(minutes);
        let clock = clock % (24 * 60);
        return Ok((minutes <= since_day).then(|| format!("{:02}:{:02}", clock / 60, clock % 60)));
    };
    let start = parse_time_of_day(start).ok_or("Start times are written HH:MM.")?;
    let ago = minutes_since(&start, now).ok_or("That is not a time.")?;
    if minutes > ago {
        return Err("That would end in the future.".into());
    }
    // A session belongs to the day it ends (spec section 4).
    if ago - minutes >= since_day {
        return Err("Only time that ends today can be logged.".into());
    }
    Ok(Some(start))
}

fn log_time(
    keel: &Keel,
    minutes: u32,
    label: Option<String>,
    start: Option<String>,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    session_minutes(minutes)?;
    let label = label.map(|l| clean(&l, "A label")).transpose()?;
    let (vault, _) = writable_vault(keel)?;
    let today = keel_fs::today();
    let day_start = keel.settings.lock().unwrap().day_start.min(11);
    // A start worked out from the clock is not shown: it moves while the list is being read.
    let asked = start.is_some();
    let start = logged_start(&keel_fs::now_hhmm(), day_start, minutes, start.as_deref())?;
    if !edits::label_reads_back(label.as_deref(), start.as_deref()) {
        return Err(
            "Start the label with a word: a time there would read as the start time.".into(),
        );
    }
    if plan.is_some() {
        let what = label.map_or(String::new(), |l| format!(" for \"{l}\""));
        let at = (start.filter(|_| asked)).map_or(String::new(), |s| format!(", starting at {s}"));
        return said(format!("Log {minutes} minutes{what}{at}"));
    }
    let path = vault.join("daily").join(format!("{today}.md"));
    keel_fs::edit(&path, Some(&edits::new_daily_file(today)), |text| {
        edits::append_focus(text, minutes, label.as_deref(), start.as_deref())
    })
    .map_err(|e| e.to_string())?;
    let what = label.map_or(String::new(), |l| format!(" for \"{l}\""));
    let at = start.map_or(String::new(), |s| format!(", starting at {s}"));
    said(format!("Logged {minutes} minutes{what}{at}."))
}

fn change_session(
    keel: &Keel,
    start: &str,
    minutes: Option<u32>,
    label: Option<String>,
    plan: Option<&mut Vec<String>>,
) -> Result<Answer, String> {
    let start = parse_time_of_day(start).ok_or("Start times are written HH:MM.")?;
    if minutes.is_none() && label.is_none() {
        return Err("Say what to change: the length or the label.".into());
    }
    let label = label.map(|l| clean(&l, "A label")).transpose()?;
    let (_, snapshot) = writable_vault(keel)?;
    let today = keel_fs::today();
    let found: Vec<_> = snapshot
        .vault
        .days
        .iter()
        .filter(|d| d.date == today)
        .flat_map(|d| &d.focus)
        .filter(|f| f.start.as_ref() == Some(&start))
        .collect();
    let entry = match found[..] {
        [] => return Err(format!("No session today started at {start}.")),
        [one] => one,
        _ => {
            return Err(format!(
                "More than one session today started at {start}, so nothing changed."
            ));
        }
    };
    let new_minutes = minutes.unwrap_or(entry.minutes);
    let new_label = label.or_else(|| entry.label.clone());
    if plan.is_some() {
        let what = (new_label.as_ref()).map_or(String::new(), |l| format!(" for \"{l}\""));
        return said(format!(
            "Change the session at {start} to {new_minutes} minutes{what}"
        ));
    }
    change_focus(
        keel,
        entry.line_index,
        entry.minutes,
        entry.label.clone(),
        Some(start.clone()),
        new_minutes,
        new_label.clone(),
    )?;
    let what = new_label.map_or(String::new(), |l| format!(" for \"{l}\""));
    said(format!(
        "The session at {start} is now {new_minutes} minutes{what}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with two buckets, two habits and a counter, and the app state that reads it.
    struct Folder {
        keel: Keel,
        dir: PathBuf,
    }

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir =
                std::env::temp_dir().join(format!("narai-actions-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let file = |path: &str, text: &str| {
                let path = dir.join("vault").join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            };
            file("habits/gym.md", "---\ntype: habit\nname: Gym\n---\n");
            file("habits/read.md", "---\ntype: habit\nname: Read\n---\n");
            file(
                "counters/water.md",
                "---\ntype: counter\nname: Water\nunit: glasses\n---\n",
            );
            file("tasks.md", "# Tasks\n- [ ] Essay (due 2027-01-01)\n");
            file("tasks/School.md", "- [ ] Essay draft\n- [x] Old quiz\n");
            file("tasks/Work/School.md", "- [ ] Report\n");
            let keel = Keel::load(dir.join("settings.json"));
            keel.set_vault(dir.join("vault")).unwrap();
            Folder { keel, dir }
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.dir.join("vault").join(path)).unwrap()
        }

        fn daily(&self) -> String {
            self.read(&format!("daily/{}.md", keel_fs::today()))
        }

        fn run(&self, action: Value) -> Result<String, String> {
            let action = serde_json::from_value(action).map_err(|e| e.to_string())?;
            perform(&self.keel, action, None).map(|a| a.text)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// The names serde lists when it refuses one: "expected one of `a`, `b`".
    fn expected(value: Value) -> Vec<String> {
        let error = serde_json::from_value::<Action>(value)
            .unwrap_err()
            .to_string();
        let list = error.split_once("expected").map_or("", |(_, rest)| rest);
        list.split('`')
            .skip(1)
            .step_by(2)
            .map(String::from)
            .collect()
    }

    #[test]
    fn the_schemas_match_what_is_accepted() {
        let schemas = schemas();
        let listed = schemas.as_array().unwrap();
        let mut names: Vec<_> = listed.iter().map(|s| s["name"].as_str().unwrap()).collect();
        let mut actions = expected(json!({ "action": "nope" }));
        names.sort_unstable();
        actions.sort_unstable();
        assert_eq!(names, actions);

        for one in listed {
            let name = &one["name"];
            let fields = one["schema"]["properties"].as_object().unwrap();
            let mut accepted = expected(json!({ "action": name, "nope": 1 }));
            accepted.sort_unstable();
            let mut written: Vec<_> = fields.keys().cloned().collect();
            written.sort_unstable();
            assert_eq!(written, accepted, "{name}");

            let mut full = serde_json::Map::from_iter([("action".to_string(), name.clone())]);
            for (field, schema) in fields {
                let value = match schema["type"].as_str().unwrap() {
                    "boolean" => json!(true),
                    "integer" | "number" => json!(5),
                    "array" => json!(["a"]),
                    _ => schema.get("enum").map_or(json!("a"), |e| e[0].clone()),
                };
                full.insert(field.clone(), value);
            }
            let parses = |m: &serde_json::Map<String, Value>| {
                serde_json::from_value::<Action>(Value::Object(m.clone())).is_ok()
            };
            assert!(parses(&full), "{name}");
            let required = one["schema"]["required"].as_array().unwrap();
            for field in fields.keys() {
                let mut without = full.clone();
                without.remove(field);
                let needed = required.iter().any(|r| r == field);
                assert_eq!(parses(&without), !needed, "{name} without {field}");
            }
        }
    }

    #[test]
    fn unknown_fields_are_refused_even_with_no_fields() {
        for action in [
            json!({ "action": "get_today", "path": "x" }),
            json!({ "action": "add_task", "text": "a", "path": "x" }),
        ] {
            let error = serde_json::from_value::<Action>(action).unwrap_err();
            assert!(error.to_string().contains("unknown field"), "{error}");
        }
    }

    #[test]
    fn a_task_is_added_to_an_existing_bucket_only() {
        let f = Folder::new("add");
        let add = |bucket: &str, due: &str| {
            f.run(json!({ "action": "add_task", "text": " Lab\nsheet ", "bucket": bucket, "due": due }))
        };
        assert_eq!(
            add("school", "2027-02-01").unwrap(),
            "Added \"Lab sheet\" to School, due 2027-02-01."
        );
        assert!(f.read("tasks/School.md").contains("- [ ] Lab sheet"));
        let error = add("Gym stuff", "today").unwrap_err();
        assert!(
            error.contains("Tasks, School, Work, Work/School"),
            "{error}"
        );
        assert!(add("School", "someday").unwrap_err().contains("someday"));
        assert!(add("School", "none").is_err());
        let long = "a".repeat(501);
        for text in ["  ", long.as_str()] {
            assert!(
                f.run(json!({ "action": "add_task", "text": text }))
                    .is_err()
            );
        }
    }

    #[test]
    fn two_matching_tasks_change_nothing() {
        let f = Folder::new("two");
        let before = (f.read("tasks.md"), f.read("tasks/School.md"));
        let error = f
            .run(json!({ "action": "set_task_done", "task": "ess", "done": true }))
            .unwrap_err();
        assert!(error.contains("\"Essay\" in Tasks"), "{error}");
        assert!(error.contains("\"Essay draft\" in School"), "{error}");
        assert_eq!(before, (f.read("tasks.md"), f.read("tasks/School.md")));
    }

    #[test]
    fn control_characters_become_spaces() {
        assert_eq!(clean("a\0b\r\nc\u{1b}d", "Text").unwrap(), "a b c d");
    }

    #[test]
    fn a_linked_bucket_takes_tasks_and_ticks() {
        let f = Folder::new("linked");
        let project = f.dir.join("Site");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("narai.md"), "# Site\n").unwrap();
        add_link(&f.keel, project.to_str().unwrap()).unwrap();
        f.run(json!({ "action": "add_task", "text": "Ship", "bucket": "site" }))
            .unwrap();
        f.run(json!({ "action": "set_task_done", "task": "ship", "done": true }))
            .unwrap();
        let text = fs::read_to_string(project.join("narai.md")).unwrap();
        assert_eq!(text, "# Site\n- [x] Ship\n");
    }

    #[test]
    fn a_task_is_ticked_opened_and_given_steps() {
        let f = Folder::new("tick");
        let tick = |task: &str, done: bool| {
            f.run(json!({ "action": "set_task_done", "task": task, "done": done }))
        };
        assert_eq!(tick("report", true).unwrap(), "Ticked off \"Report\".");
        assert!(f.read("tasks/Work/School.md").contains("- [x] Report"));
        assert!(tick("report", true).is_err());
        assert_eq!(tick("quiz", false).unwrap(), "Opened \"Old quiz\" again.");

        let steps = |steps: Vec<&str>| {
            f.run(json!({ "action": "add_steps", "task": "essay", "bucket": "tasks", "steps": steps }))
        };
        assert_eq!(
            steps(vec!["Outline", "Draft"]).unwrap(),
            "Added 2 steps to \"Essay\"."
        );
        assert!(
            f.read("tasks.md")
                .contains("    - [ ] Outline\n    - [ ] Draft")
        );
        assert!(steps(vec![]).is_err());
        assert!(steps(vec!["a"; 21]).is_err());
    }

    #[test]
    fn a_task_edit_is_checked_whole_before_anything_is_written() {
        let f = Folder::new("edit");
        let edit = |mut action: Value| {
            action["action"] = json!("edit_task");
            action["task"] = json!("Essay");
            action["bucket"] = json!("Tasks");
            f.run(action)
        };
        let before = f.read("tasks.md");
        assert!(edit(json!({ "new_text": "Thesis", "new_bucket": "Nowhere" })).is_err());
        assert!(edit(json!({ "new_text": "Thesis", "new_due": "soon" })).is_err());
        assert!(edit(json!({})).is_err());
        assert_eq!(f.read("tasks.md"), before);

        edit(json!({ "new_text": "Essay v2" })).unwrap();
        assert_eq!(
            f.read("tasks.md"),
            "# Tasks\n- [ ] Essay v2 (due 2027-01-01)\n"
        );
        edit(json!({ "new_due": "none" })).unwrap();
        assert_eq!(f.read("tasks.md"), "# Tasks\n- [ ] Essay v2\n");
        let all = json!({ "new_text": "Essay", "new_due": "2027-03-01", "new_bucket": "School" });
        assert_eq!(
            edit(all).unwrap(),
            "For \"Essay v2\" Narai renamed it to \"Essay\" and set it due 2027-03-01 \
             and moved it to School."
        );
        assert_eq!(f.read("tasks.md"), "# Tasks\n");
        assert!(
            f.read("tasks/School.md")
                .contains("- [ ] Essay (due 2027-03-01)")
        );
    }

    #[test]
    fn habits_and_counters_say_where_they_stand() {
        let f = Folder::new("habit");
        let gym =
            |done: bool| f.run(json!({ "action": "set_habit_done", "habit": "gym", "done": done }));
        assert_eq!(gym(false).unwrap(), "Gym is already not done today.");
        assert!(!f.dir.join("vault/daily").exists());
        assert_eq!(gym(true).unwrap(), "Marked Gym done today.");
        assert!(f.daily().contains("- [x] Gym"));
        assert_eq!(gym(true).unwrap(), "Gym is already done today.");
        let error = f
            .run(json!({ "action": "set_habit_done", "habit": "swim", "done": true }))
            .unwrap_err();
        assert!(error.contains("Gym, Read"), "{error}");

        let add = |amount: f64| {
            f.run(json!({ "action": "add_to_counter", "counter": "water", "amount": amount }))
        };
        assert_eq!(
            add(2.125).unwrap(),
            "Today's count is now Water: 2.125 glasses."
        );
        assert_eq!(add(-9.0).unwrap(), "Today's count is now Water: 0 glasses.");
        for bad in [0.0, 0.0001, 1e12] {
            assert!(add(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn logged_time_ends_today_and_not_in_the_future() {
        let at = |now, day_start, minutes, start| logged_start(now, day_start, minutes, start);
        assert_eq!(at("10:00", 0, 30, None), Ok(Some("09:30".into())));
        assert_eq!(at("00:20", 0, 30, None), Ok(None));
        assert_eq!(at("01:00", 4, 90, None), Ok(Some("23:30".into())));
        assert_eq!(at("10:00", 0, 60, Some("9:00")), Ok(Some("09:00".into())));
        assert!(at("10:00", 0, 61, Some("09:00")).is_err());
        assert!(at("09:00", 0, 60, Some("10:00")).is_err());
        assert!(at("09:00", 0, 1, Some("09:00")).is_err());
        // Began last night and ran past midnight: it ends today.
        assert_eq!(at("00:30", 0, 20, Some("23:50")), Ok(Some("23:50".into())));
        assert!(at("00:30", 0, 10, Some("23:00")).is_err());
        assert!(at("10:00", 0, 30, Some("noon")).is_err());
    }

    #[test]
    fn a_logged_session_can_be_edited_by_its_start() {
        let f = Folder::new("session");
        let today = keel_fs::today();
        fs::create_dir_all(f.dir.join("vault/daily")).unwrap();
        let note = f.dir.join(format!("vault/daily/{today}.md"));
        fs::write(
            &note,
            "## Focus\n- 1m — 00:00 · Maths\n- 5m — 00:01\n- 5m — 00:01\n",
        )
        .unwrap();
        let edit = |mut action: Value| {
            action["action"] = json!("edit_session");
            f.run(action)
        };
        assert_eq!(
            edit(json!({ "start": "0:00", "label": "Physics" })).unwrap(),
            "The session at 00:00 is now 1 minutes for \"Physics\"."
        );
        assert!(f.daily().contains("- 1m — 00:00 · Physics"));
        assert!(
            edit(json!({ "start": "00:01", "minutes": 4 }))
                .unwrap_err()
                .contains("More than one")
        );
        assert!(edit(json!({ "start": "00:02", "minutes": 4 })).is_err());
        assert!(edit(json!({ "start": "00:00", "minutes": 601 })).is_err());
        assert!(edit(json!({ "start": "00:00" })).is_err());

        f.run(json!({ "action": "log_time", "minutes": 1, "label": "Notes" }))
            .unwrap();
        assert!(f.daily().contains("Notes"));
        assert!(
            f.run(json!({ "action": "log_time", "minutes": 601 }))
                .is_err()
        );
    }

    #[test]
    fn the_timer_refuses_what_makes_no_sense() {
        let f = Folder::new("timer");
        let control = |c: &str| f.run(json!({ "action": "control_timer", "command": c }));
        assert!(control("pause").is_err());
        assert!(stop_timer(&f.keel, || Ok(0)).is_err());
        let never = |_, _| panic!("must not start");
        assert!(start_timer(&f.keel, Some(601), None, None, None, never).is_err());
        assert!(start_timer(&f.keel, None, None, Some("Nowhere".into()), None, never).is_err());
        let started = start_timer(
            &f.keel,
            Some(25),
            Some("Essay".into()),
            Some("school".into()),
            None,
            |m, l| {
                let planned = m.map(|m| Duration::from_secs(m * 60));
                *f.keel.session.lock().unwrap() = Some(Session::new(1, l, planned, Instant::now()));
                Ok(())
            },
        );
        assert_eq!(
            started.unwrap().text,
            "Started a 25 minute session for \"Essay\"."
        );
        assert_eq!(
            f.keel.settings.lock().unwrap().current_bucket.as_deref(),
            Some("School")
        );
        assert!(start_timer(&f.keel, None, None, None, None, never).is_err());
        assert!(control("resume").is_err());
        control("pause").unwrap();
        assert!(control("pause").is_err());
        control("resume").unwrap();
        assert_eq!(
            stop_timer(&f.keel, || Ok(3)).unwrap().text,
            "Stopped the session and logged 3 minutes for \"Essay\"."
        );
    }

    #[test]
    fn a_plan_says_what_would_happen_and_writes_nothing() {
        let f = Folder::new("plan");
        let list: Vec<Action> = serde_json::from_value(json!([
            { "action": "set_habit_done", "habit": "gym", "done": true },
            { "action": "add_task", "text": "Lab", "bucket": "school", "due": "today" },
            { "action": "edit_task", "task": "report", "new_bucket": "school" },
            { "action": "add_to_counter", "counter": "water", "amount": -2 },
            { "action": "set_task_done", "task": "ess", "done": true },
            { "action": "set_task_done", "task": "Lab", "done": true },
            { "action": "log_time", "minutes": 1, "label": "Notes" },
            { "action": "start_timer", "bucket": "school" },
            { "action": "control_timer", "command": "stop" },
        ]))
        .unwrap();
        let before = (f.read("tasks.md"), f.read("tasks/School.md"));
        let plan = plan(&f.keel, &list).unwrap();
        let text: Vec<&str> = plan.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(text[0], "Tick Gym");
        assert_eq!(
            text[1],
            format!("Add \"Lab\" to School, due {}", day(keel_fs::today()))
        );
        assert_eq!(text[2], "Move \"Report\" in Work/School to School");
        assert_eq!(text[3], "Take 2 glasses from Water");
        assert!(text[4].contains("More than one"), "{}", text[4]);
        // A later change can't build on an earlier one: the task is not there yet.
        assert!(text[5].starts_with("No open task"), "{}", text[5]);
        assert_eq!(text[6], "Log 1 minutes for \"Notes\"");
        assert_eq!(text[7], "Start a session in School, counting up");
        assert_eq!(text[8], "No session is running.");
        let problems: Vec<bool> = plan.iter().map(|p| p.problem).collect();
        assert_eq!(
            problems,
            [false, false, false, false, true, true, false, false, true]
        );
        assert_eq!((plan[2].together.len(), plan[2].files.len()), (2, 5));
        assert!(!plan[7].undoable && plan[0].undoable);

        assert_eq!(before, (f.read("tasks.md"), f.read("tasks/School.md")));
        assert!(!f.dir.join("vault/daily").exists());
        assert!(f.keel.settings.lock().unwrap().current_bucket.is_none());
    }

    #[test]
    fn today_is_reported_and_a_newer_folder_can_only_be_read() {
        let f = Folder::new("today");
        fs::write(
            f.dir.join("vault/habits.config.md"),
            "---\nformat_version: 9\n---\n",
        )
        .unwrap();
        let answer = perform(&f.keel, Action::GetToday {}, None).unwrap();
        let data = answer.data.unwrap();
        assert_eq!(data["habits"][0], json!({ "name": "Gym", "done": false }));
        assert_eq!(data["tasks"].as_array().unwrap().len(), 3);
        assert_eq!(data["counters"][0]["count"], "0");
        assert_eq!(data["timer"]["running"], false);
        let error = f
            .run(json!({ "action": "add_task", "text": "x" }))
            .unwrap_err();
        assert!(error.contains("newer Narai"), "{error}");
    }
}
