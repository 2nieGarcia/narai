//! "Let assistants change Narai", and both ends of it: `narai --mcp`, which an assistant starts and
//! which only passes lines on, and the running app, which does the work.

use std::io::{Write, stdin, stdout};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

use crate::actions::{self, Action, Answer};
use crate::{Keel, bridge, mcp, read_settings};

const OFF: &str = "Assistants are off in Narai. Turn them on in Settings, Assistants.";
const NOT_RUNNING: &str = "Narai isn't running. Open it and try again.";
const LOST: &str = "Narai closed before it answered. Check get_today before trying again.";
/// At most one system notification in this long.
const QUIET: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Assistants {
    listener: Mutex<Option<bridge::Listener>>,
    failed: Mutex<Option<String>>,
    /// One call at a time: two assistants must not interleave their edits.
    busy: Mutex<()>,
    notified: Mutex<Option<Instant>>,
}

/// Where Tauri keeps this app's config folder, worked out without starting the app.
fn config_dir(identifier: &str) -> Option<PathBuf> {
    let set = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        set("APPDATA").or_else(|| Some(set("USERPROFILE")?.join("AppData").join("Roaming")))
    } else {
        set("XDG_CONFIG_HOME").or_else(|| Some(set("HOME")?.join(".config")))
    };
    Some(base?.join(identifier))
}

/// Read only: the running app is the one that writes this file.
fn switched_on(config: &Path) -> bool {
    std::fs::read(config.join("settings.json"))
        .is_ok_and(|bytes| read_settings(&bytes).0.assistants)
}

/// The answer to one line: the app's when it can be had, otherwise one that says why not.
fn relay(line: &str, on: bool, addresses: &[PathBuf]) -> Option<String> {
    let forward = || {
        if !on {
            return Err(OFF);
        }
        let app = addresses
            .iter()
            .find_map(|a| bridge::connect(a).ok())
            .ok_or(NOT_RUNNING)?;
        bridge::ask(&app, line).map_err(|_| LOST)
    };
    match forward() {
        Ok(reply) => Some(reply).filter(|r| !r.is_empty()),
        // Starting up and listing the tools work without the app; only a call reports `why`.
        Err(why) => mcp::answer(line, &mut |_, _| Err(why.into())),
    }
}

/// `narai --mcp`: until stdin closes. Nothing but answers goes to stdout.
pub fn stdio(identifier: &str) {
    let Some(config) = config_dir(identifier) else {
        return;
    };
    let addresses = bridge::addresses(identifier, &config).unwrap_or_default();
    let (mut from, mut to) = (stdin().lock(), stdout().lock());
    while let Some(line) = bridge::read_line(&mut from, bridge::LIMIT) {
        if let Some(reply) = relay(&line, switched_on(&config), &addresses)
            && writeln!(to, "{reply}").and_then(|()| to.flush()).is_err()
        {
            break;
        }
    }
}

impl Assistants {
    /// Held while an assistant or the prompt box changes things, so the two never interleave.
    pub fn turn(&self) -> MutexGuard<'_, ()> {
        // A panic in one call must not stop the next.
        self.busy.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn listen(app: &AppHandle) -> std::io::Result<bridge::Listener> {
    let config = app.path().app_config_dir().map_err(std::io::Error::other)?;
    let addresses = bridge::addresses(&app.config().identifier, &config)?;
    let app = app.clone();
    bridge::start(
        &addresses[0],
        Arc::new(move |line| mcp::answer(line, &mut |_, arguments| call(&app, arguments))),
    )
}

/// Start or stop listening, as the setting says.
pub fn apply(app: &AppHandle) {
    let on = app.state::<Keel>().settings.lock().unwrap().assistants;
    let state = app.state::<Assistants>();
    let mut listener = state.listener.lock().unwrap();
    let mut failed = state.failed.lock().unwrap();
    *failed = None;
    if !on {
        *listener = None;
    } else if listener.is_none() {
        match listen(app) {
            Ok(started) => *listener = Some(started),
            Err(e) => {
                *failed = Some(format!(
                    "Narai can't listen for assistants. Another program may be using its place. \
                     Turn this off and on to try again. ({e})"
                ));
            }
        }
    }
}

fn call(app: &AppHandle, arguments: Value) -> Result<Answer, String> {
    let state = app.state::<Assistants>();
    let _one = state.turn();
    // Checked on every call: a connection can outlive the switch.
    if !app.state::<Keel>().settings.lock().unwrap().assistants {
        return Err(OFF.into());
    }
    let action = mcp::action(arguments)?;
    let reads = matches!(action, Action::GetToday {});
    let answer = actions::run(app, action).map_err(|e| without_paths(&app.state::<Keel>(), e))?;
    if !reads {
        tell(app, &answer.text);
    }
    Ok(answer)
}

/// An error without the user's folders in it: they can hold a name, and this goes to a provider.
fn without_paths(keel: &Keel, error: String) -> String {
    let links = keel.links().into_iter().map(|l| l.folder);
    keel.vault().into_iter().chain(links).fold(error, |e, dir| {
        e.replace(&dir.display().to_string(), "the folder")
    })
}

/// Say what changed: a toast in the main window, or a notification when that is out of sight.
fn tell(app: &AppHandle, text: &str) {
    let _ = app.emit_to("main", "assistant-did", json!({ "text": text }));
    let seen = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    if seen {
        return;
    }
    let state = app.state::<Assistants>();
    let mut notified = state.notified.lock().unwrap();
    if notified.is_none_or(|at| at.elapsed() >= QUIET) {
        let _ = app
            .notification()
            .builder()
            .title("Assistant")
            .body(text)
            .show();
        *notified = Some(Instant::now());
    }
}

#[derive(Serialize)]
pub struct Setup {
    claude: String,
    opencode: String,
    error: Option<String>,
}

/// The command and the config block to paste for this program. `windows` picks the quoting.
fn setup(exe: &str, windows: bool) -> (String, String) {
    // A Windows path cannot hold a double quote; a Unix path can hold anything.
    let quoted = if windows {
        format!("\"{exe}\"")
    } else {
        format!("'{}'", exe.replace('\'', r"'\''"))
    };
    let opencode = json!({
        "mcp": { "servers": { "narai": { "type": "local", "command": [exe, "--mcp"] } } }
    });
    (
        format!("claude mcp add --scope user narai -- {quoted} --mcp"),
        format!("{opencode:#}"),
    )
}

#[tauri::command]
pub fn assistant_setup(state: State<Assistants>) -> Setup {
    // An AppImage runs from a folder that changes each time; APPIMAGE is the file itself.
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| "narai".into());
    let (claude, opencode) = setup(&exe.to_string_lossy(), cfg!(windows));
    Setup {
        claude,
        opencode,
        error: state.failed.lock().unwrap().clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_line() -> String {
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "get_today" } })
            .to_string()
    }

    fn said(on: bool, addresses: &[PathBuf]) -> Value {
        let reply = relay(&call_line(), on, addresses).unwrap();
        serde_json::from_str::<Value>(&reply).unwrap()["result"].clone()
    }

    #[test]
    fn says_which_thing_is_wrong() {
        assert_eq!(said(false, &[])["content"][0]["text"], OFF);
        assert_eq!(said(true, &[])["content"][0]["text"], NOT_RUNNING);
        assert_eq!(said(true, &[])["isError"], true);
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        assert!(relay(list, false, &[]).unwrap().contains("add_task"));
    }

    #[test]
    fn passes_lines_to_the_app() {
        let name = format!("narai-test-relay-{}", std::process::id());
        let at = bridge::addresses(&name, &std::env::temp_dir().join(&name)).unwrap();
        let _app = bridge::start(
            &at[0],
            Arc::new(|line| (line != "quiet").then(|| "from the app".to_string())),
        )
        .unwrap();
        assert_eq!(relay("x", true, &at).as_deref(), Some("from the app"));
        assert_eq!(relay("quiet", true, &at), None);
    }

    #[test]
    fn the_copied_text_is_quoted() {
        let exe = r"C:\Users\A B\Narai\narai.exe";
        let (claude, opencode) = setup(exe, true);
        assert_eq!(
            claude,
            format!("claude mcp add --scope user narai -- \"{exe}\" --mcp")
        );
        let opencode: Value = serde_json::from_str(&opencode).unwrap();
        assert_eq!(opencode["mcp"]["servers"]["narai"]["command"][0], exe);
        let (claude, _) = setup("/opt/it's/narai", false);
        assert!(
            claude.ends_with(r"-- '/opt/it'\''s/narai' --mcp"),
            "{claude}"
        );
    }

    #[test]
    fn errors_leave_the_folders_out() {
        let dir = std::env::temp_dir().join(format!("narai-test-paths-{}", std::process::id()));
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(dir.join("vault")).unwrap();
        let error = format!("{} is locked", dir.join("vault").join("tasks.md").display());
        let said = without_paths(&keel, error);
        assert!(
            said.starts_with("the folder") && said.ends_with("tasks.md is locked"),
            "{said}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn off_until_the_file_says_on() {
        let dir = std::env::temp_dir().join(format!("narai-test-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!switched_on(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{}").unwrap();
        assert!(!switched_on(&dir));
        std::fs::write(dir.join("settings.json"), r#"{"assistants":true}"#).unwrap();
        assert!(switched_on(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
