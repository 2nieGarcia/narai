//! Getting the prompt box's reply: from Claude Code or OpenCode already installed here, or from
//! Anthropic's API with the user's key. Each is one request with a time and size limit that Cancel
//! really stops. What comes back is only text for `prompt::parse`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::prompt;

const LIMIT: Duration = Duration::from_secs(60);
const MAX_OUTPUT: u64 = 1 << 20;
const TICK: Duration = Duration::from_millis(50);
pub const CANCELLED: &str = "Cancelled.";
const TOO_LONG: &str = "That took more than a minute, so Narai stopped it. Try again.";
const TOO_MUCH: &str = "The answer was far too long, so Narai stopped it. Try again.";
/// The whole system prompt Claude Code is started with; the real one goes in on stdin.
const ROLE: &str = "You turn what a person typed into a list of changes and answer only with JSON.";

#[derive(Clone, Copy)]
pub enum Program {
    Claude,
    OpenCode,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Program::Claude => "Claude Code",
            Program::OpenCode => "OpenCode",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Program::Claude => "claude",
            Program::OpenCode => "opencode",
        }
    }

    /// Where npm's `.cmd` shim leads, beside the shim.
    fn npm_target(self) -> &'static str {
        match self {
            Program::Claude => "node_modules/@anthropic-ai/claude-code/bin/claude.exe",
            Program::OpenCode => "node_modules/@opencode/cli/bin/opencode.exe",
        }
    }

    /// The installed program, from PATH. Never from the current folder.
    pub fn find(self) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        let folders: Vec<_> = std::env::split_paths(&path).collect();
        self.find_in(&folders, cfg!(windows))
    }

    fn find_in(self, folders: &[PathBuf], windows: bool) -> Option<PathBuf> {
        let name = self.command();
        let names = if windows {
            vec![format!("{name}.exe"), format!("{name}.cmd")]
        } else {
            vec![name.to_string()]
        };
        folders
            .iter()
            .filter(|f| f.is_absolute())
            .find_map(|folder| {
                let found = names.iter().map(|n| folder.join(n)).find(|p| p.is_file())?;
                let target = folder.join(self.npm_target());
                let shim = found.extension().is_some_and(|e| e == "cmd");
                Some(if shim && target.is_file() {
                    target
                } else {
                    found
                })
            })
    }
}

/// The start of the program with every tool off. The arguments are fixed: nothing the user or the
/// vault wrote is ever one, since a `.cmd` goes through cmd.exe.
fn prepare(program: Program, exe: &Path, home: &Path) -> std::io::Result<Command> {
    // Empty folders of Narai's own, so no CLAUDE.md, AGENTS.md or project is picked up.
    let (work, config) = (home.join("work"), home.join("config"));
    std::fs::create_dir_all(&work)?;
    std::fs::create_dir_all(&config)?;
    let mut cmd = Command::new(exe);
    cmd.current_dir(&work);
    match program {
        Program::Claude => {
            cmd.args(["-p", "--output-format", "json", "--model", "haiku"])
                // No built-in tools, no tools at all, no MCP servers.
                .args(["--tools", "", "--disallowedTools=*", "--strict-mcp-config"])
                // No user or project settings, hooks, plugins or CLAUDE.md; nothing saved.
                .args(["--setting-sources", "", "--safe-mode"])
                .args(["--no-session-persistence", "--disable-slash-commands"])
                .args(["--no-chrome", "--system-prompt", ROLE]);
        }
        Program::OpenCode => {
            let deny = json!([{ "action": "*", "resource": "*", "effect": "deny" }]);
            let only = json!({
                "permissions": deny,
                "agents": { "narai": { "mode": "primary", "system": ROLE, "permissions": deny } },
            });
            // One set in the user's own terminal could turn a tool back on.
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().starts_with("OPENCODE_") {
                    cmd.env_remove(name);
                }
            }
            // --standalone: the background service would not see these variables.
            cmd.args(["run", "--standalone", "--archived", "--agent", "narai"])
                .env("OPENCODE_CONFIG_CONTENT", only.to_string())
                // An empty config folder: none of the user's MCP servers or plugins start.
                .env("XDG_CONFIG_HOME", &config)
                .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
                .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
                .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
                .env("OPENCODE_DISABLE_FREE_MODELS", "1")
                .env("NO_COLOR", "1")
                .env("PWD", &work);
        }
    }
    Ok(cmd)
}

/// Ask an installed program. The whole prompt goes in on stdin.
pub fn program(
    which: Program,
    home: &Path,
    system: &str,
    user: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let name = which.name();
    let exe = which.find().ok_or_else(|| {
        format!("{name} isn't on this PC. Install it, or choose another in Settings, Assistants.")
    })?;
    let failed = || format!("Narai couldn't start {name}.");
    let cmd = prepare(which, &exe, home).map_err(|_| failed())?;
    let out = run(cmd, format!("{system}\n\n{user}"), cancel, LIMIT).map_err(|e| match e {
        Stopped::NotStarted => failed(),
        other => other.sentence(),
    })?;
    match which {
        Program::Claude => claude_reply(&out),
        Program::OpenCode if out.code == Some(0) => Ok(text(&out.stdout)),
        Program::OpenCode => Err(error_exit(which, &text(&out.stderr), out.code)),
    }
}

/// Debug builds only: the program named by NARAI_TEST_PROVIDER stands in for a model.
#[cfg(debug_assertions)]
pub fn test_program(system: &str, user: &str, cancel: &AtomicBool) -> Result<String, String> {
    let exe = std::env::var_os("NARAI_TEST_PROVIDER").ok_or("NARAI_TEST_PROVIDER isn't set.")?;
    let out = run(
        Command::new(exe),
        format!("{system}\n\n{user}"),
        cancel,
        LIMIT,
    )
    .map_err(Stopped::sentence)?;
    if out.code != Some(0) {
        return Err("The test program failed.".into());
    }
    Ok(text(&out.stdout))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A failed exit as a sentence. What the program printed is only looked at, never shown.
fn error_exit(which: Program, said: &str, code: Option<i32>) -> String {
    let name = which.name();
    let said = said.to_lowercase();
    let signed_out = [
        "log in",
        "login",
        "logged in",
        "sign in",
        "api key",
        "authenticat",
        "401",
    ]
    .iter()
    .any(|w| said.contains(w));
    if signed_out {
        let how = match which {
            Program::Claude => "run claude and sign in",
            Program::OpenCode => "run opencode auth login",
        };
        return format!("{name} isn't signed in. Open a terminal and {how}.");
    }
    let code = code.map_or(String::new(), |c| format!(" (code {c})"));
    format!("{name} stopped with an error{code}. Run it once in a terminal to see why.")
}

/// `--output-format json` puts the reply in `result`, and an error there too.
fn claude_reply(out: &Output) -> Result<String, String> {
    let value: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let result = match value.as_array() {
        Some(all) => all.iter().rev().find(|v| v["type"] == "result"),
        None => Some(&value),
    };
    let said = result.and_then(|r| r["result"].as_str());
    match said {
        Some(said) if out.code == Some(0) && result.is_some_and(|r| r["is_error"] != true) => {
            Ok(said.to_string())
        }
        _ => {
            let all = format!("{} {}", said.unwrap_or_default(), text(&out.stderr));
            Err(error_exit(Program::Claude, &all, out.code))
        }
    }
}

struct Output {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

#[derive(Debug, PartialEq)]
enum Stopped {
    NotStarted,
    Cancelled,
    TimedOut,
    TooMuch,
}

impl Stopped {
    fn sentence(self) -> String {
        match self {
            Stopped::NotStarted => "Narai couldn't start the program.",
            Stopped::Cancelled => CANCELLED,
            Stopped::TimedOut => TOO_LONG,
            Stopped::TooMuch => TOO_MUCH,
        }
        .into()
    }
}

/// Read a pipe on its own thread: up to one byte past the limit, then drain so it never blocks.
fn reader(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (send, receive) = channel();
    if let Some(mut pipe) = pipe {
        spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut pipe).take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
            let _ = send.send(bytes);
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        });
    }
    receive
}

fn run(
    mut cmd: Command,
    input: String,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<Output, Stopped> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Stopped::NotStarted)?;
    // Held until we return: dropping it ends whatever the program started.
    #[cfg(windows)]
    let _job = Job::hold(&child);
    if let Some(mut stdin) = child.stdin.take() {
        // A program that stops reading early is judged by its exit, not by this.
        spawn(move || stdin.write_all(input.as_bytes()));
    }
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    let deadline = Instant::now() + limit;
    let mut stdout = None;
    let end = |child: &mut Child, why| {
        let _ = child.kill();
        let _ = child.wait();
        Err(why)
    };
    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            return end(&mut child, Stopped::Cancelled);
        }
        if Instant::now() >= deadline {
            return end(&mut child, Stopped::TimedOut);
        }
        stdout = stdout.or_else(|| out.try_recv().ok());
        if stdout.as_ref().is_some_and(|s| s.len() as u64 > MAX_OUTPUT) {
            return end(&mut child, Stopped::TooMuch);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => sleep(TICK),
            Err(_) => return end(&mut child, Stopped::NotStarted),
        }
    };
    // Something it started can still hold the pipes: wait briefly, not for ever.
    let wait = Duration::from_secs(2);
    let stdout = stdout
        .or_else(|| out.recv_timeout(wait).ok())
        .unwrap_or_default();
    if stdout.len() as u64 > MAX_OUTPUT {
        return Err(Stopped::TooMuch);
    }
    Ok(Output {
        code: status.code(),
        stdout,
        stderr: err.recv_timeout(wait).unwrap_or_default(),
    })
}

/// A Windows job that ends every process in it when closed.
#[cfg(windows)]
struct Job(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Job {
    fn hold(child: &Child) -> Option<Job> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        // SAFETY: no name or security attributes; the handle is owned by the returned Job.
        let job = Job(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) });
        if job.0.is_null() {
            return None;
        }
        // SAFETY: the struct is plain data, zero is valid, and its size is passed with it.
        let ok = unsafe {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            ) != 0
                && AssignProcessToJobObject(job.0, child.as_raw_handle()) != 0
        };
        ok.then_some(job)
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: a handle this struct alone owns.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

// ---- Anthropic's API ----

const API: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const MODEL: &str = "claude-haiku-5-5";
/// Thinking counts against it too.
const MAX_TOKENS: u32 = 8000;

fn api_body(system: &str, user: &str) -> String {
    json!({
        "model": MODEL,
        "max_tokens": MAX_TOKENS,
        "system": system,
        "messages": [{ "role": "user", "content": user }],
        "output_config": {
            "effort": "low",
            "format": { "type": "json_schema", "schema": prompt::schema() },
        },
    })
    .to_string()
}

fn api_text(body: &str) -> Result<String, String> {
    let reply: Value = serde_json::from_str(body).unwrap_or_default();
    match reply["stop_reason"].as_str() {
        Some("end_turn") => Ok((reply["content"].as_array().into_iter().flatten())
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect()),
        Some("refusal") => Err("Claude would not answer that.".into()),
        Some("max_tokens") => Err("The answer was cut off. Ask for fewer changes.".into()),
        _ => Err("Anthropic sent an answer Narai can't read. Try again.".into()),
    }
}

fn api_error(status: Option<u16>) -> String {
    match status {
        Some(401) => "Anthropic didn't accept the API key. Save it again in Settings, Assistants.",
        Some(402 | 403) => "This API key can't be used. Check your Anthropic account.",
        Some(429) => "Anthropic says too many requests. Wait a little and try again.",
        Some(500..) => "Anthropic is having trouble. Try again later.",
        Some(_) => "Anthropic refused the request. Check your Anthropic account.",
        None => "Narai can't reach Anthropic. Check your internet connection.",
    }
    .into()
}

/// One HTTPS request. Errors are built from the status alone, so none can carry the key.
fn post(key: &str, body: String) -> Result<String, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(LIMIT))
        .https_only(true)
        // A redirect would take the key somewhere else.
        .max_redirects(0)
        .build();
    let sent = ureq::Agent::new_with_config(config)
        .post(API)
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .send(body);
    let mut reply = sent.map_err(|e| match e {
        ureq::Error::StatusCode(status) => api_error(Some(status)),
        ureq::Error::Timeout(_) => TOO_LONG.into(),
        _ => api_error(None),
    })?;
    let body = (reply.body_mut().with_config())
        .limit(MAX_OUTPUT)
        .read_to_string()
        .map_err(|_| api_error(None))?;
    api_text(&body)
}

/// `post` on its own thread: after a cancel the reply is dropped when it arrives.
pub fn api(key: String, system: &str, user: &str, cancel: &AtomicBool) -> Result<String, String> {
    let body = api_body(system, user);
    let (send, receive) = channel();
    spawn(move || send.send(post(&key, body)));
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        match receive.recv_timeout(TICK) {
            Ok(reply) => return reply,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err(api_error(None)),
        }
    }
}

/// The API key, in the Windows Credential Manager and nowhere else.
pub mod key {
    /// The name the Anthropic key is stored under.
    pub const API_KEY: &str = "anthropic-api-key";

    /// An Anthropic key is about 100 characters, a Google token at most 512; this only keeps a wrong paste out.
    const MAX_KEY: usize = 512;

    fn checked(key: &str) -> Result<&str, String> {
        let key = key.trim();
        if key.is_empty() || key.len() > MAX_KEY || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("That doesn't look like an API key.".into());
        }
        Ok(key)
    }

    #[cfg(windows)]
    fn target(identifier: &str, name: &str) -> Vec<u16> {
        format!("{identifier}/{name}")
            .encode_utf16()
            .chain([0])
            .collect()
    }

    #[cfg(windows)]
    pub fn set(identifier: &str, name: &str, key: &str) -> Result<(), String> {
        use windows_sys::Win32::Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
        };
        let key = checked(key)?;
        let mut name = target(identifier, name);
        let mut blob = key.as_bytes().to_vec();
        // SAFETY: zero is valid for every field; the two pointers outlive the call.
        let ok = unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = name.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            // For this user on this PC: it does not roam to others.
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0)
        };
        if ok == 0 {
            return Err("Windows didn't save the key.".into());
        }
        Ok(())
    }

    #[cfg(windows)]
    pub fn get(identifier: &str, name: &str) -> Option<String> {
        use windows_sys::Win32::Security::Credentials::{
            CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
        };
        let name = target(identifier, name);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `name` ends in a zero; on success `found` is valid until CredFree, and the blob
        // is copied out before that.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
                return None;
            }
            let (at, len) = (
                (*found).CredentialBlob,
                (*found).CredentialBlobSize as usize,
            );
            let bytes = if at.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(at, len).to_vec()
            };
            CredFree(found.cast());
            String::from_utf8(bytes).ok().filter(|k| checked(k).is_ok())
        }
    }

    #[cfg(windows)]
    pub fn clear(identifier: &str, name: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
        use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
        let name = target(identifier, name);
        // SAFETY: `name` ends in a zero; the error is read right after the call.
        unsafe {
            if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
            {
                return Err("Windows didn't remove the key.".into());
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn set(_: &str, _: &str, key: &str) -> Result<(), String> {
        checked(key)?;
        Err("Narai can't keep an API key safely on Linux yet. Use Claude Code or OpenCode.".into())
    }

    #[cfg(not(windows))]
    pub fn get(_: &str, _: &str) -> Option<String> {
        None
    }

    #[cfg(not(windows))]
    pub fn clear(_: &str, _: &str) -> Result<(), String> {
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_key_is_one_plain_word() {
            assert_eq!(checked(" sk-ant-abc_1 \n"), Ok("sk-ant-abc_1"));
            let long = "a".repeat(MAX_KEY + 1);
            for bad in ["", "  ", "a b", "a\r\nx: y", "ké", long.as_str()] {
                assert!(checked(bad).is_err(), "{bad}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("narai-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn programs_are_started_with_every_tool_off_and_in_an_empty_folder() {
        let home = temp("prepare");
        let claude = prepare(Program::Claude, Path::new("claude"), &home).unwrap();
        let all = args(&claude).join("|");
        for part in [
            "-p",
            "--tools||",
            "--disallowedTools=*",
            "--strict-mcp-config",
            "--safe-mode",
        ] {
            assert!(all.contains(part), "{part}: {all}");
        }
        assert_eq!(claude.get_current_dir(), Some(home.join("work").as_path()));
        let open = prepare(Program::OpenCode, Path::new("opencode"), &home).unwrap();
        assert!(args(&open).contains(&"--standalone".to_string()));
        assert!(!args(&open).contains(&"--auto".to_string()));
        let config = open
            .get_envs()
            .find(|(k, _)| *k == "OPENCODE_CONFIG_CONTENT")
            .and_then(|(_, v)| v)
            .unwrap();
        let config: Value = serde_json::from_str(config.to_str().unwrap()).unwrap();
        assert_eq!(
            config["agents"]["narai"]["permissions"][0]["effect"],
            "deny"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_program_is_looked_for_in_whole_paths_only() {
        let dir = temp("find");
        std::fs::write(dir.join("opencode.cmd"), "").unwrap();
        let folders = [PathBuf::from("."), PathBuf::new(), dir.clone()];
        let find = |f: &[PathBuf]| Program::OpenCode.find_in(f, true);
        assert_eq!(find(&folders), Some(dir.join("opencode.cmd")));
        assert_eq!(find(&folders[..2]), None);
        let target = dir.join(Program::OpenCode.npm_target());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "").unwrap();
        assert_eq!(find(&folders), Some(target));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn claude_s_json_is_read_and_its_errors_become_sentences() {
        let out = |code, stdout: &str| Output {
            code: Some(code),
            stdout: stdout.into(),
            stderr: Vec::new(),
        };
        let good = r#"{"type":"result","is_error":false,"result":"{}"}"#;
        assert_eq!(claude_reply(&out(0, good)), Ok("{}".into()));
        assert_eq!(claude_reply(&out(0, &format!("[{good}]"))), Ok("{}".into()));
        let signed_out = r#"{"is_error":true,"result":"Not logged in · Please run /login"}"#;
        assert!(
            claude_reply(&out(1, signed_out))
                .unwrap_err()
                .contains("isn't signed in")
        );
        assert!(
            claude_reply(&out(2, "boom"))
                .unwrap_err()
                .contains("(code 2)")
        );
    }

    #[test]
    fn the_api_is_asked_for_the_schema_and_read_by_stop_reason() {
        let body: Value = serde_json::from_str(&api_body("s", "u")).unwrap();
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        let reply = json!({ "stop_reason": "end_turn", "content": [
            { "type": "thinking", "thinking": "" }, { "type": "text", "text": "{}" },
        ]});
        assert_eq!(api_text(&reply.to_string()), Ok("{}".into()));
        for stop in ["refusal", "max_tokens", "tool_use"] {
            let reply = json!({ "stop_reason": stop, "content": [] });
            assert!(api_text(&reply.to_string()).is_err(), "{stop}");
        }
        for status in [Some(401), Some(429), Some(529), None] {
            assert!(api_error(status).ends_with('.'));
        }
    }

    /// A program that reads nothing and runs for a long time.
    fn slow() -> Command {
        if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", "ping -n 30 127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        }
    }

    #[test]
    fn cancel_and_the_time_limit_stop_the_program() {
        let started = Instant::now();
        let no = AtomicBool::new(false);
        let late = run(slow(), "x".into(), &no, Duration::from_millis(200));
        assert_eq!(late.err(), Some(Stopped::TimedOut));
        let yes = AtomicBool::new(true);
        let cancelled = run(slow(), "x".into(), &yes, LIMIT);
        assert_eq!(cancelled.err(), Some(Stopped::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn the_prompt_goes_in_on_stdin() {
        let cmd = if cfg!(windows) {
            let mut c = Command::new("findstr");
            c.arg("gym");
            c
        } else {
            let mut c = Command::new("grep");
            c.arg("gym");
            c
        };
        let out = run(cmd, "gym done\n".into(), &AtomicBool::new(false), LIMIT)
            .ok()
            .unwrap();
        assert_eq!(out.code, Some(0));
        assert!(text(&out.stdout).contains("gym done"));
    }
}
