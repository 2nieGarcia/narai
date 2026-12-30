//! Talking to the prompt box (#105): an optional download of whisper.cpp, the microphone while the
//! shortcut is held, and the words put in the box. Sound stays in memory and on this PC.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use windows_sys::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, waveInAddBuffer,
    waveInClose, waveInGetNumDevs, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart,
    waveInUnprepareHeader,
};
use windows_sys::Win32::Media::{MMSYSERR_ALLOCATED, MMSYSERR_BADDEVICEID, MMSYSERR_NODRIVER};
use windows_sys::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

use crate::ask::{self, CANCELLED, Stopped};
use crate::{Keel, PROMPT, prompting};

const CLI: &str = "whisper-cli.exe";
const MODEL: &str = "ggml-base-q5_1.bin";
const ZIP: &str = "bin.zip";
/// Written last, so a download that was cut off never counts.
const MARKER: &str = "installed";
const RATE: u32 = 16_000;
const MOST: Duration = Duration::from_secs(60);
const SLIP: Duration = Duration::from_millis(400);
/// What the prompt box takes.
const MAX_SAID: usize = 2000;
/// Offered after the download, when nothing else has it.
const DEFAULT_KEYS: &str = "Ctrl+Alt+S";

const NO_MIC: &str =
    "Narai found no microphone. Plug one in, or choose one in Windows Settings, System, Sound.";
const BUSY_MIC: &str = "Another app is using the microphone. Close it and try again.";
const MIC_FAILED: &str =
    "Narai couldn't open the microphone. Check Windows Settings, Privacy, Microphone.";
const SILENT: &str = "The microphone gave no sound. In Windows Settings, Privacy, Microphone, let desktop apps use it.";
const NOTHING: &str = "Didn't catch that. Try again.";
const BROKEN: &str = "Narai couldn't run the speech program. Remove it in Settings, Assistants, and download it again.";
const NO_RUNTIME: &str = "Windows is missing a part speech needs. Install the Microsoft Visual C++ Redistributable (x64), then try again.";

/// One file to download, with what it must be.
struct Part<'a> {
    url: &'a str,
    name: &'a str,
    sha256: &'a str,
    size: u64,
}

const PARTS: [Part; 2] = [
    Part {
        url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
        name: ZIP,
        sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
        size: 9_168_428,
    },
    Part {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
        name: MODEL,
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        size: 59_707_625,
    },
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Download every part into `dir`, then `ready` it. Any failure leaves no folder behind.
fn fetch(
    dir: &Path,
    parts: &[Part],
    ready: impl FnOnce(&Path) -> Result<(), String>,
    cancel: &Arc<AtomicBool>,
    progress: impl FnMut(u8),
) -> Result<(), String> {
    remove(dir)?;
    let got = fetch_into(dir, parts, ready, cancel, progress);
    if got.is_err() {
        let _ = remove(dir);
    }
    got
}

fn fetch_into(
    dir: &Path,
    parts: &[Part],
    ready: impl FnOnce(&Path) -> Result<(), String>,
    cancel: &Arc<AtomicBool>,
    mut progress: impl FnMut(u8),
) -> Result<(), String> {
    let disk = |_| "Narai couldn't save the download. Check the free space.".to_string();
    let stopped = |sentence: &str| {
        if cancel.load(Ordering::SeqCst) {
            CANCELLED.to_string()
        } else {
            sentence.to_string()
        }
    };
    fs::create_dir_all(dir).map_err(disk)?;
    let total: u64 = parts.iter().map(|p| p.size).sum();
    let (mut done, mut percent) = (0, 0);
    for part in parts {
        // GitHub and Hugging Face both redirect to their file servers.
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(1800)))
            // Off only for the test's server on this PC.
            .https_only(cfg!(not(test)))
            .max_redirects(5)
            .build();
        let mut reply = ask::agent(config, cancel)
            .get(part.url)
            .call()
            .map_err(|_| stopped("Narai can't download it. Check your internet connection."))?;
        let cap = part.size + part.size / 100 + 1024;
        let mut body = reply.body_mut().with_config().limit(cap).reader();
        let half = dir.join(format!("{}.part", part.name));
        let mut file = fs::File::create(&half).map_err(disk)?;
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        let (mut size, mut buffer) = (0, vec![0; 1 << 16]);
        loop {
            let n = body
                .read(&mut buffer)
                .map_err(|_| stopped("The download stopped part way. Try again."))?;
            if cancel.load(Ordering::SeqCst) {
                return Err(CANCELLED.into());
            }
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            file.write_all(&buffer[..n]).map_err(disk)?;
            size += n as u64;
            done += n as u64;
            let now = (done * 100 / total.max(1)).min(100) as u8;
            if now != percent {
                percent = now;
                progress(now);
            }
        }
        drop(file);
        if size != part.size || hex(hash.finish().as_ref()) != part.sha256 {
            return Err(
                "What was downloaded is not the file Narai expects, so it was deleted. Try again."
                    .into(),
            );
        }
        fs::rename(half, dir.join(part.name)).map_err(disk)?;
    }
    ready(dir)?;
    fs::write(dir.join(MARKER), "").map_err(disk)
}

/// Take the program and its libraries out of the zip with Windows' own tar.
fn unpack(dir: &Path, zip: &str) -> Result<(), String> {
    let failed = || "Narai couldn't unpack the download. Try again.".to_string();
    let root = std::env::var_os("SystemRoot").ok_or_else(failed)?;
    let mut tar = Command::new(Path::new(&root).join("System32/tar.exe"));
    tar.current_dir(dir)
        .args(["-xf", zip, "--strip-components", "1"])
        .args(["Release/whisper-cli.exe", "Release/whisper.dll"])
        .args(["Release/ggml.dll", "Release/ggml-base.dll"])
        .arg("Release/ggml-cpu-*.dll");
    let no = AtomicBool::new(false);
    let out = ask::run(tar, Vec::new(), &no, MOST).map_err(|_| failed())?;
    if out.code != Some(0) {
        return Err(failed());
    }
    fs::remove_file(dir.join(zip)).map_err(|_| failed())
}

fn installed(dir: &Path) -> bool {
    dir.join(MARKER).is_file()
}

fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err("Narai couldn't delete the speech download. Try again.".into())
        }
        _ => Ok(()),
    }
}

/// 16 kHz, 16-bit, mono.
fn wav(samples: &[i16]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend(b"RIFF");
    out.extend((36 + data).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // one channel
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// The sound in a 16-bit WAV file, for the debug stand-in.
#[cfg(debug_assertions)]
fn samples(wav: &[u8]) -> Vec<i16> {
    let mut at = 12;
    while let Some(head) = wav.get(at..at + 8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"data" {
            let data = &wav[at + 8..wav.len().min((at + 8).saturating_add(size))];
            return data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect();
        }
        at = at.saturating_add(8 + size + size % 2);
    }
    Vec::new()
}

/// One line for the box, without whisper's marks for what is not speech, such as "[BLANK_AUDIO]".
fn clean(said: &str) -> String {
    let mut depth = 0;
    let mut kept = String::new();
    for c in said.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            '♪' | '♫' => {}
            c if depth == 0 && !crate::actions::is_hidden(c) => {
                kept.push(if c.is_control() { ' ' } else { c });
            }
            _ => {}
        }
    }
    let line = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = match line.strip_suffix('.') {
        Some(rest) if !rest.ends_with('.') => rest,
        _ => &line,
    };
    line.chars().take(MAX_SAID).collect()
}

/// Nothing but the floor of a dead or blocked microphone.
fn silent(samples: &[i16]) -> bool {
    samples.iter().all(|s| s.unsigned_abs() < 32)
}

/// One hold of the shortcut.
#[derive(Default)]
struct Take {
    released: AtomicBool,
    cancel: Arc<AtomicBool>,
}

/// Listening or transcribing: one at a time.
#[derive(Default)]
struct Hold(Mutex<Option<Arc<Take>>>);

impl Hold {
    fn press(&self) -> Option<Arc<Take>> {
        let mut slot = self.0.lock().unwrap();
        if slot.is_some() {
            return None;
        }
        let take = Arc::new(Take::default());
        *slot = Some(take.clone());
        Some(take)
    }

    fn release(&self) {
        if let Some(take) = self.0.lock().unwrap().as_ref() {
            take.released.store(true, Ordering::SeqCst);
        }
    }

    fn cancel(&self) {
        if let Some(take) = self.0.lock().unwrap().as_ref() {
            take.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Only the take's own thread calls this, when the microphone and the program are done.
    fn finish(&self) {
        *self.0.lock().unwrap() = None;
    }
}

/// An open microphone. Dropping it closes it.
trait Mic {
    fn stop(self: Box<Self>) -> Vec<i16>;
}

struct Seen {
    elapsed: Duration,
    key_up: bool,
    gone: bool,
}

/// Keep the microphone open until the hold ends. None: nothing to transcribe.
fn listen(mic: Box<dyn Mic>, take: &Take, mut look: impl FnMut() -> Seen) -> Option<Vec<i16>> {
    loop {
        if take.cancel.load(Ordering::SeqCst) {
            return None;
        }
        let seen = look();
        if seen.gone {
            return None;
        }
        // The key is watched too, because a Released event can be missed.
        if take.released.load(Ordering::SeqCst) || seen.key_up || seen.elapsed >= MOST {
            return (seen.elapsed >= SLIP).then(|| mic.stop());
        }
    }
}

/// The microphone, recording into one buffer that holds a whole minute.
struct WaveIn {
    device: HWAVEIN,
    header: Box<WAVEHDR>,
    buffer: Vec<i16>,
}

impl WaveIn {
    fn open() -> Result<WaveIn, &'static str> {
        // SAFETY: takes nothing.
        if unsafe { waveInGetNumDevs() } == 0 {
            return Err(NO_MIC);
        }
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = std::ptr::null_mut();
        // SAFETY: `format` lives through the call, and no callback is asked for.
        match unsafe { waveInOpen(&mut device, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) } {
            0 => {}
            MMSYSERR_BADDEVICEID | MMSYSERR_NODRIVER => return Err(NO_MIC),
            MMSYSERR_ALLOCATED => return Err(BUSY_MIC),
            _ => return Err(MIC_FAILED),
        }
        let mut buffer = vec![0i16; (RATE as u64 * MOST.as_secs()) as usize];
        // SAFETY: plain data, for which zero is valid.
        let mut header: Box<WAVEHDR> = Box::new(unsafe { std::mem::zeroed() });
        header.lpData = buffer.as_mut_ptr().cast();
        header.dwBufferLength = (buffer.len() * 2) as u32;
        // From here on, dropping it closes the device, whatever fails.
        let mut mic = WaveIn {
            device,
            header,
            buffer,
        };
        let size = size_of::<WAVEHDR>() as u32;
        // SAFETY: the header and its buffer stay where they are until `drop` has taken them back.
        let started = unsafe {
            waveInPrepareHeader(mic.device, &mut *mic.header, size) == 0
                && waveInAddBuffer(mic.device, &mut *mic.header, size) == 0
                && waveInStart(mic.device) == 0
        };
        if started { Ok(mic) } else { Err(MIC_FAILED) }
    }
}

impl Mic for WaveIn {
    fn stop(self: Box<Self>) -> Vec<i16> {
        // SAFETY: an open device; reset hands the buffer back with its length filled in.
        unsafe { waveInReset(self.device) };
        let recorded = self.header.dwBytesRecorded as usize / 2;
        self.buffer[..recorded.min(self.buffer.len())].to_vec()
    }
}

impl Drop for WaveIn {
    fn drop(&mut self) {
        // SAFETY: a device this struct alone owns; the header is unused or prepared, and unpreparing
        // an unprepared one does nothing.
        unsafe {
            waveInReset(self.device);
            waveInUnprepareHeader(self.device, &mut *self.header, size_of::<WAVEHDR>() as u32);
            waveInClose(self.device);
        }
    }
}

/// Debug builds only: `say.wav` in the test folder is what the microphone heard.
#[cfg(debug_assertions)]
struct Said(Vec<i16>);

#[cfg(debug_assertions)]
impl Mic for Said {
    fn stop(self: Box<Self>) -> Vec<i16> {
        self.0
    }
}

#[cfg(debug_assertions)]
fn test_dir() -> Option<PathBuf> {
    std::env::var_os("NARAI_TEST_SPEECH").map(PathBuf::from)
}

fn open_mic() -> Result<Box<dyn Mic>, &'static str> {
    #[cfg(debug_assertions)]
    if let Some(dir) = test_dir() {
        let said = fs::read(dir.join("say.wav")).map_err(|_| NO_MIC)?;
        return Ok(Box::new(Said(samples(&said))));
    }
    Ok(Box::new(WaveIn::open()?))
}

fn down(key: i32) -> bool {
    // SAFETY: reads the state of one key.
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// The keys held as the shortcut was pressed, without Shift, Ctrl, Alt, Win and Escape: its main key.
fn held_keys() -> Vec<i32> {
    (8..255)
        .filter(|k| !matches!(k, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5))
        .filter(|&k| k != i32::from(VK_ESCAPE) && down(k))
        .collect()
}

/// Sound to words, on this PC. The sound goes in on stdin and is never a file.
fn transcribe(
    dir: &Path,
    sound: &[i16],
    hint: &str,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mut cmd = Command::new(dir.join(CLI));
    // The model by its name alone: a user folder with other letters than whisper reads stays out.
    // `-otxt` with stdin prints the text and writes no file.
    cmd.current_dir(dir).args([
        "-m", MODEL, "-l", "en", "-np", "-nt", "-sns", "-otxt", "-f", "-", "--prompt", hint,
    ]);
    // A missing DLL fails with a code instead of a Windows dialog.
    // SAFETY: flags of this process, which its children start with.
    unsafe { SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS) };
    let out = ask::run(cmd, wav(sound), cancel, Duration::from_secs(30)).map_err(|e| match e {
        Stopped::Cancelled => CANCELLED,
        Stopped::TimedOut => "Turning it into words took too long, so Narai stopped it.",
        _ => BROKEN,
    })?;
    const DLL_NOT_FOUND: i32 = 0xC000_0135_u32 as i32;
    match out.code {
        Some(0) => {}
        Some(DLL_NOT_FOUND) => return Err(NO_RUNTIME.into()),
        _ => return Err(BROKEN.into()),
    }
    let said = clean(&String::from_utf8_lossy(&out.stdout));
    if said.is_empty() {
        return Err(NOTHING.into());
    }
    Ok(said)
}

/// Words whisper should expect: how people talk to the box, and the names it can hear today.
/// It reads only the last 200 or so tokens of this.
fn hint(names: &[String]) -> String {
    let mut out = String::from("Gym done, essay due Friday, drank two glasses of water.");
    for name in names {
        if out.chars().count() + name.chars().count() > 500 {
            break;
        }
        out.push(' ');
        out.push_str(name);
        out.push('.');
    }
    out
}

// ---- The app's side ----

/// Today's habits, counters and open tasks by name. Speech works without them.
fn names(app: &AppHandle) -> Vec<String> {
    let today = crate::actions::get_today(&app.state::<Keel>());
    let today = today.ok().and_then(|a| a.data).unwrap_or_default();
    let of = |list: &str, key: &str| -> Vec<String> {
        let items = today[list].as_array().into_iter().flatten();
        items
            .filter_map(|i| i[key].as_str().map(str::to_string))
            .collect()
    };
    [
        of("habits", "name"),
        of("counters", "name"),
        of("tasks", "text"),
    ]
    .concat()
}

/// What the prompt box shows about speech. `state`: idle, listening, working, text or error.
#[derive(Clone, Default, Serialize)]
pub struct Heard {
    seq: u64,
    state: &'static str,
    text: String,
}

#[derive(Default)]
pub struct Speech {
    hold: Hold,
    /// Kept for a box that was still loading when it was sent.
    heard: Mutex<Heard>,
    /// The cancel switch of the download under way.
    download: Mutex<Option<Arc<AtomicBool>>>,
    percent: AtomicU8,
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(dir) = test_dir() {
        return Some(dir);
    }
    Some(app.path().app_local_data_dir().ok()?.join("speech"))
}

pub fn is_installed(app: &AppHandle) -> bool {
    // The stand-in folder counts as it is.
    #[cfg(debug_assertions)]
    if test_dir().is_some() {
        return true;
    }
    folder(app).is_some_and(|dir| installed(&dir))
}

fn tell(app: &AppHandle, state: &'static str, text: String) {
    let speech = app.state::<Speech>();
    let now = {
        let mut heard = speech.heard.lock().unwrap();
        *heard = Heard {
            seq: heard.seq + 1,
            state,
            text,
        };
        heard.clone()
    };
    let _ = app.emit_to(PROMPT, "speech", now);
}

/// The shortcut went down: open the box and listen.
pub fn press(app: &AppHandle) {
    let off = app.state::<Keel>().settings.lock().unwrap().prompt_provider == "off";
    if off || !is_installed(app) || prompting::busy(app) {
        return;
    }
    let Some(dir) = folder(app) else { return };
    let Some(take) = app.state::<Speech>().hold.press() else {
        return;
    };
    let keys = held_keys();
    let (handle, mine) = (app.clone(), take.clone());
    std::thread::spawn(move || {
        match one_take(&handle, &dir, &mine, &keys) {
            Ok(Some(said)) => tell(&handle, "text", said),
            Ok(None) => tell(&handle, "idle", String::new()),
            Err(e) if e == CANCELLED => tell(&handle, "idle", String::new()),
            Err(e) => tell(&handle, "error", e),
        }
        handle.state::<Speech>().hold.finish();
    });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        // Never a microphone that is on with nothing to show it.
        if crate::prompt_open(handle).await.is_err() {
            take.cancel.store(true, Ordering::SeqCst);
        }
    });
}

fn one_take(
    app: &AppHandle,
    dir: &Path,
    take: &Take,
    keys: &[i32],
) -> Result<Option<String>, String> {
    let mic = open_mic()?;
    tell(app, "listening", String::new());
    let start = Instant::now();
    let sound = listen(mic, take, || {
        std::thread::sleep(Duration::from_millis(50));
        Seen {
            elapsed: start.elapsed(),
            key_up: !keys.is_empty() && !keys.iter().any(|&k| down(k)),
            gone: down(VK_ESCAPE.into()),
        }
    });
    let Some(sound) = sound else { return Ok(None) };
    if silent(&sound) {
        return Err(SILENT.into());
    }
    tell(app, "working", String::new());
    transcribe(dir, &sound, &hint(&names(app)), &take.cancel).map(Some)
}

pub fn release(app: &AppHandle) {
    app.state::<Speech>().hold.release();
}

/// The box closed: the microphone or the program stops, and what was heard is forgotten.
pub fn closed(app: &AppHandle) {
    let speech = app.state::<Speech>();
    speech.hold.cancel();
    let mut heard = speech.heard.lock().unwrap();
    heard.state = "idle";
    heard.text.clear();
}

#[tauri::command]
pub fn speech_state(speech: State<Speech>) -> Heard {
    speech.heard.lock().unwrap().clone()
}

#[tauri::command]
pub fn speech_cancel(speech: State<Speech>) {
    speech.hold.cancel();
}

#[derive(Serialize)]
pub struct Status {
    installed: bool,
    /// Percent, while downloading.
    downloading: Option<u8>,
    mb: u64,
}

#[tauri::command]
pub fn speech_status(app: AppHandle) -> Status {
    let speech = app.state::<Speech>();
    let downloading = speech.download.lock().unwrap().is_some();
    Status {
        installed: !downloading && is_installed(&app),
        downloading: downloading.then(|| speech.percent.load(Ordering::SeqCst)),
        mb: PARTS
            .iter()
            .map(|p| p.size)
            .sum::<u64>()
            .div_ceil(1_000_000),
    }
}

/// Download, unpack and give it a shortcut. Returns a note when the usual keys are taken.
#[tauri::command]
pub async fn speech_download(app: AppHandle) -> Result<Option<String>, String> {
    let dir = folder(&app).ok_or("Narai has no folder to put it in.")?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let speech = app.state::<Speech>();
        let mut download = speech.download.lock().unwrap();
        if download.is_some() {
            return Err("It is already downloading.".into());
        }
        speech.percent.store(0, Ordering::SeqCst);
        *download = Some(cancel.clone());
    }
    let _ = app.emit("speech-download", ());
    let handle = app.clone();
    let got = tauri::async_runtime::spawn_blocking(move || {
        fetch(
            &dir,
            &PARTS,
            |d| unpack(d, ZIP),
            &cancel,
            |percent| {
                let speech = handle.state::<Speech>();
                speech.percent.store(percent, Ordering::SeqCst);
                let _ = handle.emit("speech-download", ());
            },
        )
    })
    .await
    .map_err(|_| "Something went wrong. Try again.".to_string());
    *app.state::<Speech>().download.lock().unwrap() = None;
    let _ = app.emit("speech-download", ());
    match got? {
        Err(e) if e == CANCELLED => return Ok(None),
        got => got?,
    }
    let keel = app.state::<Keel>();
    let chosen = keel.settings.lock().unwrap().shortcut_speak.clone();
    if !chosen.is_empty() {
        crate::register_again(&app);
        return Ok(None);
    }
    Ok(crate::assign_shortcut(&app, &keel, "speak", DEFAULT_KEYS)
        .err()
        .map(|_| {
            format!("{DEFAULT_KEYS} is taken, so speaking has no shortcut yet. Choose one in Settings, Shortcuts.")
        }))
}

#[tauri::command]
pub fn speech_cancel_download(speech: State<Speech>) {
    if let Some(cancel) = speech.download.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn speech_remove(app: AppHandle) -> Result<(), String> {
    let speech = app.state::<Speech>();
    if speech.download.lock().unwrap().is_some() || speech.hold.0.lock().unwrap().is_some() {
        return Err("Narai is still using it. Try again in a moment.".into());
    }
    let dir = folder(&app).ok_or("Narai has no folder to remove.")?;
    remove(&dir)?;
    crate::register_again(&app);
    let _ = app.emit("speech-download", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Temp {
            let dir =
                std::env::temp_dir().join(format!("narai-speech-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Answers one request: says `length` bytes follow, sends `body`, closes.
    fn serve(body: &'static [u8], length: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let _ = stream.read(&mut request);
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });
        url
    }

    fn sha(bytes: &[u8]) -> String {
        hex(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref())
    }

    fn get(dir: &Path, url: &str, sha256: &str, size: u64) -> Result<(), String> {
        let part = Part {
            url,
            name: "model",
            sha256,
            size,
        };
        fetch(dir, &[part], |_| Ok(()), &Arc::default(), |_| {})
    }

    #[test]
    fn the_hint_names_what_is_there_and_stays_short() {
        assert!(hint(&["Walk".into(), "Essay draft".into()]).ends_with(" Walk. Essay draft."));
        let many = vec!["A task with a rather long name".to_string(); 100];
        assert!(hint(&many).chars().count() <= 502);
    }

    #[test]
    fn a_wrong_hash_is_never_unpacked_and_leaves_nothing() {
        let t = Temp::new("hash");
        let dir = t.0.join("speech");
        let url = serve(b"hello", 5);
        let part = Part {
            url: &url,
            name: "bin.zip",
            sha256: &sha(b"other"),
            size: 5,
        };
        let got = fetch(
            &dir,
            &[part],
            |_| panic!("unpacked"),
            &Arc::default(),
            |_| {},
        );
        assert!(got.unwrap_err().contains("not the file"));
        assert!(!dir.exists());
    }

    #[test]
    fn a_cut_off_download_leaves_nothing_and_can_be_tried_again() {
        let t = Temp::new("cut");
        let dir = t.0.join("speech");
        assert!(get(&dir, &serve(b"hel", 5), &sha(b"hello"), 5).is_err());
        assert!(!dir.exists() && !installed(&dir));
        get(&dir, &serve(b"hello", 5), &sha(b"hello"), 5).unwrap();
        assert!(installed(&dir));
        assert_eq!(fs::read(dir.join("model")).unwrap(), b"hello");
        assert!(!dir.join("model.part").exists());
    }

    #[test]
    fn a_wrong_size_is_refused_and_a_cancel_cleans_up() {
        let t = Temp::new("size");
        let dir = t.0.join("speech");
        static BIG: [u8; 4000] = [7; 4000];
        assert!(get(&dir, &serve(&BIG, 4000), &sha(&BIG), 100).is_err());
        assert!(get(&dir, &serve(b"hi", 2), &sha(b"hi"), 100).is_err());
        assert!(!dir.exists());
        let cancel = Arc::new(AtomicBool::new(true));
        let url = serve(b"hello", 5);
        let part = Part {
            url: &url,
            name: "model",
            sha256: &sha(b"hello"),
            size: 5,
        };
        let got = fetch(&dir, &[part], |_| Ok(()), &cancel, |_| {});
        assert_eq!(got.unwrap_err(), crate::ask::CANCELLED);
        assert!(!dir.exists());
    }

    #[test]
    fn removing_deletes_only_its_own_folder() {
        let t = Temp::new("remove");
        let dir = t.0.join("speech");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("installed"), "").unwrap();
        fs::write(t.0.join("settings.json"), "{}").unwrap();
        remove(&dir).unwrap();
        assert!(!dir.exists() && t.0.join("settings.json").exists());
        remove(&dir).unwrap();
    }

    #[test]
    fn only_the_needed_files_come_out_of_the_zip() {
        let t = Temp::new("unpack");
        let release = t.0.join("in/Release");
        fs::create_dir_all(&release).unwrap();
        for name in [
            "whisper-cli.exe",
            "whisper.dll",
            "ggml.dll",
            "ggml-base.dll",
            "ggml-cpu-x64.dll",
            "llama.dll",
            "whisper-server.exe",
        ] {
            fs::write(release.join(name), name).unwrap();
        }
        let out = t.0.join("out");
        fs::create_dir_all(&out).unwrap();
        let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
        let ok = std::process::Command::new(tar)
            .args(["-a", "-cf"])
            .arg(out.join("bin.zip"))
            .arg("-C")
            .arg(t.0.join("in"))
            .arg("Release")
            .status()
            .unwrap();
        assert!(ok.success());
        unpack(&out, "bin.zip").unwrap();
        let mut got: Vec<_> = fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        got.sort();
        assert_eq!(
            got,
            [
                "ggml-base.dll",
                "ggml-cpu-x64.dll",
                "ggml.dll",
                "whisper-cli.exe",
                "whisper.dll"
            ]
        );
    }

    #[test]
    fn the_wav_header_says_16_khz_mono_16_bit() {
        let bytes = wav(&[1, -2]);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 40);
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(
            bytes[16..36],
            [
                16, 0, 0, 0, 1, 0, 1, 0, 0x80, 0x3e, 0, 0, 0, 0x7d, 0, 0, 2, 0, 16, 0
            ]
        );
        assert_eq!(
            &bytes[36..],
            [b'd', b'a', b't', b'a', 4, 0, 0, 0, 1, 0, 0xfe, 0xff]
        );
        assert_eq!(samples(&bytes), [1, -2]);
    }

    #[test]
    fn what_was_heard_becomes_one_clean_line() {
        assert_eq!(
            clean(" Gym done, essay\r\ndue Friday.\r\n"),
            "Gym done, essay due Friday"
        );
        assert_eq!(clean("[BLANK_AUDIO]\n(music)"), "");
        assert_eq!(clean("Add\u{202e} milk\u{7} [ Silence ]"), "Add milk");
        assert_eq!(clean("Wait..."), "Wait...");
        assert_eq!(clean(&"a".repeat(3000)).len(), 2000);
    }

    #[test]
    fn silence_is_told_from_sound() {
        assert!(silent(&[0; 8000]) && silent(&[3, -5, 0]));
        assert!(!silent(&[0, 900, 0]));
    }

    /// The real downloads, only as far as they need to go to prove HTTPS, redirects, the hash and
    /// the zip. `cargo test -- --ignored the_real` with the folder in NARAI_TEST_SPEECH.
    #[test]
    #[ignore]
    fn the_real_downloads_arrive_and_one_sentence_is_heard() {
        let dir = PathBuf::from(std::env::var_os("NARAI_TEST_SPEECH").unwrap());
        let sound = samples(&fs::read(dir.join("say.wav")).unwrap());
        let names = ["Walk", "Read before bed", "Essay draft", "Call the bank"].map(String::from);
        for hint in [String::new(), hint(&names)] {
            let start = Instant::now();
            let said = transcribe(&dir, &sound, &hint, &AtomicBool::new(false)).unwrap();
            println!("heard: {said} ({:?})", start.elapsed());
        }
        let t = Temp::new("real");
        let got = t.0.join("speech");
        let program = &PARTS[..1];
        fetch(&got, program, |d| unpack(d, ZIP), &Arc::default(), |_| {}).unwrap();
        assert!(installed(&got) && got.join(CLI).is_file() && !got.join(ZIP).exists());
        // The model's address: stopped once it is coming in.
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let model = fetch(
            &got,
            &PARTS[1..],
            |_| Ok(()),
            &cancel,
            |_| stop.store(true, Ordering::SeqCst),
        );
        assert_eq!(model.unwrap_err(), CANCELLED);
        assert!(!got.exists());
    }

    struct Fake(Vec<i16>);
    impl Mic for Fake {
        fn stop(self: Box<Self>) -> Vec<i16> {
            self.0
        }
    }

    /// Listens until the look at `end_at` ms shows `end`.
    fn heard(take: &Take, end_at: u64, end: fn(&mut Seen)) -> Option<Vec<i16>> {
        let mut ms = 0;
        listen(Box::new(Fake(vec![900; 4])), take, || {
            ms += 50;
            assert!(ms <= 61_000, "never stopped");
            let mut seen = Seen {
                elapsed: Duration::from_millis(ms),
                key_up: false,
                gone: false,
            };
            if ms >= end_at {
                end(&mut seen);
            }
            seen
        })
    }

    #[test]
    fn the_hold_ends_on_release_key_up_a_minute_or_a_closed_box() {
        let held = Take::default();
        assert!(
            heard(&held, 1000, |s| s.key_up = true).is_some(),
            "Released missed"
        );
        assert!(heard(&held, 100_000, |_| {}).is_some(), "60 s");
        assert!(
            heard(&held, 1000, |s| s.gone = true).is_none(),
            "closed or Escape"
        );
        assert!(heard(&held, 300, |s| s.key_up = true).is_none(), "a slip");
        assert!(heard(&held, 400, |s| s.key_up = true).is_some());
        held.released.store(true, Ordering::SeqCst);
        assert!(heard(&held, 100_000, |_| {}).is_none(), "released at once");
        let cancelled = Take::default();
        cancelled.cancel.store(true, Ordering::SeqCst);
        assert!(heard(&cancelled, 100_000, |_| {}).is_none());
    }

    #[test]
    fn a_second_press_does_nothing_until_the_first_is_over() {
        let hold = Hold::default();
        hold.release();
        let first = hold.press().unwrap();
        assert!(hold.press().is_none(), "repeated Pressed");
        hold.release();
        assert!(first.released.load(Ordering::SeqCst));
        assert!(hold.press().is_none(), "still transcribing");
        hold.finish();
        let second = hold.press().unwrap();
        hold.cancel();
        assert!(second.cancel.load(Ordering::SeqCst));
        // The next one waits until the cancelled one has closed the microphone.
        assert!(hold.press().is_none());
        hold.finish();
        assert!(hold.press().is_some());
    }
}
