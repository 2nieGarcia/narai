//! The prompt box on the app's side: ask, show, apply what was shown, and one Undo for the list.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use keel_core::dates::NaiveDate;
use keel_fs::Kept;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::actions::{self, Action, Answer, Planned, TimerCommand};
use crate::ask::{self, Program};
use crate::assistants::Assistants;
use crate::{Keel, prompt};

const MAX_SENTENCE: usize = 2000;
const GONE: &str = "Those changes are gone. Ask again.";
pub const PROVIDERS: &[&str] = &[
    "off",
    "claude",
    "opencode",
    #[cfg(windows)]
    "api",
    #[cfg(debug_assertions)]
    "test",
];

#[derive(Default)]
pub struct Prompts {
    /// The cancel switch of the request under way. One at a time.
    asking: Mutex<Option<Arc<AtomicBool>>>,
    /// A list is being applied or taken back.
    applying: AtomicBool,
    /// What the box is showing. The window sends back only the id, so what runs is what was seen.
    pending: Mutex<Option<Pending>>,
    done: Mutex<Option<Done>>,
    last: AtomicU64,
}

struct Pending {
    id: u64,
    /// "Tick Gym" means this day.
    day: NaiveDate,
    actions: Vec<Action>,
    lines: Vec<(String, bool)>,
}

struct Done {
    id: u64,
    kept: Kept,
    /// Lines no Undo takes back.
    cant: Vec<String>,
}

#[derive(Serialize)]
pub struct Line {
    text: String,
    problem: bool,
    undoable: bool,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum View {
    List {
        id: u64,
        lines: Vec<Line>,
        /// A file changed since the list was shown, so this one has not run.
        changed: bool,
    },
    Question {
        question: String,
    },
    Done {
        id: u64,
        summary: String,
        notes: Vec<String>,
        undo: bool,
    },
    Cancelled,
}

fn keys(planned: &[Planned]) -> Vec<(String, bool)> {
    planned
        .iter()
        .map(|p| (p.text.clone(), p.problem))
        .collect()
}

fn list(state: &Prompts, actions: Vec<Action>, planned: &[Planned], changed: bool) -> View {
    let id = state.last.fetch_add(1, Ordering::SeqCst) + 1;
    *state.pending.lock().unwrap() = Some(Pending {
        id,
        day: keel_fs::today(),
        actions,
        lines: keys(planned),
    });
    let lines = planned
        .iter()
        .map(|p| Line {
            text: p.text.clone(),
            problem: p.problem,
            undoable: p.undoable,
        })
        .collect();
    View::List { id, lines, changed }
}

/// Send the sentence to the chosen provider.
fn reply(
    app: &AppHandle,
    provider: &str,
    system: &str,
    user: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let home = || {
        let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
        Ok::<PathBuf, String>(dir.join("prompt"))
    };
    match provider {
        "claude" => ask::program(Program::Claude, &home()?, system, user, cancel),
        "opencode" => ask::program(Program::OpenCode, &home()?, system, user, cancel),
        "api" => {
            let key = ask::key::get(&app.config().identifier, ask::key::API_KEY)
                .ok_or("Save your Anthropic API key in Settings, Assistants.")?;
            ask::api(key, system, user, cancel)
        }
        #[cfg(debug_assertions)]
        "test" => ask::test_program(system, user, cancel),
        _ => Err("Turn the prompt box on in Settings, Assistants.".into()),
    }
}

/// Everything from the sentence to what the box shows. `send` is the provider: system, then user.
fn understand(
    keel: &Keel,
    state: &Prompts,
    sentence: &str,
    earlier: &[(String, String)],
    cancel: &AtomicBool,
    send: impl FnOnce(&str, &str) -> Result<String, String>,
) -> Result<View, String> {
    let sentence = sentence.trim();
    if sentence.is_empty() {
        return Err("Type what changed first.".into());
    }
    let long = |s: &str| s.chars().count() > MAX_SENTENCE;
    if long(sentence) || earlier.iter().any(|(a, b)| long(a) || long(b)) || earlier.len() > 5 {
        return Err("That is too long. Say it shorter.".into());
    }
    let today = actions::get_today(keel)?.data.unwrap_or_default();
    let user = prompt::message(&today, keel_fs::today(), sentence, earlier);
    let answer = send(&prompt::instructions(), &user);
    if cancel.load(Ordering::SeqCst) {
        return Ok(View::Cancelled);
    }
    let read = prompt::parse(&answer?)?;
    if let Some(question) = read.question {
        return Ok(View::Question {
            question: actions::shown_plainly(&question),
        });
    }
    let planned = actions::plan(keel, &read.changes)?;
    Ok(list(state, read.changes, &planned, false))
}

#[tauri::command]
pub async fn prompt_ask(
    app: AppHandle,
    sentence: String,
    earlier: Vec<(String, String)>,
) -> Result<View, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<Prompts>();
        let mut asking = state.asking.lock().unwrap();
        if asking.is_some() {
            return Err("Narai is still working on the last one.".into());
        }
        *asking = Some(cancel.clone());
        *state.pending.lock().unwrap() = None;
    }
    let (handle, mine) = (app.clone(), cancel.clone());
    let view = tauri::async_runtime::spawn_blocking(move || {
        let keel = handle.state::<Keel>();
        let provider = keel.settings.lock().unwrap().prompt_provider.clone();
        let state = handle.state::<Prompts>();
        understand(&keel, &state, &sentence, &earlier, &mine, |system, user| {
            reply(&handle, &provider, system, user, &mine)
        })
    })
    .await;
    let state = app.state::<Prompts>();
    let mut asking = state.asking.lock().unwrap();
    if asking.as_ref().is_some_and(|a| Arc::ptr_eq(a, &cancel)) {
        *asking = None;
    }
    // Cancel can land after the list was stored.
    if cancel.load(Ordering::SeqCst) {
        return Ok(View::Cancelled);
    }
    view.map_err(|_| "Something went wrong. Try again.".to_string())?
}

#[tauri::command]
pub fn prompt_cancel(state: State<Prompts>) {
    if let Some(cancel) = state.asking.lock().unwrap().take() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// A request is out, or files are being changed: not the moment for new words.
#[cfg(windows)]
pub fn busy(app: &AppHandle) -> bool {
    let state = app.state::<Prompts>();
    state.applying.load(Ordering::SeqCst) || state.asking.lock().unwrap().is_some()
}

/// The box closed: stop what is under way and forget the list. Undo of an applied list stays.
pub fn closed(app: &AppHandle) {
    let state = app.state::<Prompts>();
    prompt_cancel(state.clone());
    *state.pending.lock().unwrap() = None;
}

struct Applied {
    done: Vec<String>,
    failed: Option<String>,
    kept: Kept,
    cant: Vec<String>,
}

/// Do one line of the list, if it still means what was shown: an earlier line can have renamed or
/// ticked its task, and then the name may fit another one.
fn run_line(
    keel: &Keel,
    action: Action,
    line: &Planned,
    run: &mut impl FnMut(Action) -> Result<Answer, String>,
) -> Result<(), String> {
    let now = actions::plan(keel, std::slice::from_ref(&action))?;
    match now.first() {
        Some(p) if p.problem => Err(p.text.clone()),
        Some(p) if p.text == line.text => run(action).map(|_| ()),
        _ => Err(format!(
            "An earlier change in the list changed what this would do: {}",
            line.text
        )),
    }
}

/// Run a planned list in order, stopping at the first failure.
fn apply_list(
    keel: &Keel,
    actions: Vec<Action>,
    planned: &[Planned],
    mut run: impl FnMut(Action) -> Result<Answer, String>,
) -> Applied {
    let mut out = Applied {
        done: Vec::new(),
        failed: None,
        kept: Kept::default(),
        cant: Vec::new(),
    };
    // Stopping the timer writes today's note and can't be undone, so it goes before the files are
    // kept: restoring the note must not remove the session.
    let (stops, rest): (Vec<_>, Vec<_>) = actions.into_iter().zip(planned).partition(|(a, _)| {
        matches!(
            a,
            Action::ControlTimer {
                command: TimerCommand::Stop
            }
        )
    });
    let mut one = |action: Action, line: &Planned, out: &mut Applied| match run_line(
        keel, action, line, &mut run,
    ) {
        Ok(()) => {
            out.done.push(line.text.clone());
            if !line.undoable {
                out.cant.push(line.text.clone());
            }
            true
        }
        Err(e) => {
            out.failed = Some(e);
            false
        }
    };
    for (action, line) in stops {
        if !one(action, line, &mut out) {
            return out;
        }
    }
    let files: Vec<PathBuf> = rest.iter().flat_map(|(_, p)| p.files.clone()).collect();
    let mut kept = match keel_fs::keep(&files) {
        Ok(kept) => kept,
        Err(e) => {
            out.failed = Some(e.to_string());
            return out;
        }
    };
    for (_, line) in &rest {
        if !line.together.is_empty() {
            kept.together(&line.together);
        }
    }
    for (action, line) in rest {
        if !kept.step(|| one(action, line, &mut out)) {
            break;
        }
    }
    out.kept = kept.finish();
    out
}

fn changes(n: usize) -> String {
    format!("{n} {}", if n == 1 { "change" } else { "changes" })
}

fn finish(state: &Prompts, id: u64, total: usize, applied: Applied) -> View {
    let Applied {
        done,
        failed,
        kept,
        cant,
    } = applied;
    let undo = !kept.is_empty();
    let mut notes = Vec::new();
    let summary = match failed {
        None => format!("{} made.", changes(done.len())),
        Some(error) => {
            notes.extend(done.iter().map(|d| format!("Done: {d}")));
            format!(
                "{} of {} made. Then it stopped: {error}",
                done.len(),
                changes(total)
            )
        }
    };
    notes.extend(cant.iter().map(|c| format!("Undo can't take back: {c}")));
    *state.done.lock().unwrap() = undo.then_some(Done { id, kept, cant });
    View::Done {
        id,
        summary,
        notes,
        undo,
    }
}

/// Plan again, and run only if every line still reads as it was shown.
fn apply(
    keel: &Keel,
    state: &Prompts,
    id: u64,
    run: impl FnMut(Action) -> Result<Answer, String>,
) -> Result<View, String> {
    let pending = {
        let mut slot = state.pending.lock().unwrap();
        slot.take_if(|p| p.id == id).ok_or(GONE)?
    };
    let planned = actions::plan(keel, &pending.actions)?;
    let changed = keys(&planned) != pending.lines || pending.day != keel_fs::today();
    if changed || planned.iter().any(|p| p.problem) {
        return Ok(list(state, pending.actions, &planned, changed));
    }
    let total = planned.len();
    let applied = apply_list(keel, pending.actions, &planned, run);
    Ok(finish(state, id, total, applied))
}

/// A toast with Undo in the main window, when it is on screen.
fn tell(app: &AppHandle, id: u64, summary: &str, undo: bool) {
    let seen = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    if seen {
        let told = serde_json::json!({ "id": id, "title": summary, "undo": undo });
        let _ = app.emit_to("main", "prompt-did", told);
    }
}

#[tauri::command]
pub async fn prompt_apply(app: AppHandle, id: u64) -> Result<View, String> {
    let handle = app.clone();
    let view = tauri::async_runtime::spawn_blocking(move || {
        let assistants = handle.state::<Assistants>();
        let _one = assistants.turn();
        let keel = handle.state::<Keel>();
        let state = handle.state::<Prompts>();
        state.applying.store(true, Ordering::SeqCst);
        let view = apply(&keel, &state, id, |a| actions::run(&handle, a));
        state.applying.store(false, Ordering::SeqCst);
        view
    })
    .await
    .map_err(|_| "Something went wrong. Check your list before trying again.".to_string())??;
    if let View::Done {
        id, summary, undo, ..
    } = &view
    {
        tell(&app, *id, summary, *undo);
        let _ = app.emit("focus-changed", ());
    }
    Ok(view)
}

/// Put back what the list changed. Works once.
fn take_back(state: &Prompts, id: u64) -> Result<String, String> {
    let done = state.done.lock().unwrap().take_if(|d| d.id == id);
    let done = done.ok_or("There is nothing left to undo.")?;
    let left = done.kept.restore();
    let mut said = if left.is_empty() {
        "Changes undone.".to_string()
    } else {
        let names: Vec<_> = (left.iter())
            .filter_map(|p| p.file_name())
            .map(|n| n.to_string_lossy())
            .collect();
        format!(
            "Undo left {} as it is, because it changed since.",
            names.join(", ")
        )
    };
    if !done.cant.is_empty() {
        said += &format!(" Undo can't take back: {}.", done.cant.join(", "));
    }
    Ok(said)
}

#[tauri::command]
pub async fn prompt_undo(app: AppHandle, id: u64) -> Result<String, String> {
    let handle = app.clone();
    let said = tauri::async_runtime::spawn_blocking(move || {
        let assistants = handle.state::<Assistants>();
        let _one = assistants.turn();
        let state = handle.state::<Prompts>();
        state.applying.store(true, Ordering::SeqCst);
        let said = take_back(&state, id);
        state.applying.store(false, Ordering::SeqCst);
        said
    })
    .await
    .map_err(|_| "Something went wrong. Check your list.".to_string())??;
    let _ = app.emit("focus-changed", ());
    Ok(said)
}

#[derive(Serialize)]
pub struct Providers {
    claude: bool,
    opencode: bool,
    /// The API key choice exists (Windows).
    api: bool,
    key: bool,
    test: bool,
}

#[tauri::command]
pub async fn prompt_providers(app: AppHandle) -> Providers {
    Providers {
        claude: Program::Claude.find().is_some(),
        opencode: Program::OpenCode.find().is_some(),
        api: cfg!(windows),
        key: ask::key::get(&app.config().identifier, ask::key::API_KEY).is_some(),
        test: cfg!(debug_assertions),
    }
}

#[tauri::command]
pub fn set_api_key(app: AppHandle, key: String) -> Result<(), String> {
    ask::key::set(&app.config().identifier, ask::key::API_KEY, &key)
}

#[tauri::command]
pub fn clear_api_key(app: AppHandle) -> Result<(), String> {
    ask::key::clear(&app.config().identifier, ask::key::API_KEY)
}

#[tauri::command]
pub fn has_api_key(app: AppHandle) -> bool {
    ask::key::get(&app.config().identifier, ask::key::API_KEY).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Folder {
        keel: Keel,
        dir: PathBuf,
    }

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir =
                std::env::temp_dir().join(format!("narai-prompting-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let file = |path: &str, text: &str| {
                let path = dir.join("vault").join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            };
            file("habits/gym.md", "---\ntype: habit\nname: Gym\n---\n");
            file("tasks.md", "# Tasks\r\n- [ ] Essay");
            let keel = Keel::load(dir.join("settings.json"));
            keel.set_vault(dir.join("vault")).unwrap();
            Folder { keel, dir }
        }

        fn ask(&self, state: &Prompts, reply: &str) -> View {
            let no = AtomicBool::new(false);
            understand(&self.keel, state, "gym done", &[], &no, |system, user| {
                assert!(system.contains("add_task") && user.contains("Essay"));
                Ok(reply.to_string())
            })
            .unwrap()
        }

        fn run(&self, state: &Prompts, id: u64) -> View {
            // As `actions::run` does for these, without the app.
            apply(&self.keel, state, id, |a| {
                actions::perform_for_tests(&self.keel, a)
            })
            .unwrap()
        }

        fn tasks(&self) -> String {
            fs::read_to_string(self.dir.join("vault/tasks.md")).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    const TWO: &str = r#"{"changes":[{"action":"set_habit_done","habit":"gym","done":true},
        {"action":"set_task_done","task":"essay","done":true}],"question":null}"#;

    #[test]
    fn nothing_is_written_until_applied_and_one_undo_takes_it_all_back() {
        let f = Folder::new("apply");
        let state = Prompts::default();
        let View::List { id, lines, .. } = f.ask(&state, TWO) else {
            panic!("no list");
        };
        assert_eq!(lines.len(), 2);
        assert_eq!(f.tasks(), "# Tasks\r\n- [ ] Essay");
        assert!(!f.dir.join("vault/daily").exists());

        let View::Done { summary, undo, .. } = f.run(&state, id) else {
            panic!("not done");
        };
        assert_eq!((summary.as_str(), undo), ("2 changes made.", true));
        assert!(f.tasks().contains("- [x] Essay"));

        assert_eq!(take_back(&state, id).unwrap(), "Changes undone.");
        assert_eq!(f.tasks(), "# Tasks\r\n- [ ] Essay");
        let daily = f.dir.join(format!("vault/daily/{}.md", keel_fs::today()));
        assert!(!daily.exists());
        assert!(take_back(&state, id).is_err());
        assert!(apply(&f.keel, &state, id, |_| panic!("ran twice")).is_err());
    }

    #[test]
    fn a_list_that_reads_differently_is_shown_again_instead_of_run() {
        let f = Folder::new("changed");
        let state = Prompts::default();
        let View::List { id, .. } = f.ask(&state, TWO) else {
            panic!("no list");
        };
        fs::write(f.dir.join("vault/tasks.md"), "# Tasks\n- [ ] Essay two\n").unwrap();
        let View::List {
            id: next,
            changed,
            lines,
        } = apply(&f.keel, &state, id, |_| panic!("must not run")).unwrap()
        else {
            panic!("ran");
        };
        assert!(changed && next != id);
        assert!(lines[1].text.contains("Essay two"));
        // A problem keeps it from running even when nothing changed.
        let gone = r#"{"changes":[{"action":"set_habit_done","habit":"swim","done":true}]}"#;
        let View::List { id, lines, .. } = f.ask(&state, gone) else {
            panic!("no list");
        };
        assert!(lines[0].problem);
        let again = apply(&f.keel, &state, id, |_| panic!("must not run")).unwrap();
        assert!(matches!(again, View::List { .. }));
    }

    #[test]
    fn a_failure_midway_says_what_was_done_and_keeps_undo_for_it() {
        let f = Folder::new("midway");
        let state = Prompts::default();
        let View::List { id, .. } = f.ask(&state, TWO) else {
            panic!("no list");
        };
        let mut calls = 0;
        let view = apply(&f.keel, &state, id, |a| {
            calls += 1;
            if calls > 1 {
                return Err("Disk full.".into());
            }
            actions::perform_for_tests(&f.keel, a)
        })
        .unwrap();
        let View::Done {
            summary,
            notes,
            undo,
            ..
        } = view
        else {
            panic!("not done");
        };
        assert_eq!(summary, "1 of 2 changes made. Then it stopped: Disk full.");
        assert_eq!(notes, ["Done: Tick Gym"]);
        assert!(undo);
        take_back(&state, id).unwrap();
        assert!(
            !f.dir
                .join("vault/daily")
                .join(format!("{}.md", keel_fs::today()))
                .exists()
        );
    }

    #[test]
    fn a_question_or_a_cancel_leaves_nothing_to_apply() {
        let f = Folder::new("question");
        let state = Prompts::default();
        let asked = f.ask(&state, r#"{"changes":[],"question":"Which essay?"}"#);
        assert!(matches!(asked, View::Question { .. }));
        let yes = AtomicBool::new(true);
        let view = understand(&f.keel, &state, "x", &[], &yes, |_, _| Ok(TWO.into())).unwrap();
        assert!(matches!(view, View::Cancelled));
        assert!(state.pending.lock().unwrap().is_none());
    }

    #[test]
    fn a_later_line_never_lands_on_another_task() {
        let f = Folder::new("other");
        fs::write(
            f.dir.join("vault/tasks.md"),
            "- [ ] Essay\n- [ ] Essay draft\n",
        )
        .unwrap();
        let state = Prompts::default();
        let reply = r#"{"changes":[{"action":"set_task_done","task":"essay","done":true},
            {"action":"add_steps","task":"essay","steps":["Outline"]}]}"#;
        let View::List { id, .. } = f.ask(&state, reply) else {
            panic!("no list");
        };
        let View::Done { summary, undo, .. } = f.run(&state, id) else {
            panic!("not done");
        };
        assert!(summary.starts_with("1 of 2 changes made."), "{summary}");
        assert!(undo);
        assert_eq!(f.tasks().matches("Outline").count(), 0);
        assert!(f.tasks().contains("- [ ] Essay draft"));
    }

    #[test]
    fn a_list_from_yesterday_is_shown_again() {
        let f = Folder::new("yesterday");
        let state = Prompts::default();
        let View::List { id, .. } = f.ask(&state, TWO) else {
            panic!("no list");
        };
        let day = keel_fs::today().pred_opt().unwrap();
        state.pending.lock().unwrap().as_mut().unwrap().day = day;
        let view = apply(&f.keel, &state, id, |_| panic!("must not run")).unwrap();
        assert!(matches!(view, View::List { changed: true, .. }));
    }
}
