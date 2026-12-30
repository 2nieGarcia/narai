//! Getting the prompt box's reply: from Claude Code or OpenCode already installed here, or from
//! Anthropic's API with the user's key. Each is one request with a time and size limit that Cancel
//! really stops. What comes back is only text for `prompt::parse`.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread::{sleep, spawn};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{
    Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout,
    RustlsConnector, Transport,
};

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
    let input = format!("{system}\n\n{user}").into_bytes();
    let out = run(cmd, input, cancel, LIMIT).map_err(|e| match e {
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
        format!("{system}\n\n{user}").into_bytes(),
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
    if said.contains("key has expired") {
        return format!("The API key {name} uses has expired. Put a new one in {name}.");
    }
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

pub(crate) struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    stderr: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Stopped {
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

pub(crate) fn run(
    mut cmd: Command,
    input: Vec<u8>,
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
        spawn(move || stdin.write_all(&input));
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
        "stream": true,
        "system": system,
        "messages": [{ "role": "user", "content": user }],
        "output_config": {
            "effort": "low",
            "format": { "type": "json_schema", "schema": prompt::schema() },
        },
    })
    .to_string()
}

/// The reply in a stream of server-sent events. Nothing counts until the stream has said it is
/// complete and why, so a cut connection is never half an answer.
fn stream_reply(
    lines: impl Iterator<Item = io::Result<String>>,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    let unreadable = || "Anthropic sent an answer Narai can't read. Try again.".to_string();
    let (mut text, mut stop) = (String::new(), None);
    for line in lines {
        if cancelled.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        let line = line.map_err(|e| lost(e.into()))?;
        // Each event's data repeats its name as `type`, so the `event:` lines say nothing more.
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let event: Value = serde_json::from_str(data).map_err(|_| unreadable())?;
        match event["type"].as_str() {
            Some("content_block_delta") if event["delta"]["type"] == "text_delta" => {
                text.push_str(event["delta"]["text"].as_str().ok_or_else(unreadable)?);
                if text.len() as u64 > MAX_OUTPUT {
                    return Err(TOO_MUCH.into());
                }
            }
            Some("message_delta") => {
                stop = event["delta"]["stop_reason"].as_str().map(str::to_string);
            }
            Some("message_stop") => {
                return match stop.as_deref() {
                    Some("end_turn") => Ok(text),
                    Some("refusal") => Err("Claude would not answer that.".into()),
                    Some("max_tokens") => {
                        Err("The answer was cut off. Ask for fewer changes.".into())
                    }
                    _ => Err(unreadable()),
                };
            }
            Some("error") => {
                return Err(api_error(Some(match event["error"]["type"].as_str() {
                    Some("authentication_error") => 401,
                    Some("billing_error" | "permission_error") => 403,
                    Some("rate_limit_error") => 429,
                    Some("api_error" | "overloaded_error" | "timeout_error") => 500,
                    _ => 400,
                })));
            }
            _ => {}
        }
    }
    Err(api_error(None))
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

/// Opens the TCP connection. ureq's own connector and transport give no way to stop a request, and
/// their time limits cover a whole step, not one read that could be tried again. Ours look at
/// `cancelled` while they wait.
#[derive(Debug)]
struct Dial(Arc<AtomicBool>);

impl<In: Transport> Connector<In> for Dial {
    type Out = Either<In, Socket>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        if let Some(transport) = chained {
            return Ok(Some(Either::A(transport)));
        }
        let wait = details.timeout.not_zero().map_or(LIMIT, |t| *t);
        let mut failed = io::Error::from(io::ErrorKind::AddrNotAvailable);
        for addr in details.addrs.iter() {
            match TcpStream::connect_timeout(addr, wait) {
                Ok(stream) => {
                    stream.set_nodelay(details.config.no_delay())?;
                    let buffers = LazyBuffers::new(
                        details.config.input_buffer_size(),
                        details.config.output_buffer_size(),
                    );
                    return Ok(Some(Either::B(Socket {
                        stream,
                        buffers,
                        cancelled: self.0.clone(),
                    })));
                }
                Err(e) => failed = e,
            }
        }
        Err(failed.into())
    }
}

/// ureq's TCP transport over our own socket, which is never used twice.
#[derive(Debug)]
struct Socket {
    stream: TcpStream,
    buffers: LazyBuffers,
    cancelled: Arc<AtomicBool>,
}

impl Socket {
    /// Not `Interrupted`, which readers try again.
    fn check(&self) -> Result<(), ureq::Error> {
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(io::Error::from(io::ErrorKind::ConnectionAborted).into());
        }
        Ok(())
    }
}

impl Transport for Socket {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.check()?;
        self.stream.set_nonblocking(false)?;
        self.stream
            .set_write_timeout(timeout.not_zero().map(|t| *t))?;
        let output = &self.buffers.output()[..amount];
        self.stream.write_all(output).map_err(|e| match e.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
                ureq::Error::Timeout(timeout.reason)
            }
            _ => e.into(),
        })
    }

    /// Looks for data every tick: a blocked read cannot be woken on Windows, and one that hit a
    /// socket time limit there cannot safely be tried again.
    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let deadline = timeout
            .not_zero()
            .and_then(|t| Instant::now().checked_add(*t));
        self.stream.set_nonblocking(true)?;
        loop {
            self.check()?;
            let input = self.buffers.input_append_buf();
            match self.stream.read(input) {
                Ok(amount) => {
                    self.buffers.input_appended(amount);
                    return Ok(amount > 0);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return Err(ureq::Error::Timeout(timeout.reason));
            }
            sleep(TICK);
        }
    }

    fn is_open(&mut self) -> bool {
        false
    }
}

/// What stopped a request part way.
fn lost(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(status) => api_error(Some(status)),
        ureq::Error::Timeout(_) => TOO_LONG.into(),
        ureq::Error::BodyExceedsLimit(_) => TOO_MUCH.into(),
        _ => api_error(None),
    }
}

/// An agent whose waiting stops when `cancelled` is set.
pub(crate) fn agent(config: ureq::config::Config, cancelled: &Arc<AtomicBool>) -> ureq::Agent {
    let connector =
        ().chain(ConnectProxyConnector::default())
            .chain(Dial(cancelled.clone()))
            .chain(RustlsConnector::default());
    ureq::Agent::with_parts(config, connector, DefaultResolver::default())
}

/// One HTTPS request. Errors are built from the status alone, so none can carry the key.
fn post(url: &str, key: &str, body: String, cancelled: &Arc<AtomicBool>) -> Result<String, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(LIMIT))
        // Off only for the test's server on this PC.
        .https_only(cfg!(not(test)))
        // A redirect would take the key somewhere else.
        .max_redirects(0)
        .build();
    let mut reply = agent(config, cancelled)
        .post(url)
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .header("content-type", "application/json")
        .send(body)
        .map_err(lost)?;
    // A stream repeats the event's wrapping around every few letters of the answer.
    let body = reply.body_mut().with_config().limit(8 * MAX_OUTPUT);
    stream_reply(BufReader::new(body.reader()).lines(), cancelled)
}

/// `post` on its own thread; a cancel closes its connection, which ends it.
pub fn api(key: String, system: &str, user: &str, cancel: &AtomicBool) -> Result<String, String> {
    let body = api_body(system, user);
    let (send, receive) = channel();
    // Its own flag: the thread outlives this call by up to a tick.
    let stop = Arc::new(AtomicBool::new(false));
    let theirs = stop.clone();
    spawn(move || send.send(post(API, &key, body, &theirs)));
    loop {
        if cancel.load(Ordering::SeqCst) {
            stop.store(true, Ordering::SeqCst);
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
        let expired = "Error: This API key has expired. Signing in again will not renew this key.";
        let told = error_exit(Program::OpenCode, expired, Some(1));
        assert!(told.contains("expired") && !told.contains("sign"), "{told}");
    }

    fn events(all: &[Value]) -> Result<String, String> {
        let lines = all.iter().flat_map(|e| {
            [
                format!("event: {}", e["type"]),
                format!("data: {e}"),
                "".into(),
            ]
        });
        stream_reply(lines.map(Ok), &AtomicBool::new(false))
    }

    fn delta(kind: &str, text: &str) -> Value {
        json!({ "type": "content_block_delta", "index": 0, "delta": { "type": kind, "text": text } })
    }

    fn ending(stop: &str) -> [Value; 2] {
        [
            json!({ "type": "message_delta", "delta": { "stop_reason": stop } }),
            json!({ "type": "message_stop" }),
        ]
    }

    #[test]
    fn the_api_is_asked_to_stream_the_schema() {
        let body: Value = serde_json::from_str(&api_body("s", "u")).unwrap();
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["stream"], true);
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        for status in [Some(401), Some(429), Some(529), None] {
            assert!(api_error(status).ends_with('.'));
        }
    }

    #[test]
    fn a_stream_is_read_to_its_end_and_by_stop_reason() {
        let answer = |stop| {
            let mut all = vec![
                json!({ "type": "message_start", "message": { "content": [] } }),
                delta("thinking_delta", "hm"),
                delta("text_delta", "{\"a\""),
                json!({ "type": "ping" }),
                json!({ "type": "something_new", "delta": { "text": "no" } }),
                delta("text_delta", ":1}"),
            ];
            all.extend(ending(stop));
            events(&all)
        };
        assert_eq!(answer("end_turn"), Ok("{\"a\":1}".into()));
        assert_eq!(
            answer("refusal"),
            Err("Claude would not answer that.".into())
        );
        assert!(answer("max_tokens").unwrap_err().contains("cut off"));
        assert!(answer("tool_use").is_err());
    }

    #[test]
    fn a_failed_or_cut_off_stream_is_never_half_an_answer() {
        let error = json!({ "type": "error", "error": { "type": "overloaded_error" } });
        assert_eq!(
            events(&[delta("text_delta", "{}"), error]),
            Err(api_error(Some(529)))
        );
        let [stopped, _] = ending("end_turn");
        for cut in [vec![delta("text_delta", "{}")], vec![stopped]] {
            assert_eq!(events(&cut), Err(api_error(None)));
        }
        assert!(stream_reply([Ok("data: {".to_string())].into_iter(), &false.into()).is_err());
        let broken = io::Error::from(io::ErrorKind::ConnectionReset);
        assert!(stream_reply([Err(broken)].into_iter(), &false.into()).is_err());
        let ping = Ok("data: {}".to_string());
        assert_eq!(
            stream_reply([ping].into_iter(), &true.into()),
            Err(CANCELLED.into())
        );
    }

    #[test]
    fn cancel_closes_the_connection_while_nothing_is_arriving() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let theirs = stop.clone();
        let (send, receive) = channel();
        spawn(move || send.send(post(&url, "k", "{}".into(), &theirs)));
        let mut peer = server.accept().unwrap().0;
        peer.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        peer.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .unwrap();
        // Let it block on a reply that never goes on.
        sleep(Duration::from_millis(500));
        assert!(receive.try_recv().is_err());
        stop.store(true, Ordering::SeqCst);
        assert!(
            receive
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .is_err()
        );
        // The server sees the end of the connection.
        peer.read_to_end(&mut Vec::new()).unwrap();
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
