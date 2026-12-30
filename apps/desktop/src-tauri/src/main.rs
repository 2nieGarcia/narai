//! Narai's desktop app: a thin Tauri shell. Everything it shows is a keel-core view over a fresh
//! keel-fs load, and everything it changes goes through keel-fs's safe edit.

// Release builds are a GUI app with no console window behind them.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod ask;
mod assistants;
mod breakdown;
mod bridge;
mod focus;
mod goals;
mod google;
mod mcp;
mod popout;
mod prompt;
mod prompting;
#[cfg(windows)]
mod speech;
mod update;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use focus::{Alert, FocusStatus, Limits, Session};

use keel_core::buckets::{bucket_file, folder_bucket_name, new_bucket_file, parse_bucket};
use keel_core::counters;
use keel_core::daily::{FocusEntry, parse_daily};
use keel_core::dates::{
    Datelike, NaiveDate, WEEKDAYS, Weekday, due_words, minutes_since, parse_iso_date,
    parse_time_of_day, parse_weekday,
};
use keel_core::edits::{self, EditResult};
use keel_core::habit::{Goal, Habit, Schedule, habit_keys, normalise_key};
use keel_core::tasks::extract_due;
use keel_core::vault::{
    DayHabits, Stats, TodayView, habit_has_history, history_start, stats, today_view,
};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, UserAttentionType,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

/// Names the What's new page (src/notes.ts). Change it whenever the page should open again; it is not
/// the version, because 0.7.0 went out twice and the first one lost its page to a stray click (#86).
const NOTES: &str = "0.7.1";
const TASKS_FILE: &str = "# Tasks\n";
const NO_BUCKETS_IN_LINK: &str = "A linked folder can't hold lists.";
const DAY_CHANGED: &str = "The day changed, so nothing was saved. Here is today.";
const FOCUS_MOVED: &str = "That session changed somewhere else. Here is the latest.";
const TASK_MOVED: &str =
    "That task changed in the file, so nothing was saved. Here is the latest version.";

/// A finished session whose folder could not be written; it is logged when the folder is back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct WaitingSession {
    /// The day it ended, YYYY-MM-DD.
    date: String,
    minutes: u32,
    label: Option<String>,
    start: Option<String>,
    /// The bucket it was on ("" = root Tasks), for habits that count its minutes.
    #[serde(default)]
    bucket: Option<String>,
}

/// The global shortcuts of one counter: `add` and `remove` (empty = off).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct CounterKeys {
    counter: String,
    add: String,
    remove: String,
}

/// A project folder shown as a bucket. Per PC: the path differs between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct LinkedFolder {
    bucket: String,
    folder: PathBuf,
    /// The name habit files know this list by, once it was renamed here (#100).
    #[serde(default)]
    habit_name: Option<String>,
}

/// The list a session of today was on: the daily note does not say, and editing the session has to
/// move the minutes it counted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SessionBucket {
    date: String,
    start: String,
    label: Option<String>,
    bucket: String,
}

/// Device-specific state: lives in the OS app-config folder, never in the vault (spec section 2).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    vault: Option<PathBuf>,
    /// Words matched against window titles during a lock-in. Only these, nothing else.
    distractions: Vec<String>,
    /// Minutes with no input anywhere on the PC before the "still working?" nudge. 0 = off.
    idle_minutes: u64,
    /// Minutes a lock-in may stay paused before Narai asks to resume or finish. 0 = never ask.
    pause_minutes: u64,
    /// Seconds a distracting window may stay in front before Narai comes back. 0 = at once.
    drift_seconds: u64,
    /// Stop the lock-in clock while a distraction stays in front past `drift_seconds`.
    pause_on_drift: bool,
    /// Ask the local model for first steps whenever a task is added (shown for approval).
    auto_steps: bool,
    /// The local model that breaks tasks into first steps.
    model: String,
    /// Where Ollama listens. Loopback only, so nothing leaves this PC.
    ollama_url: String,
    /// The due date a new task starts with; one click on the task form changes it for one task.
    #[serde(deserialize_with = "due_or_none")]
    default_due: DefaultDue,
    /// Where the pop-out timer window was last left, in physical pixels.
    timer_window: Option<popout::Rect>,
    /// Where the "now" window was last left, in physical pixels.
    now_window: Option<popout::Rect>,
    /// Light, dark, or follow Windows: "system" | "light" | "dark".
    #[serde(deserialize_with = "mode_or_default")]
    mode: String,
    /// The picture behind the glass: one of `PAINTINGS`.
    #[serde(deserialize_with = "painting_or_default")]
    painting: String,
    /// How the small windows look: a name in `STYLES`.
    #[serde(deserialize_with = "style_or_default")]
    window_style: String,
    /// Backgrounds picked for single small windows, `WINDOWS` name to `BACKGROUNDS` name. A window
    /// missing here takes the one of its style.
    window_backgrounds: BTreeMap<String, String>,
    /// "#rrggbb" (lowercase), "mono", or "painting" to take the painting's own colour.
    #[serde(deserialize_with = "accent_or_default")]
    accent: String,
    /// "system" | "full" | "subtle" | "off".
    #[serde(deserialize_with = "motion_or_default")]
    motion: String,
    /// Where toasts appear: "stack" | "top".
    #[serde(deserialize_with = "toasts_or_default")]
    toasts: String,
    /// Seconds a toast stays, 2-15.
    toast_seconds: u64,
    /// Show the floating timer pill window.
    floating_timer: bool,
    /// Where the floating pill was last left, in physical pixels.
    pill_window: Option<popout::Rect>,
    /// Keep the pop-out timer above other windows.
    timer_on_top: bool,
    /// Fixed spot of the floating pill: "free" or one of `SPOTS` (#53).
    pill_spot: String,
    /// Fixed spot of the Now window: "free" or one of `SPOTS`.
    now_spot: String,
    /// Size of the floating pill in percent, one of `SCALES`.
    pill_scale: u32,
    /// Size of the Now window in percent, one of `SCALES`.
    now_scale: u32,
    /// The bucket the user is working in (None = none, "" = root Tasks). Lock-ins start with it (#51).
    current_bucket: Option<String>,
    /// Zoom of the main window in percent, one of `TEXT_SIZES`.
    text_size: u32,
    /// Keep the main window above other windows, at all times (#47).
    keel_on_top: bool,
    /// "Open Narai when I sign in", kept here too so startup can rewrite a lost entry (#34).
    autostart: bool,
    /// The main window's close button quits Narai instead of hiding it to the tray (#72).
    close_quits: bool,
    /// The "still running in the tray" notice was shown once.
    close_hint_shown: bool,
    /// Let assistants on this PC read today and change things, through `narai --mcp` (#101).
    assistants: bool,
    /// Who reads the prompt box: one of `prompting::PROVIDERS` (#102). The API key is not here.
    prompt_provider: String,
    /// System-wide shortcut that opens the prompt box, registered while a provider is chosen.
    shortcut_prompt: String,
    /// Held to talk to the prompt box, registered while speech is downloaded (#105). Empty = off.
    shortcut_speak: String,
    /// System-wide shortcut that shows or hides the pop-out timer. Empty = off.
    shortcut_timer: String,
    /// System-wide shortcut that pauses or resumes the running lock-in. Empty = off.
    shortcut_pause: String,
    /// System-wide shortcut that opens the quick-add task window. Empty = off.
    shortcut_quickadd: String,
    /// System-wide shortcut that opens the "now and next" window. Empty = off.
    shortcut_now: String,
    /// Global shortcuts per counter slug. Per PC, so never stored in the vault.
    counter_shortcuts: Vec<CounterKeys>,
    /// Sessions waiting for the folder to come back.
    waiting_sessions: Vec<WaitingSession>,
    /// The running session as it would be logged now, saved as each minute passes. Still here at
    /// startup only when Narai died mid-session (#81).
    running_session: Option<WaitingSession>,
    /// Sessions a crash cut off, until the user logs them or throws them away.
    interrupted_sessions: Vec<WaitingSession>,
    /// The lists of today's logged sessions.
    session_buckets: Vec<SessionBucket>,
    /// First day of the week: "mon" | "sun".
    #[serde(deserialize_with = "week_start_or_default")]
    week_start: String,
    /// The hour a new day starts, 0-11: before it, today is still yesterday's date (#73).
    day_start: u32,
    /// Settings were read once by a version with paintings.
    first_paint: bool,
    /// The `NOTES` of the last What's new page that was read, or of the version first installed here.
    /// Empty in files from before 0.7.
    notes_seen: String,
    /// How the main screen is arranged. Each bad field falls back on its own.
    #[serde(deserialize_with = "shelf_or_default")]
    shelf: Shelf,
    /// Habit slugs in the order the user gave them. Habits missing here come after, timed ones first.
    habit_order: Vec<String>,
    /// Bucket paths in the order the user gave them. Buckets missing here come after, A to Z.
    bucket_order: Vec<String>,
    /// Folders whose `narai.md` is a bucket.
    linked_folders: Vec<LinkedFolder>,
    /// The retired `theme` setting; read once to pick `mode`, never written back.
    #[serde(skip_serializing)]
    theme: Option<serde_json::Value>,
    /// How a lock-in runs: "up" counts up with no end, "down" counts a set length down.
    #[serde(deserialize_with = "timer_mode_or_up")]
    timer_mode: String,
    /// Minutes a countdown lock-in starts with, 1-600.
    default_length: u64,
    /// Hours of lock-in to aim for each day, 1-16.
    daily_goal_hours: u64,
    /// Buckets whose open tasks feed the "next up" list, in order ("" = root Tasks).
    priority_buckets: Vec<String>,
    /// iCal feed URLs (secret addresses). Fetched over HTTPS only; never written to the vault.
    // shortcut: feed URLs sit in settings.json in plain text; move to Windows Credential Manager (keyring crate) before release
    calendars: Vec<String>,
    /// The connected Google calendars whose events are shown, by id. The sign-in itself is in the
    /// Windows Credential Manager.
    google_calendars: Vec<String>,
}

/// A timer mode from the page: "up" or "down".
fn parse_timer_mode(value: &serde_json::Value) -> Result<String, String> {
    value
        .as_str()
        .filter(|m| ["up", "down"].contains(m))
        .map(str::to_string)
        .ok_or_else(|| "Use up or down.".into())
}

/// An unknown stored timer_mode means up, not lost settings.
fn timer_mode_or_up<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(parse_timer_mode(&value).unwrap_or_else(|_| "up".into()))
}

/// A whole number from `lo` to `hi`, for settings that have no off position.
fn parse_between(value: &serde_json::Value, lo: u64, hi: u64) -> Result<u64, String> {
    value
        .as_u64()
        .filter(|n| (lo..=hi).contains(n))
        .ok_or_else(|| format!("Use a whole number from {lo} to {hi}."))
}

/// A value from the page that must be one of a fixed set of words.
fn one_of(value: &serde_json::Value, allowed: &[&str], what: &str) -> Result<String, String> {
    value
        .as_str()
        .filter(|v| allowed.contains(v))
        .map(str::to_string)
        .ok_or_else(|| {
            format!(
                "Unknown {what} {value}. Use one of: {}.",
                allowed.join(", ")
            )
        })
}

const MODES: [&str; 3] = ["system", "light", "dark"];
const PAINTINGS: [&str; 4] = ["snow", "ink", "mist", "range"];
/// The small windows a background can be picked for.
const WINDOWS: [&str; 6] = ["timer", "pill", "now", "quick", "drift", "count"];
/// The looks of the small windows, each with the background it was drawn for.
const STYLES: [(&str, &str); 6] = [
    ("sheet", "follow"),
    ("pane", "snowglass"),
    ("horizon", "follow"),
    ("studio", "lights"),
    ("fall", "snow"),
    ("ink", "inkw"),
];
/// The desktop shows through these.
#[cfg(windows)]
const GLASS: [&str; 3] = ["glass", "snowglass", "frost"];
/// "follow" is the painting of the main screen. src/ui/backgrounds.ts draws them all.
const BACKGROUNDS: [&str; 13] = [
    "follow",
    "snow",
    "ink",
    "mist",
    "range",
    "glass",
    "snowglass",
    "frost",
    "stars",
    "lights",
    "inkw",
    "paper",
    "plain",
];
const MOTIONS: [&str; 4] = ["system", "full", "subtle", "off"];
const TOASTS: [&str; 2] = ["stack", "top"];
const SPOTS: [&str; 7] = [
    "free",
    "top-left",
    "top-center",
    "top-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];
const SCALES: [u32; 4] = [80, 100, 125, 150];
const TEXT_SIZES: [u32; 6] = [80, 90, 100, 110, 125, 150];
const WEEK_STARTS: [&str; 2] = ["mon", "sun"];
/// The arrangement of the main screen: where the clock sits, how high the sheet of glass stands, and
/// whether each small panel is "pin" (on screen), "chip" (a button in the header) or "off".
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Shelf {
    /// "left" | "center" | "right"
    clock: String,
    /// Height of the sheet in percent of the window, `SHEET`.
    sheet: u32,
    /// The side of the sheet the habits are on: "left" | "right".
    side: String,
    /// Habits in two columns.
    wide: bool,
    /// Fold finished habits into one line once there are ten or more.
    fold: bool,
    calendar: String,
    time: String,
    year: String,
    counters: String,
}

const SHEET: std::ops::RangeInclusive<u64> = 42..=88;
const CLOCK_SPOTS: [&str; 3] = ["left", "center", "right"];
const SIDES: [&str; 2] = ["left", "right"];
const PANELS: [&str; 3] = ["pin", "chip", "off"];

impl Shelf {
    fn from_value(v: &serde_json::Value) -> Self {
        let word = |key: &str, allowed: &[&str], default: &str| {
            one_of(&v[key], allowed, key).unwrap_or_else(|_| default.into())
        };
        Shelf {
            clock: word("clock", &CLOCK_SPOTS, "left"),
            sheet: v["sheet"]
                .as_u64()
                .filter(|n| SHEET.contains(n))
                .unwrap_or(70) as u32,
            side: word("side", &SIDES, "left"),
            wide: v["wide"].as_bool().unwrap_or(false),
            fold: v["fold"].as_bool().unwrap_or(true),
            calendar: word("calendar", &PANELS, "chip"),
            time: word("time", &PANELS, "chip"),
            year: word("year", &PANELS, "chip"),
            counters: word("counters", &PANELS, "pin"),
        }
    }
}

/// Take the accent from the painting.
const DEFAULT_ACCENT: &str = "painting";
/// The default before there were paintings. Nobody chose it, so it follows the new default.
const OLD_DEFAULT_ACCENT: &str = "#f2602b";

fn parse_accent(value: &serde_json::Value) -> Result<String, String> {
    let s = value.as_str().unwrap_or_default();
    let hex = s.strip_prefix('#').unwrap_or_default();
    if s == "mono" || s == "painting" {
        Ok(s.into())
    } else if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(s.to_ascii_lowercase())
    } else {
        Err(format!(
            "Use a colour like #f2602b, mono or painting (got {value})."
        ))
    }
}

fn parse_toast_seconds(value: &serde_json::Value) -> Result<u64, String> {
    value
        .as_u64()
        .filter(|n| (2..=15).contains(n))
        .ok_or_else(|| "Use a whole number from 2 to 15.".into())
}

/// A bad stored value in an old or hand-edited settings.json means the default, not lost settings.
fn stored<'de, D: serde::Deserializer<'de>>(
    d: D,
    parse: impl Fn(&serde_json::Value) -> Result<String, String>,
    default: &str,
) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(parse(&value).unwrap_or_else(|_| default.into()))
}

fn mode_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, |v| one_of(v, &MODES, "mode"), "system")
}
fn painting_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, |v| one_of(v, &PAINTINGS, "painting"), "snow")
}
fn parse_style(value: &serde_json::Value) -> Result<String, String> {
    one_of(value, &STYLES.map(|(name, _)| name), "window style")
}
fn style_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, parse_style, STYLES[0].0)
}
fn shelf_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Shelf, D::Error> {
    Ok(Shelf::from_value(&serde_json::Value::deserialize(d)?))
}
fn accent_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, parse_accent, DEFAULT_ACCENT)
}
fn motion_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, |v| one_of(v, &MOTIONS, "motion"), "system")
}
fn toasts_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, |v| one_of(v, &TOASTS, "toast style"), "stack")
}
fn week_start_or_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    stored(d, |v| one_of(v, &WEEK_STARTS, "week start"), "mon")
}
/// Put the habits in the user's own order; the ones without a place keep theirs, after the rest.
fn in_order(habits: &mut [keel_core::vault::HabitToday], order: &[String]) {
    habits.sort_by_key(|h| {
        order
            .iter()
            .position(|s| *s == h.slug)
            .unwrap_or(usize::MAX)
    });
}

/// Depth-first, a bucket directly followed by everything inside it; siblings by their place in
/// `order`, the unplaced ones after them by name.
fn bucket_tree_order(buckets: &[String], order: &[String]) -> Vec<String> {
    let mut out = buckets.to_vec();
    // One key per level of the path, so a parent sorts right before its own insides.
    out.sort_by_cached_key(|b| {
        b.match_indices('/')
            .map(|(end, _)| end)
            .chain([b.len()])
            .map(|end| {
                let level = &b[..end];
                let place = order.iter().position(|o| o == level);
                (place.unwrap_or(usize::MAX), level.to_string())
            })
            .collect::<Vec<_>>()
    });
    out
}

/// `bucket_order` after `moved` becomes child number `index` of its parent.
fn placed(buckets: &[String], order: &[String], moved: &str, index: usize) -> Vec<String> {
    let parent = parent_of(moved);
    let mut siblings = bucket_tree_order(buckets, order);
    siblings.retain(|b| parent_of(b) == parent && b != moved);
    siblings.insert(index.min(siblings.len()), moved.to_string());
    let others = order.iter().filter(|b| parent_of(b) != parent).cloned();
    others.chain(siblings).collect()
}

fn parent_of(bucket: &str) -> &str {
    bucket.rsplit_once('/').map_or("", |(p, _)| p)
}

impl Settings {
    fn style_background(&self) -> &'static str {
        STYLES
            .iter()
            .find(|(name, _)| *name == self.window_style)
            .map_or(STYLES[0].1, |(_, background)| background)
    }

    /// The background of one small window: the picked one, or its style's.
    fn background_of(&self, window: &str) -> &str {
        self.window_backgrounds
            .get(window)
            .map(String::as_str)
            .filter(|b| BACKGROUNDS.contains(b))
            .unwrap_or(self.style_background())
    }

    fn backgrounds(&self) -> BTreeMap<&'static str, String> {
        WINDOWS
            .iter()
            .map(|w| (*w, self.background_of(w).to_string()))
            .collect()
    }

    /// Pick a background for one window. The style's own one is not kept, so it changes with the style.
    fn pick_background(&mut self, window: &str, background: String) {
        if background == self.style_background() {
            self.window_backgrounds.remove(window);
        } else {
            self.window_backgrounds.insert(window.into(), background);
        }
    }

    /// Turn a retired `theme` into a `mode`, once.
    fn migrated(mut self) -> Self {
        // `first_paint` is absent only in files from before the paintings (0.6), so a later pick of
        // the old orange stays.
        if !self.first_paint {
            self.first_paint = true;
            if self.accent == OLD_DEFAULT_ACCENT {
                self.accent = DEFAULT_ACCENT.into();
            }
        }
        if let Some(theme) = self.theme.take() {
            self.mode = match theme.as_str() {
                Some("keel-dark" | "midnight") => "dark",
                Some(
                    "keel-light" | "paper" | "forest" | "ocean" | "sunset" | "high-contrast"
                    | "mono",
                ) => "light",
                _ => "system",
            }
            .into();
        }
        self
    }
}

/// What every window needs to paint itself: `appearance` returns it, "appearance-changed" carries it.
#[derive(Clone, Serialize)]
struct Appearance {
    mode: String,
    painting: String,
    accent: String,
    motion: String,
    window_style: String,
    backgrounds: BTreeMap<&'static str, String>,
    /// Only Windows blurs what is behind a window; elsewhere glass is a plain ground.
    see_through: bool,
}

impl Appearance {
    fn of(s: &Settings) -> Self {
        Appearance {
            mode: s.mode.clone(),
            painting: s.painting.clone(),
            accent: s.accent.clone(),
            motion: s.motion.clone(),
            window_style: s.window_style.clone(),
            backgrounds: s.backgrounds(),
            see_through: see_through(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DefaultDue {
    #[default]
    None,
    Today,
}

impl DefaultDue {
    fn parse(value: &serde_json::Value) -> Result<Self, String> {
        Self::deserialize(value).map_err(|_| "Use today or none.".into())
    }
}

/// An unknown default_due in an old or hand-edited settings.json means No date, not lost settings.
fn due_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<DefaultDue, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(DefaultDue::parse(&value).unwrap_or_default())
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            vault: None,
            distractions: vec!["instagram".into(), "facebook".into()],
            idle_minutes: 5,
            pause_minutes: 5,
            drift_seconds: 20,
            pause_on_drift: true,
            auto_steps: true,
            model: "llama3.2:1b".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
            default_due: DefaultDue::None,
            timer_window: None,
            now_window: None,
            pill_window: None,
            timer_mode: "up".into(),
            default_length: 25,
            daily_goal_hours: 8,
            calendars: Vec::new(),
            google_calendars: Vec::new(),
            mode: "system".into(),
            painting: "snow".into(),
            window_style: STYLES[0].0.into(),
            window_backgrounds: BTreeMap::new(),
            accent: DEFAULT_ACCENT.into(),
            motion: "system".into(),
            toasts: "stack".into(),
            toast_seconds: 5,
            floating_timer: true,
            timer_on_top: true,
            pill_spot: "free".into(),
            now_spot: "free".into(),
            pill_scale: 100,
            now_scale: 100,
            current_bucket: None,
            text_size: 100,
            keel_on_top: false,
            autostart: false,
            close_quits: false,
            close_hint_shown: false,
            assistants: false,
            prompt_provider: "off".into(),
            shortcut_prompt: "Ctrl+Alt+A".into(),
            shortcut_speak: String::new(),
            shortcut_timer: "Ctrl+Alt+K".into(),
            shortcut_pause: "Ctrl+Alt+P".into(),
            shortcut_quickadd: "Ctrl+Alt+N".into(),
            shortcut_now: "Ctrl+Alt+J".into(),
            counter_shortcuts: Vec::new(),
            waiting_sessions: Vec::new(),
            running_session: None,
            interrupted_sessions: Vec::new(),
            session_buckets: Vec::new(),
            week_start: "mon".into(),
            day_start: 0,
            first_paint: false,
            notes_seen: String::new(),
            shelf: Shelf::from_value(&serde_json::Value::Null),
            habit_order: Vec::new(),
            bucket_order: Vec::new(),
            linked_folders: Vec::new(),
            theme: None,
            priority_buckets: Vec::new(),
        }
    }
}

struct Keel {
    /// Habits that ticked themselves and have not been announced yet.
    ticked: Mutex<Vec<goals::Ticked>>,
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    /// The running lock-in, if any. Kept here so a closed or hidden window cannot lose it.
    session: Mutex<Option<Session>>,
    /// The last few deleted tasks, newest last, so a delete can be undone. Memory only.
    deleted: Mutex<Vec<Deleted>>,
}

/// A deleted task: enough to put it back exactly, or at the end if the file changed since.
struct Deleted {
    path: PathBuf,
    raw_text: String,
    before: String,
    after: String,
    entry: Vec<String>,
}

impl Deleted {
    /// The file with the task back in it.
    fn restore(&self, now: &str) -> EditResult {
        if now == self.after {
            EditResult {
                text: self.before.clone(),
                changed: true,
            }
        } else {
            edits::append_entry(now, &self.entry)
        }
    }
}

/// Read the settings file. A value that no longer fits costs only its own setting, never the vault
/// path or the calendars. False when anything could not be used.
fn read_settings(bytes: &[u8]) -> (Settings, bool) {
    use serde_json::{Map, Value, from_value};
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let Ok(Value::Object(all)) = serde_json::from_slice(bytes) else {
        return (Settings::default(), false);
    };
    let count = all.len();
    let good: Map<String, Value> = all
        .into_iter()
        .filter(|(k, v)| {
            let one = Map::from_iter([(k.clone(), v.clone())]);
            from_value::<Settings>(Value::Object(one)).is_ok()
        })
        .collect();
    let whole = good.len() == count;
    let mut s: Settings = from_value(Value::Object(good)).unwrap_or_default();
    s.daily_goal_hours = s.daily_goal_hours.clamp(1, 16);
    s.default_length = s.default_length.clamp(1, 600);
    s.toast_seconds = s.toast_seconds.clamp(2, 15);
    (s, whole)
}

impl Keel {
    fn load(settings_path: PathBuf) -> Self {
        let settings = match fs::read(&settings_path) {
            Ok(bytes) => {
                let (settings, whole) = read_settings(&bytes);
                if !whole {
                    // The next save writes over the file: keep what could not be read.
                    let _ = fs::copy(&settings_path, settings_path.with_extension("damaged.json"));
                }
                settings
            }
            // A first install has nothing to catch up on.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings {
                notes_seen: NOTES.into(),
                ..Settings::default()
            },
            Err(_) => Settings::default(),
        };
        let mut settings = settings.migrated();
        // Left over from a run that never finished it. The file keeps it until the next save.
        if let Some(cut_off) = settings.running_session.take() {
            settings.interrupted_sessions.push(cut_off);
        }
        keel_fs::set_day_start(settings.day_start);
        Keel {
            ticked: Mutex::new(Vec::new()),
            settings_path,
            settings: Mutex::new(settings),
            session: Mutex::new(None),
            deleted: Mutex::new(Vec::new()),
        }
    }

    fn vault(&self) -> Option<PathBuf> {
        self.settings.lock().unwrap().vault.clone()
    }

    fn set_vault(&self, vault: PathBuf) -> Result<(), String> {
        self.update(|s| s.vault = Some(vault))
    }

    /// The linked folders that can be used; a hand-edited entry that can't is skipped.
    fn links(&self) -> Vec<keel_fs::Link> {
        let mut links: Vec<keel_fs::Link> = Vec::new();
        for l in &self.settings.lock().unwrap().linked_folders {
            let name = &l.bucket;
            let fits = parse_bucket(name).is_ok_and(|s| s == [name.as_str()])
                && not_the_root(name).is_ok()
                && !links.iter().any(|o| same_name(&o.bucket, name));
            if fits && l.folder.is_absolute() {
                links.push(keel_fs::Link {
                    bucket: name.clone(),
                    folder: l.folder.clone(),
                });
            }
        }
        links
    }

    /// (name in habit files, name here) of each renamed linked list. An old name that another
    /// list has now belongs to that list.
    fn habit_names(&self, vault: &Path, buckets: &[String]) -> Vec<(String, String)> {
        let links = self.links();
        let settings = self.settings.lock().unwrap();
        settings
            .linked_folders
            .iter()
            .filter_map(|l| Some((l.habit_name.clone()?, l.bucket.clone())))
            .filter(|(saved, now)| {
                let taken = buckets.iter().chain(links.iter().map(|o| &o.bucket));
                links.iter().any(|o| o.bucket == *now)
                    && !keel_fs::clashes(vault, now)
                    && !taken.filter(|b| *b != now).any(|b| same_name(b, saved))
            })
            .collect()
    }

    /// Change the settings and save them; nothing changes if the save fails.
    fn update(&self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut settings = self.settings.lock().unwrap();
        let mut next = settings.clone();
        change(&mut next);
        if let Some(dir) = self.settings_path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        // Through a second file, so a crash or a full disk never leaves half a settings file.
        let tmp = self.settings_path.with_extension("json.tmp");
        fs::write(&tmp, json)
            .and_then(|()| fs::rename(&tmp, &self.settings_path))
            .map_err(|e| e.to_string())?;
        *settings = next;
        keel_fs::set_day_start(settings.day_start);
        Ok(())
    }
}

/// What the window shows. Tagged so the TypeScript side can switch on `screen`.
#[derive(Serialize)]
#[serde(tag = "screen", rename_all = "snake_case")]
enum Screen {
    /// First run: no vault chosen yet.
    Setup { suggested: String },
    /// The chosen folder is gone or unreadable, e.g. OneDrive has not synced it yet at sign-in.
    Missing { vault: String, reason: String },
    Today {
        vault: String,
        today: Box<TodayView>,
        conflicts: Vec<String>,
        unreadable: Vec<String>,
        read_only: bool,
        autostart: bool,
        focus: Box<Option<FocusStatus>>,
        prefs: Box<Settings>,
        /// False on Wayland, which never shows Narai the window in front.
        drift_available: bool,
        /// The clock is in its own window.
        popped_out: bool,
        /// The What's new page has not been read yet.
        notes_new: bool,
        /// The words for a day in a typed task line, and the date each means.
        due_words: Vec<(String, NaiveDate)>,
        /// The background of each small window, by `WINDOWS` name.
        backgrounds: BTreeMap<&'static str, String>,
        links: Vec<LinkView>,
    },
}

/// A linked folder as the screen shows it.
#[derive(Serialize)]
struct LinkView {
    bucket: String,
    folder: String,
    /// "ok" | "no_folder" | "no_file" | "unreadable" | "clash".
    state: &'static str,
}

/// `keel_fs::load` plus the buckets of the linked folders.
fn load_all(
    keel: &Keel,
    vault: &Path,
    since: NaiveDate,
) -> Result<(keel_fs::Snapshot, Vec<LinkView>), keel_fs::Error> {
    // Read out first: no lock is held while a slow drive answers.
    let links = keel.links();
    let mut snapshot = keel_fs::load(vault, since)?;
    let states = keel_fs::load_links(&mut snapshot, vault, &links);
    // From here on, habits name linked lists as this PC does.
    let names = keel.habit_names(vault, &snapshot.vault.buckets);
    let goals = snapshot
        .vault
        .habits
        .iter_mut()
        .filter_map(|h| h.goal.as_mut());
    for bucket in goals.filter_map(|g| g.bucket.as_mut()) {
        if let Some((_, now)) = names.iter().find(|(saved, _)| saved == bucket) {
            bucket.clone_from(now);
        }
    }
    let views = links
        .into_iter()
        .zip(states)
        .map(|(l, state)| LinkView {
            folder: shown(&l.folder),
            bucket: l.bucket,
            state: match state {
                keel_fs::LinkState::Ok => "ok",
                keel_fs::LinkState::NoFolder => "no_folder",
                keel_fs::LinkState::NoFile => "no_file",
                keel_fs::LinkState::Unreadable => "unreadable",
                keel_fs::LinkState::Clash => "clash",
            },
        })
        .collect();
    Ok((snapshot, views))
}

/// A goal as the habit file takes it: the reverse of what `load_all` does.
fn stored_goal(keel: &Keel, vault: &Path, buckets: &[String], mut goal: Goal) -> Goal {
    let names = keel.habit_names(vault, buckets);
    let found = names
        .into_iter()
        .find(|(_, now)| Some(now) == goal.bucket.as_ref());
    if let Some((saved, _)) = found {
        goal.bucket = Some(saved);
    }
    goal
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

fn build_screen(app: &AppHandle, keel: &Keel) -> Screen {
    let Some(vault) = keel.vault() else {
        return Screen::Setup {
            suggested: suggested_vault(app),
        };
    };
    if !keel.settings.lock().unwrap().waiting_sessions.is_empty() {
        log_waiting(keel);
    }
    let today = keel_fs::today();
    // Never create a vault here: a missing folder at sign-in is usually sync still starting, and
    // an empty vault created now would later conflict with the real one.
    match load_all(keel, &vault, history_start(today)) {
        Err(e) => Screen::Missing {
            vault: shown(&vault),
            reason: e.to_string(),
        },
        Ok((s, links)) => {
            goals::announce(app);
            // Narai can die between writing the note and forgetting the session: nothing to ask then.
            let in_note = |w: &WaitingSession| {
                let day = parse_iso_date(&w.date);
                let log = s.vault.days.iter().find(|d| Some(d.date) == day);
                log.is_some_and(|d| already_logged(&d.focus, w))
            };
            let interrupted = keel.settings.lock().unwrap().interrupted_sessions.clone();
            if interrupted.iter().any(in_note) {
                let _ = keel.update(|set| set.interrupted_sessions.retain(|w| !in_note(w)));
            }
            let mut view = today_view(&s.vault, today);
            {
                let set = keel.settings.lock().unwrap();
                in_order(&mut view.habits, &set.habit_order);
                view.buckets = bucket_tree_order(&view.buckets, &set.bucket_order);
            }
            // The pill follows every change the dashboard sees, edits and other devices included.
            let _ = app.emit_to(PILL, "logged-today", ());
            let _ = app.emit_to(TIMER, "logged-today", ());
            // A bucket that was renamed or deleted since it was saved falls back to none.
            let saved = keel.settings.lock().unwrap().current_bucket.clone();
            if known_bucket(saved.clone(), &view.buckets) != saved {
                let _ = keel.update(|s| s.current_bucket = None);
            }
            let prefs = keel.settings.lock().unwrap().clone();
            Screen::Today {
                notes_new: prefs.notes_seen != NOTES,
                backgrounds: prefs.backgrounds(),
                due_words: due_words(today),
                vault: shown(&vault),
                today: Box::new(view),
                conflicts: s.conflicts,
                unreadable: s.unreadable,
                read_only: s.read_only,
                autostart: app.autolaunch().is_enabled().unwrap_or(false),
                focus: Box::new(
                    keel.session
                        .lock()
                        .unwrap()
                        .as_ref()
                        .map(|s| s.status(Instant::now())),
                ),
                prefs: Box::new(prefs),
                drift_available: focus::drift_available(),
                popped_out: app.get_webview_window(TIMER).is_some(),
                links,
            }
        }
    }
}

/// The saved bucket if it still exists ("" = root Tasks always does), else None.
fn known_bucket(b: Option<String>, buckets: &[String]) -> Option<String> {
    b.filter(|b| b.is_empty() || buckets.contains(b))
}

/// OneDrive ships with Windows, so a vault there syncs for free with no server of ours.
fn suggested_vault(app: &AppHandle) -> String {
    let base = std::env::var_os("OneDrive")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| app.path().document_dir().ok())
        .unwrap_or_default();
    shown(&base.join("Narai"))
}

/// Load the vault for a write, refusing one this build must only read.
fn writable_vault(keel: &Keel) -> Result<(PathBuf, keel_fs::Snapshot), String> {
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let (snapshot, _) =
        load_all(keel, &vault, history_start(keel_fs::today())).map_err(|e| e.to_string())?;
    if snapshot.read_only {
        return Err(
            "This vault was written by a newer Narai, so this version only reads it.".into(),
        );
    }
    Ok((vault, snapshot))
}

/// The What's new page was closed with one of its own buttons.
#[tauri::command]
fn notes_read(keel: State<Keel>) -> Result<(), String> {
    keel.update(|s| s.notes_seen = NOTES.into())
}

#[tauri::command]
fn screen(app: AppHandle, keel: State<Keel>) -> Screen {
    build_screen(&app, &keel)
}

/// The saved look, read by every window as it loads (`theme.ts`).
#[tauri::command]
fn appearance(keel: State<Keel>) -> Appearance {
    Appearance::of(&keel.settings.lock().unwrap())
}

/// Show the window once the page has painted, so it never flashes white.
#[tauri::command]
fn ready(window: WebviewWindow, keel: State<Keel>) {
    if window.label() == "main" {
        let size = keel.settings.lock().unwrap().text_size;
        // A hand-edited size falls back to normal.
        let size = if TEXT_SIZES.contains(&size) {
            size
        } else {
            100
        };
        let _ = window.set_zoom(f64::from(size) / 100.0);
    }
    let _ = window.show();
    let _ = window.set_focus();
    reassert_on_top(window.app_handle());
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let picked = app.dialog().file().blocking_pick_folder()?;
    picked.into_path().ok().map(|p| shown(&p))
}

/// Make `path` the vault. The user chose it for Narai, so creating `habits/` there is expected.
#[tauri::command]
fn use_vault(
    app: AppHandle,
    keel: State<Keel>,
    path: String,
    autostart: bool,
) -> Result<Screen, String> {
    let path = PathBuf::from(path.trim());
    keel_fs::create_vault(&path).map_err(|e| e.to_string())?;
    keel_fs::load(&path, keel_fs::today()).map_err(|e| e.to_string())?;
    keel.set_vault(path)?;
    toggle_autostart(&app, autostart)?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn set_habit(
    app: AppHandle,
    keel: State<Keel>,
    date: String,
    name: String,
    done: bool,
) -> Result<Screen, String> {
    let today = keel_fs::today();
    if parse_iso_date(&date) != Some(today) {
        return Err(DAY_CHANGED.into());
    }
    tick_habit(&keel, today, &name, done)?;
    Ok(build_screen(&app, &keel))
}

fn tick_habit(keel: &Keel, today: NaiveDate, name: &str, done: bool) -> Result<(), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let path = vault.join("daily").join(format!("{today}.md"));
    keel_fs::edit(&path, Some(&edits::new_daily_file(today)), |text| {
        edits::set_habit_done_among(text, name, done, &snapshot.vault.habits)
    })
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Add `delta` milli to today's count of the counter `slug`. Returns a title like
/// "Water: 1.5 glasses" and the new count in milli. Shared by the command and the shortcuts.
fn bump_today(keel: &Keel, slug: &str, delta: i64) -> Result<(String, u64), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let counter = snapshot
        .vault
        .counters
        .iter()
        .find(|c| c.slug == slug)
        .ok_or("Unknown counter.")?;
    let today = keel_fs::today();
    goals::bump(keel, &vault, &snapshot.vault, today, counter, delta)?;
    let before = snapshot
        .vault
        .days
        .iter()
        .find(|d| d.date == today)
        .map_or(0, |log| counters::count_on(log, counter));
    let now = (before as i128 + delta as i128).max(0) as u64;
    let mut title = format!("{}: {}", counter.name, counters::format_amount(now));
    if let Some(unit) = counter.unit.as_deref() {
        title = format!("{title} {unit}");
    }
    Ok((title, now))
}

#[tauri::command]
fn counter_bump(
    app: AppHandle,
    keel: State<Keel>,
    date: String,
    slug: String,
    delta: i64,
) -> Result<Screen, String> {
    if parse_iso_date(&date) != Some(keel_fs::today()) {
        return Err(DAY_CHANGED.into());
    }
    bump_today(&keel, &slug, delta)?;
    Ok(build_screen(&app, &keel))
}

/// Parse an amount field: plain numbers only, never zero.
fn amount_field(v: &str) -> Result<u64, String> {
    counters::parse_amount(v)
        .filter(|n| *n > 0)
        .ok_or_else(|| "Write amounts as plain numbers above 0, like 1, 2.5 or 250.".to_string())
}

/// Create a counter (`slug` is `None`) or apply the form to an existing one.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_counter(
    app: AppHandle,
    keel: State<Keel>,
    slug: Option<String>,
    name: String,
    unit: Option<String>,
    step: Option<String>,
    quick: Vec<String>,
    target: Option<String>,
) -> Result<Screen, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A counter needs a name.".into());
    }
    if !counters::name_reads_back(&name) {
        return Err(
            "A counter name can't have a number right after a colon. Leave out the colon.".into(),
        );
    }
    let (vault, snapshot) = writable_vault(&keel)?;
    fn blank(v: &Option<String>) -> Option<&str> {
        v.as_deref().map(str::trim).filter(|v| !v.is_empty())
    }
    let fields = edits::CounterFields {
        name,
        unit,
        step: blank(&step).map(amount_field).transpose()?,
        quick: quick
            .iter()
            .map(|q| q.trim())
            .filter(|q| !q.is_empty())
            .map(amount_field)
            .collect::<Result<_, _>>()?,
        target: blank(&target).map(amount_field).transpose()?,
        created: keel_fs::today(),
    };
    if snapshot
        .vault
        .counters
        .iter()
        .filter(|c| Some(&c.slug) != slug.as_ref())
        .any(|c| counters::matches(c, &fields.name))
    {
        return Err(format!(
            "Another counter is already called \u{201c}{}\u{201d}.",
            fields.name
        ));
    }
    let timed = |h: &&Habit| h.goal.as_ref().is_some_and(|g| g.bucket.is_some());
    let same = |name: &String| name.trim().to_lowercase() == fields.name.to_lowercase();
    if let Some(h) = snapshot
        .vault
        .habits
        .iter()
        .filter(timed)
        .find(|h| same(&h.name) || h.aliases.iter().any(same))
    {
        return Err(format!(
            "The habit {} keeps its minutes under that name. Give the counter another one.",
            h.name
        ));
    }
    let dir = vault.join("counters");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    match slug {
        Some(slug) => {
            keel_fs::edit(&habit_path(&dir, &slug)?, None, |t| {
                edits::update_counter_file(t, &fields)
            })
            .map_err(|e| e.to_string())?;
        }
        None => {
            let text = edits::new_counter_file(&fields);
            let mut taken: Vec<String> = snapshot
                .vault
                .counters
                .iter()
                .map(|c| c.slug.clone())
                .collect();
            // A file already at the chosen name is never overwritten.
            loop {
                let slug = edits::habit_slug(&fields.name, &taken);
                let wrote =
                    keel_fs::edit(&dir.join(format!("{slug}.md")), Some(""), |t| EditResult {
                        changed: t.is_empty(),
                        text: if t.is_empty() {
                            text.clone()
                        } else {
                            t.to_string()
                        },
                    })
                    .map_err(|e| e.to_string())?;
                if wrote {
                    break;
                }
                taken.push(slug);
            }
        }
    }
    Ok(build_screen(&app, &keel))
}

/// Delete the counter file and its shortcuts. Daily lines stay.
#[tauri::command]
fn delete_counter(app: AppHandle, keel: State<Keel>, slug: String) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let path = habit_path(&vault.join("counters"), &slug)?;
    keel_fs::delete_file(&path).map_err(|e| e.to_string())?;
    keel.update(|s| {
        s.counter_shortcuts.retain(|k| k.counter != slug);
    })?;
    let _ = app.global_shortcut().unregister_all();
    register_shortcuts(&app);
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn add_task(
    app: AppHandle,
    keel: State<Keel>,
    text: String,
    due: Option<String>,
    bucket: Option<String>,
) -> Result<Screen, String> {
    new_task(&keel, &text, due.as_deref(), bucket.as_deref())?;
    Ok(build_screen(&app, &keel))
}

fn new_task(
    keel: &Keel,
    text: &str,
    due: Option<&str>,
    bucket: Option<&str>,
) -> Result<(), String> {
    named_task(text)?;
    let (vault, snapshot) = writable_vault(keel)?;
    let due = match due.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => Some(parse_iso_date(d).ok_or("Due dates are written YYYY-MM-DD.")?),
        None => None,
    };
    let (path, initial) = bucket_target(&keel.links(), &vault, bucket)?;
    keel_fs::edit(&path, initial.as_deref(), |file| {
        edits::append_task(file, text, due, snapshot.config.due_format)
    })
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// The file of a bucket (`None` or "" = `tasks.md`) and what a new one starts with. A linked file is
/// never created by a write, so it has no starting text.
fn bucket_target(
    links: &[keel_fs::Link],
    vault: &Path,
    bucket: Option<&str>,
) -> Result<(PathBuf, Option<String>), String> {
    let segs = parse_bucket(bucket.unwrap_or(""))?;
    if let Some(link) = segs.first().and_then(|name| linked(links, vault, name)) {
        if segs.len() > 1 {
            return Err(NO_BUCKETS_IN_LINK.into());
        }
        return match keel_fs::link_state(vault, link) {
            keel_fs::LinkState::Ok => Ok((link.folder.join(keel_fs::LINKED_FILE), None)),
            state => Err(refusal(state, &link.folder)),
        };
    }
    let initial = if segs.is_empty() {
        TASKS_FILE.to_string()
    } else {
        new_bucket_file(&segs)
    };
    Ok((vault.join(bucket_file(&segs)), Some(initial)))
}

/// The link behind the top level bucket `name`, unless the vault's own bucket has taken the name.
fn linked<'a>(links: &'a [keel_fs::Link], vault: &Path, name: &str) -> Option<&'a keel_fs::Link> {
    links
        .iter()
        .find(|l| l.bucket == name && !keel_fs::clashes(vault, name))
}

/// Why nothing can be written to a linked folder in this state.
fn refusal(state: keel_fs::LinkState, folder: &Path) -> String {
    match state {
        keel_fs::LinkState::NoFolder => {
            format!(
                "The folder {} isn't there. Nothing was changed.",
                shown(folder)
            )
        }
        keel_fs::LinkState::NoFile => format!(
            "There's no narai.md in {}. Nothing was changed.",
            shown(folder)
        ),
        _ => format!(
            "{} can't be read, so nothing was changed.",
            shown(&folder.join(keel_fs::LINKED_FILE))
        ),
    }
}

/// Bucket names that are the same file on Windows.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn already_a_bucket(name: &str) -> String {
    format!("There's already a list called {name}.")
}

/// True when bucket `to` sits below bucket `from`.
/// "Tasks" is what the screen calls the tasks with no bucket; a second one would be confusing.
fn not_the_root(path: &str) -> Result<(), String> {
    if path.eq_ignore_ascii_case("tasks") {
        return Err("Tasks is already the name for tasks with no list.".into());
    }
    Ok(())
}

/// Where a saved bucket path points after `from` was renamed or moved to `to`.
fn after_rename(saved: &str, from: &str, to: &str) -> String {
    if saved == from || inside(from, saved) {
        format!("{to}{}", &saved[from.len()..])
    } else {
        saved.to_string()
    }
}

/// Refuse a task that is nothing but a due date: it would show as a blank row.
fn named_task(text: &str) -> Result<(), String> {
    if !text.trim().is_empty() && extract_due(text).0.is_empty() {
        return Err("Give the task a name, not only a date.".into());
    }
    Ok(())
}

fn inside(from: &str, to: &str) -> bool {
    to.starts_with(&format!("{from}/"))
}

#[tauri::command]
fn create_bucket(app: AppHandle, keel: State<Keel>, path: String) -> Result<Screen, String> {
    make_bucket(&keel, &path)?;
    Ok(build_screen(&app, &keel))
}

fn make_bucket(keel: &Keel, path: &str) -> Result<(), String> {
    let (vault, _) = writable_vault(keel)?;
    let segs = parse_bucket(path)?;
    if segs.is_empty() {
        return Err("Name the list first.".into());
    }
    not_the_root(&segs.join("/"))?;
    let links = keel.links();
    let taken = links
        .iter()
        .find(|l| same_name(&l.bucket, &segs[0]) && !keel_fs::clashes(&vault, &l.bucket));
    if let Some(link) = taken {
        return Err(if segs.len() > 1 {
            NO_BUCKETS_IN_LINK.into()
        } else {
            already_a_bucket(&link.bucket)
        });
    }
    let (file, initial) = bucket_target(&links, &vault, Some(path))?;
    let initial = initial.unwrap_or_default();
    if !keel_fs::create_file(&file, &initial).map_err(|e| e.to_string())? {
        return Err(format!("There's already a list called {}.", path.trim()));
    }
    Ok(())
}

#[tauri::command]
fn rename_bucket(
    app: AppHandle,
    keel: State<Keel>,
    from: String,
    to: String,
) -> Result<Screen, String> {
    move_bucket(&keel, &from, &to)?;
    Ok(build_screen(&app, &keel))
}

/// Rename or move a bucket on disk, and everything saved that names it.
fn move_bucket(keel: &Keel, from: &str, to: &str) -> Result<(), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let from = parse_bucket(from)?.join("/");
    let to = parse_bucket(to)?.join("/");
    if from.is_empty() || to.is_empty() {
        return Err("Name the list first.".into());
    }
    not_the_root(&to)?;
    if inside(&from, &to) {
        return Err("A list can't go inside itself.".into());
    }
    if from != to {
        let links = keel.links();
        // A linked bucket is renamed in the settings only: nothing moves on disk.
        let ours = linked(&links, &vault, &from).is_some();
        if ours {
            if to.contains('/') {
                return Err("A linked folder stays at the top level.".into());
            }
            let others = snapshot
                .vault
                .buckets
                .iter()
                .chain(links.iter().map(|l| &l.bucket));
            if others.filter(|b| **b != from).any(|b| same_name(b, &to))
                || keel_fs::clashes(&vault, &to)
            {
                return Err(already_a_bucket(&to));
            }
        } else {
            let top = to.split('/').next().unwrap_or(&to);
            if links
                .iter()
                .any(|l| same_name(&l.bucket, top) && !keel_fs::clashes(&vault, &l.bucket))
            {
                return Err(if top == to {
                    already_a_bucket(&to)
                } else {
                    NO_BUCKETS_IN_LINK.into()
                });
            }
            keel_fs::rename_bucket(&vault.join("tasks"), &from, &to).map_err(|e| match e {
                keel_fs::Error::Exists(_) => already_a_bucket(&to),
                e => e.to_string(),
            })?;
        }
        let moved = |b: &str| after_rename(b, &from, &to);
        if let Some(s) = keel.session.lock().unwrap().as_mut() {
            s.bucket = s.bucket.as_deref().map(moved);
        }
        keel.update(|s| {
            for l in &mut s.linked_folders {
                if ours && l.bucket == from {
                    let known = l.habit_name.take().unwrap_or_else(|| from.clone());
                    l.habit_name = Some(known).filter(|n| *n != to);
                    l.bucket.clone_from(&to);
                }
            }
            s.current_bucket = s.current_bucket.as_deref().map(moved);
            for b in s.priority_buckets.iter_mut().chain(&mut s.bucket_order) {
                *b = moved(b);
            }
            let sessions = s
                .waiting_sessions
                .iter_mut()
                .chain(&mut s.interrupted_sessions)
                .chain(&mut s.running_session);
            for w in sessions {
                w.bucket = w.bucket.as_deref().map(moved);
            }
            for w in &mut s.session_buckets {
                w.bucket = moved(&w.bucket);
            }
        })?;
        // A linked list's name is this PC's alone: the habit files, which sync, stay as they are.
        if !ours {
            goals::follow_rename(&vault, &snapshot.vault.habits, &from, &to)?;
        }
    }
    Ok(())
}

/// Make `path` child number `index` of `parent` ("" = top level), moving it there first if need be.
#[tauri::command]
fn reorder_bucket(
    app: AppHandle,
    keel: State<Keel>,
    path: String,
    parent: String,
    index: usize,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let path = parse_bucket(&path)?.join("/");
    let parent = parse_bucket(&parent)?.join("/");
    let today = keel_fs::today();
    let (loaded, _) = load_all(&keel, &vault, history_start(today)).map_err(|e| e.to_string())?;
    let buckets = loaded.vault.buckets;
    if !buckets.contains(&path) || !(parent.is_empty() || buckets.contains(&parent)) {
        return Err("That list isn't there any more.".into());
    }
    if parent == path || inside(&path, &parent) {
        return Err("A list can't go inside itself.".into());
    }
    let leaf = path.rsplit('/').next().unwrap_or(&path);
    let to = if parent.is_empty() {
        leaf.to_string()
    } else {
        format!("{parent}/{leaf}")
    };
    if to != path {
        move_bucket(&keel, &path, &to)?;
    }
    let buckets: Vec<String> = buckets
        .iter()
        .map(|b| after_rename(b, &path, &to))
        .collect();
    keel.update(|s| s.bucket_order = placed(&buckets, &s.bucket_order, &to, index))?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn delete_bucket(app: AppHandle, keel: State<Keel>, path: String) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let mut segs = parse_bucket(&path)?;
    if segs.is_empty() {
        return Err("Name the list first.".into());
    }
    let links = keel.links();
    if linked(&links, &vault, &segs.join("/")).is_some() {
        return Err("Unlink it instead.".into());
    }
    let dir = vault.join("tasks").join(segs.join("/"));
    let file = vault.join(bucket_file(&segs));
    let gone = segs.join("/");
    segs.pop();
    // Never a linked folder: a vault bucket inside its name would be a clash.
    let (parent, initial) = bucket_target(&links, &vault, Some(&segs.join("/")))?;
    let initial = initial.unwrap_or_default();
    keel_fs::delete_bucket(&file, &dir, &parent, &initial).map_err(|e| match e {
        keel_fs::Error::NotEmpty(p) if p == dir => {
            format!("Move or delete the lists inside {path} first.")
        }
        keel_fs::Error::NotEmpty(_) => {
            format!("{path} has notes Narai can't move. Edit its file first.")
        }
        keel_fs::Error::KeptChanging(_) => format!(
            "{path} changed while deleting it; its tasks were copied up, so check for doubles."
        ),
        e => e.to_string(),
    })?;
    keel.update(|s| s.bucket_order.retain(|b| *b != gone && !inside(&gone, b)))?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn move_task(
    app: AppHandle,
    keel: State<Keel>,
    bucket: Option<String>,
    line: usize,
    raw_text: String,
    to: Option<String>,
    index: Option<usize>,
) -> Result<Screen, String> {
    move_to(
        &keel,
        bucket.as_deref(),
        line,
        &raw_text,
        to.as_deref(),
        index,
    )?;
    Ok(build_screen(&app, &keel))
}

fn move_to(
    keel: &Keel,
    bucket: Option<&str>,
    line: usize,
    raw_text: &str,
    to: Option<&str>,
    index: Option<usize>,
) -> Result<(), String> {
    let (vault, _) = writable_vault(keel)?;
    let links = keel.links();
    let (source, _) = bucket_target(&links, &vault, bucket)?;
    let (target, initial) = bucket_target(&links, &vault, to)?;
    if source != target {
        let initial = initial.as_deref();
        keel_fs::move_task_at(&source, line, raw_text, &target, initial, index).map_err(
            |e| match e {
                keel_fs::MoveError::Gone => TASK_MOVED.to_string(),
                keel_fs::MoveError::Failed(e) => e.to_string(),
                keel_fs::MoveError::Copied(e) => format!(
                    "Copied the task to {} but couldn't remove it from {}: {e}",
                    to.unwrap_or("Tasks"),
                    bucket.unwrap_or("Tasks")
                ),
            },
        )?;
    } else if let Some(index) = index {
        edit_task(keel, bucket, line, raw_text, |file, i| {
            edits::move_entry(file, i, index)
        })?;
    }
    Ok(())
}

#[tauri::command]
fn reorder_task(
    app: AppHandle,
    keel: State<Keel>,
    bucket: Option<String>,
    line: usize,
    raw_text: String,
    to_index: usize,
) -> Result<Screen, String> {
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::move_entry(file, i, to_index)
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn set_task_due(
    app: AppHandle,
    keel: State<Keel>,
    bucket: Option<String>,
    line: usize,
    raw_text: String,
    due: Option<String>,
) -> Result<Screen, String> {
    let (_, snapshot) = writable_vault(&keel)?;
    let due = match due.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => Some(parse_iso_date(d).ok_or("Due dates are written YYYY-MM-DD.")?),
        None => None,
    };
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::set_task_due(file, i, due, snapshot.config.due_format)
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn reorder_step(
    app: AppHandle,
    keel: State<Keel>,
    bucket: Option<String>,
    line: usize,
    raw_text: String,
    step: String,
    to_index: usize,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let (path, _) = bucket_target(&keel.links(), &vault, bucket.as_deref())?;
    let mut gone = false;
    keel_fs::edit(&path, None, |file| {
        let at = edits::locate_task(file, line, &raw_text)
            .zip(edits::locate_step(file, line, &raw_text, &step));
        match at {
            Some((task, step_line)) => edits::move_step(file, task, step_line, to_index),
            None => {
                gone = true;
                EditResult {
                    text: file.to_string(),
                    changed: false,
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;
    if gone {
        return Err(TASK_MOVED.into());
    }
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn set_task(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    done: bool,
    bucket: Option<String>,
) -> Result<Screen, String> {
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::set_task_done(file, i, done)
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn rename_task(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    text: String,
    bucket: Option<String>,
) -> Result<Screen, String> {
    named_task(&text)?;
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::set_task_text(file, i, &text)
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn delete_task(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    bucket: Option<String>,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let (path, _) = bucket_target(&keel.links(), &vault, bucket.as_deref())?;
    let undo = std::cell::RefCell::new(None);
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        let done = edits::remove_task(file, i);
        *undo.borrow_mut() = Some(Deleted {
            path: path.clone(),
            raw_text: raw_text.clone(),
            before: file.to_string(),
            after: done.text.clone(),
            entry: edits::task_entry(file, i),
        });
        done
    })?;
    if let Some(d) = undo.into_inner() {
        let mut deleted = keel.deleted.lock().unwrap();
        deleted.push(d);
        if deleted.len() > 20 {
            deleted.remove(0);
        }
    }
    Ok(build_screen(&app, &keel))
}

/// Put a task deleted since Narai started back where it was.
#[tauri::command]
fn undelete_task(
    app: AppHandle,
    keel: State<Keel>,
    raw_text: String,
    bucket: Option<String>,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let (path, initial) = bucket_target(&keel.links(), &vault, bucket.as_deref())?;
    let mut deleted = keel.deleted.lock().unwrap();
    let at = deleted
        .iter()
        .rposition(|d| d.path == path && d.raw_text == raw_text)
        .ok_or("That task can't be brought back any more.")?;
    keel_fs::edit(&path, initial.as_deref(), |file| deleted[at].restore(file))
        .map_err(|e| e.to_string())?;
    deleted.remove(at);
    drop(deleted);
    Ok(build_screen(&app, &keel))
}

/// Apply `change` to the task the view showed, wherever it is now (see `locate_task`).
fn edit_task(
    keel: &Keel,
    bucket: Option<&str>,
    line: usize,
    raw_text: &str,
    change: impl Fn(&str, usize) -> EditResult,
) -> Result<(), String> {
    let (vault, _) = writable_vault(keel)?;
    let (path, _) = bucket_target(&keel.links(), &vault, bucket)?;
    let mut gone = false;
    keel_fs::edit(&path, None, |file| {
        match edits::locate_task(file, line, raw_text) {
            Some(i) => change(file, i),
            None => {
                gone = true;
                EditResult {
                    text: file.to_string(),
                    changed: false,
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;
    if gone { Err(TASK_MOVED.into()) } else { Ok(()) }
}

#[tauri::command]
fn set_autostart(app: AppHandle, keel: State<Keel>, enabled: bool) -> Result<Screen, String> {
    toggle_autostart(&app, enabled)?;
    Ok(build_screen(&app, &keel))
}

fn toggle_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(|e| e.to_string())?;
    app.state::<Keel>().update(|s| s.autostart = enabled)
}

#[tauri::command]
fn open_vault(app: AppHandle, keel: State<Keel>) -> Result<(), String> {
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    app.opener()
        .open_path(shown(&vault), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Download one iCal feed. HTTPS only (`webcal://` is the same address over HTTPS).
fn fetch_calendar(url: &str) -> Result<String, String> {
    let url = match url.strip_prefix("webcal://") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    };
    if !url.starts_with("https://") {
        return Err("Calendar feeds must be https:// addresses.".into());
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(true)
        .build();
    ureq::Agent::new_with_config(config)
        .get(&url)
        .call()
        .map_err(|_| "Couldn't reach the calendar.".to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|_| "Couldn't read the calendar.".to_string())
}

/// Each feed's last good events and the day they were for, so a failed fetch still shows something.
type CachedFeed = (String, NaiveDate, Vec<keel_core::ical::Event>);
static CALENDAR_CACHE: Mutex<Vec<CachedFeed>> = Mutex::new(Vec::new());

#[tauri::command]
fn calendar_add(app: AppHandle, keel: State<Keel>, url: String) -> Result<Screen, String> {
    let url = url.trim().to_string();
    let ok = url.starts_with("https://") || url.starts_with("webcal://");
    if !ok || url.len() > 2000 || url.contains(char::is_whitespace) {
        return Err("Paste the calendar's secret address, starting with https://.".into());
    }
    keel.update(|s| {
        if !s.calendars.contains(&url) {
            s.calendars.push(url);
        }
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn calendar_remove(app: AppHandle, keel: State<Keel>, url: String) -> Result<Screen, String> {
    keel.update(|s| s.calendars.retain(|u| *u != url))?;
    Ok(build_screen(&app, &keel))
}

/// The key of one shortcut action: "timer", "pause", "quickadd", "now", or `counter+:<slug>` /
/// `counter-:<slug>` (the entry is created when missing).
fn shortcut_slot<'a>(s: &'a mut Settings, action: &str) -> Option<&'a mut String> {
    match action {
        "timer" => Some(&mut s.shortcut_timer),
        "pause" => Some(&mut s.shortcut_pause),
        "quickadd" => Some(&mut s.shortcut_quickadd),
        "now" => Some(&mut s.shortcut_now),
        "prompt" => Some(&mut s.shortcut_prompt),
        "speak" => Some(&mut s.shortcut_speak),
        _ => {
            let (add, slug) = match (
                action.strip_prefix("counter+:"),
                action.strip_prefix("counter-:"),
            ) {
                (Some(slug), _) => (true, slug),
                (_, Some(slug)) => (false, slug),
                _ => return None,
            };
            let at = match s.counter_shortcuts.iter().position(|k| k.counter == slug) {
                Some(at) => at,
                None => {
                    s.counter_shortcuts.push(CounterKeys {
                        counter: slug.into(),
                        ..Default::default()
                    });
                    s.counter_shortcuts.len() - 1
                }
            };
            let keys = &mut s.counter_shortcuts[at];
            Some(if add { &mut keys.add } else { &mut keys.remove })
        }
    }
}

/// Every shortcut action there is, counters included.
fn all_actions(s: &Settings) -> Vec<String> {
    let mut all: Vec<String> = ["timer", "pause", "quickadd", "now", "prompt", "speak"]
        .map(String::from)
        .into();
    for k in &s.counter_shortcuts {
        all.push(format!("counter+:{}", k.counter));
        all.push(format!("counter-:{}", k.counter));
    }
    all
}

/// Change one system-wide shortcut ("" turns it off) and re-register all of them. When the new
/// keys can't be registered (another app holds them), the old keys come back.
#[tauri::command]
fn set_shortcut(
    app: AppHandle,
    keel: State<Keel>,
    action: String,
    accel: String,
) -> Result<Screen, String> {
    assign_shortcut(&app, &keel, &action, &accel)?;
    Ok(build_screen(&app, &keel))
}

fn assign_shortcut(app: &AppHandle, keel: &Keel, action: &str, accel: &str) -> Result<(), String> {
    let accel = accel.trim().to_string();
    if !accel.is_empty()
        && accel
            .parse::<tauri_plugin_global_shortcut::Shortcut>()
            .is_err()
    {
        return Err(format!("{accel} is not a shortcut Narai can use."));
    }
    let old = {
        let mut s = keel.settings.lock().unwrap().clone();
        let taken = all_actions(&s).iter().any(|a| {
            a != action
                && !accel.is_empty()
                && shortcut_slot(&mut s, a).is_some_and(|cur| cur.eq_ignore_ascii_case(&accel))
        });
        if taken {
            return Err(format!(
                "{accel} is already used by another Narai shortcut."
            ));
        }
        shortcut_slot(&mut s, action)
            .ok_or("Unknown shortcut.")?
            .clone()
    };
    let swap = |to: &str| -> Result<Vec<String>, String> {
        keel.update(|s| {
            if let Some(v) = shortcut_slot(s, action) {
                *v = to.to_string();
            }
        })?;
        let _ = app.global_shortcut().unregister_all();
        Ok(register_shortcuts(app))
    };
    let failed = swap(&accel)?;
    if failed.iter().any(|m| m.contains(&format!(" {accel} "))) {
        swap(&old)?;
        return Err(format!(
            "{accel} could not be registered (another app may already use it). Kept {}.",
            if old.is_empty() { "it off" } else { &old }
        ));
    }
    Ok(())
}

/// Speech came or went, and its shortcut with it.
#[cfg(windows)]
fn register_again(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    report_shortcut_failures(app, register_shortcuts(app));
}

/// Today's events from every saved feed and the connected Google account. Never fails: when one
/// can't be read, its last good events come back with `offline: true`.
#[tauri::command]
async fn calendar_today(app: AppHandle) -> serde_json::Value {
    let urls = app
        .state::<Keel>()
        .settings
        .lock()
        .unwrap()
        .calendars
        .clone();
    let today = keel_fs::today();
    let offset = keel_fs::utc_offset_minutes();
    let (events, offline, google_ended) = tauri::async_runtime::spawn_blocking(move || {
        CALENDAR_CACHE
            .lock()
            .unwrap()
            .retain(|(u, ..)| urls.contains(u));
        let mut events = Vec::new();
        let mut offline = false;
        for url in &urls {
            // Fetch outside the lock; a failing feed falls back to its own last good events only.
            let fresh =
                fetch_calendar(url).map(|ics| keel_core::ical::events_on(&ics, today, offset));
            let mut cache = CALENDAR_CACHE.lock().unwrap();
            match fresh {
                Ok(found) => {
                    cache.retain(|(u, ..)| u != url);
                    cache.push((url.clone(), today, found.clone()));
                    events.extend(found);
                }
                Err(_) => {
                    offline = true;
                    if let Some((.., old)) =
                        cache.iter().find(|(u, day, _)| u == url && *day == today)
                    {
                        events.extend(old.iter().cloned());
                    }
                }
            }
        }
        let google = google::events(&app);
        events.extend(google.events);
        offline |= google.offline;
        events.sort_by(|a, b| (a.start_minute, &a.title).cmp(&(b.start_minute, &b.title)));
        (events, offline, google.ended)
    })
    .await
    .unwrap_or_else(|_| (Vec::new(), true, false));
    serde_json::json!({
        "events": events.iter().map(|e| serde_json::json!({
            "start": e.start_minute, "end": e.end_minute, "title": e.title,
        })).collect::<Vec<_>>(),
        "offline": offline,
        "google_ended": google_ended,
    })
}

/// Only ever run by the "Check for updates" button: one request to GitHub, off the main thread.
#[tauri::command]
async fn check_updates(app: AppHandle) -> Result<update::Update, String> {
    let installed = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || update::check(&installed))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn download_update(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(update::DOWNLOAD, None::<&str>)
        .map_err(|e| e.to_string())
}

/// The website's form in the browser, with the kind, the version and the system filled in. Narai
/// itself sends nothing.
#[tauri::command]
fn open_feedback(app: AppHandle, bug: bool) -> Result<(), String> {
    app.opener()
        .open_url(feedback_url(bug), None::<&str>)
        .map_err(|_| "Couldn't open your browser.".to_string())
}

fn feedback_url(bug: bool) -> String {
    let kind = if bug { "bug" } else { "suggestion" };
    let os = if cfg!(windows) { "Windows" } else { "Linux" };
    let version = env!("CARGO_PKG_VERSION");
    format!("https://narai-orpin.vercel.app/feedback.html?kind={kind}&version={version}&os={os}")
}

/// The last 30 days: habit consistency and lock-in time (never streaks).
#[tauri::command]
fn habit_history(keel: State<Keel>, weeks: u32) -> Result<Vec<DayHabits>, String> {
    if !(1..=53).contains(&weeks) {
        return Err("Pick 1 to 53 weeks.".into());
    }
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let today = keel_fs::today();
    let days = weeks * 7;
    let since = keel_core::dates::add_days(today, 1 - days as i64);
    let snapshot = keel_fs::load(&vault, since).map_err(|e| e.to_string())?;
    Ok(keel_core::vault::habit_history(
        &snapshot.vault,
        today,
        days,
    ))
}

#[tauri::command]
fn get_stats(keel: State<Keel>) -> Result<Stats, String> {
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let today = keel_fs::today();
    let snapshot = keel_fs::load(&vault, history_start(today)).map_err(|e| e.to_string())?;
    Ok(stats(&snapshot.vault, today))
}

/// A habit as the habit form shows it.
#[derive(Serialize)]
struct HabitItem {
    slug: String,
    name: String,
    identity: Option<String>,
    minimum: Option<String>,
    time: Option<String>,
    /// `None` means every day.
    days: Option<Vec<&'static str>>,
    cue: Option<String>,
    archived: bool,
    /// The target as the form shows it; the three below are only read with one.
    target: Option<String>,
    unit: Option<String>,
    counter: Option<String>,
    bucket: Option<String>,
}

#[tauri::command]
fn habits(keel: State<Keel>) -> Result<Vec<HabitItem>, String> {
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let (snapshot, _) = load_all(&keel, &vault, keel_fs::today()).map_err(|e| e.to_string())?;
    let name_of = |day: &Weekday| {
        WEEKDAYS
            .iter()
            .find(|(d, _)| d == day)
            .map(|(_, n)| *n)
            .unwrap()
    };
    Ok(snapshot
        .vault
        .habits
        .into_iter()
        .map(|h| HabitItem {
            target: h.goal.as_ref().map(|g| counters::format_amount(g.target)),
            unit: h.goal.as_ref().and_then(|g| g.unit.clone()),
            counter: h.goal.as_ref().and_then(|g| g.counter.clone()),
            bucket: h.goal.as_ref().and_then(|g| g.bucket.clone()),
            days: match &h.schedule {
                Schedule::Daily => None,
                Schedule::Days(days) => Some(days.iter().map(name_of).collect()),
            },
            slug: h.slug,
            name: h.name,
            identity: h.identity,
            minimum: h.minimum,
            time: h.time,
            cue: h.cue,
            archived: h.archived,
        })
        .collect())
}

/// Weekday names from the page; any name that isn't a weekday is an error, never dropped.
fn parse_days(days: Option<Vec<String>>) -> Result<Option<Vec<Weekday>>, String> {
    let Some(names) = days else { return Ok(None) };
    if names.is_empty() {
        return Err("Pick at least one day, or choose Every day.".into());
    }
    names
        .iter()
        .map(|n| parse_weekday(n).ok_or_else(|| format!("Unknown weekday: {n}.")))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

/// Create a habit (`slug` is `None`) or apply the form to an existing one.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_habit(
    app: AppHandle,
    keel: State<Keel>,
    slug: Option<String>,
    name: String,
    identity: Option<String>,
    minimum: Option<String>,
    time: Option<String>,
    cue: Option<String>,
    days: Option<Vec<String>>,
    goal: Option<goals::GoalForm>,
) -> Result<Screen, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A habit needs a name.".into());
    }
    let (vault, snapshot) = writable_vault(&keel)?;
    // Names must stay unique, or completions would be credited to the wrong habit (spec section 7).
    let others = snapshot
        .vault
        .habits
        .iter()
        .filter(|h| !h.archived && Some(&h.slug) != slug.as_ref());
    if others
        .flat_map(habit_keys)
        .any(|key| key == normalise_key(&name))
    {
        return Err(format!(
            "Another habit is already called \u{201c}{name}\u{201d}."
        ));
    }
    let time = match time.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        None => None,
        Some(t) => Some(
            parse_time_of_day(t).ok_or("Write the time of day as HH:MM, from 00:00 to 23:59.")?,
        ),
    };
    let goal = goals::wanted(goal, slug.as_deref(), &name, &snapshot.vault)?
        .map(|g| stored_goal(&keel, &vault, &snapshot.vault.buckets, g));
    let fields = edits::HabitFields {
        goal,
        name,
        identity,
        minimum,
        time,
        days: parse_days(days)?,
        created: keel_fs::today(),
        cue,
    };
    let dir = vault.join("habits");
    match slug {
        Some(slug) => {
            keel_fs::edit(&habit_path(&dir, &slug)?, None, |t| {
                edits::update_habit_file(t, &fields)
            })
            .map_err(|e| e.to_string())?;
        }
        None => {
            let text = edits::new_habit_file(&fields);
            let mut taken: Vec<String> = snapshot
                .vault
                .habits
                .iter()
                .map(|h| h.slug.clone())
                .collect();
            // A file already at the chosen name (not a habit, or unreadable) is never overwritten.
            loop {
                let slug = edits::habit_slug(&fields.name, &taken);
                let wrote =
                    keel_fs::edit(&dir.join(format!("{slug}.md")), Some(""), |t| EditResult {
                        changed: t.is_empty(),
                        text: if t.is_empty() {
                            text.clone()
                        } else {
                            t.to_string()
                        },
                    })
                    .map_err(|e| e.to_string())?;
                if wrote {
                    break;
                }
                taken.push(slug);
            }
        }
    }
    Ok(build_screen(&app, &keel))
}

/// Archiving hides a habit from today without deleting anything; its history still resolves.
#[tauri::command]
fn archive_habit(app: AppHandle, keel: State<Keel>, slug: String) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let path = habit_path(&vault.join("habits"), &slug)?;
    keel_fs::edit(&path, None, |t| {
        edits::set_frontmatter_field(t, "archived", Some("true"))
    })
    .map_err(|e| e.to_string())?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn restore_habit(app: AppHandle, keel: State<Keel>, slug: String) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let path = habit_path(&vault.join("habits"), &slug)?;
    keel_fs::edit(&path, None, |t| {
        edits::set_frontmatter_field(t, "archived", None)
    })
    .map_err(|e| e.to_string())?;
    Ok(build_screen(&app, &keel))
}

/// Only an archived habit with no lines in the loaded window can go; otherwise its ticks would
/// turn into orphans.
#[tauri::command]
fn delete_habit(app: AppHandle, keel: State<Keel>, slug: String) -> Result<Screen, String> {
    let (vault, snapshot) = writable_vault(&keel)?;
    let path = habit_path(&vault.join("habits"), &slug)?;
    // The snapshot was loaded just now, so it is the file as it stands.
    match snapshot.vault.habits.iter().find(|h| h.slug == slug) {
        None => return Err("Unknown habit.".into()),
        Some(h) if !h.archived => return Err("Archive the habit before deleting it.".into()),
        Some(_) => {}
    }
    if habit_has_history(&snapshot.vault, &slug) {
        return Err(
            "This habit has ticks from the last 30 days. Keep it archived so they still count."
                .into(),
        );
    }
    keel_fs::delete_file(&path).map_err(|e| e.to_string())?;
    Ok(build_screen(&app, &keel))
}

/// `slug` comes from the page, so it must name a file directly inside habits/, nothing else.
fn habit_path(dir: &Path, slug: &str) -> Result<PathBuf, String> {
    let plain = !slug.is_empty()
        && !slug.starts_with('.')
        && !slug.contains(['/', '\\', ':'])
        && Path::new(slug).file_name().is_some_and(|f| f == slug);
    if plain {
        Ok(dir.join(format!("{slug}.md")))
    } else {
        Err("Unknown habit.".into())
    }
}

fn now_id() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

// Async on purpose: commands that touch windows must not run on the main thread on Windows.
#[tauri::command]
async fn focus_start(
    app: AppHandle,
    minutes: Option<u64>,
    label: Option<String>,
) -> Result<Screen, String> {
    start_focus(&app, minutes, label)?;
    // The pop-out timer can start one too, so every window has to hear of it.
    let _ = app.emit("focus-changed", ());
    Ok(build_screen(&app, &app.state::<Keel>()))
}

fn start_focus(app: &AppHandle, minutes: Option<u64>, label: Option<String>) -> Result<(), String> {
    if minutes.is_some_and(|m| !(1..=600).contains(&m)) {
        return Err("A focus session lasts between 1 and 600 minutes.".into());
    }
    let keel = app.state::<Keel>();
    writable_vault(&keel)?;
    let bucket = keel.settings.lock().unwrap().current_bucket.clone();
    let id = {
        let mut session = keel.session.lock().unwrap();
        if session.is_some() {
            return Ok(()); // Already locked in: the screen simply shows it.
        }
        let label = focus::clean_label(label);
        let id = now_id();
        let mut new = Session::new(
            id,
            label,
            minutes.map(|m| Duration::from_secs(m * 60)),
            Instant::now(),
        );
        new.bucket = bucket;
        *session = Some(new);
        id
    };
    let handle = app.clone();
    std::thread::spawn(move || watch(&handle, id));
    Ok(())
}

/// One cheap loop per session, once a second: ends it on time, and raises at most one inline
/// nudge for a long pause, a PC left idle, or a distracting window left in front.
fn watch(app: &AppHandle, id: u64) {
    // The alert can fire on a tick that did not probe, so remember the last window title.
    let mut last_title = String::new();
    let mut last_tick = Instant::now();
    for tick in 1u64.. {
        std::thread::sleep(Duration::from_secs(1));
        // A gap this long between one-second ticks means the PC slept: that was not focus time.
        let gap = last_tick.elapsed();
        let slept = gap > Duration::from_secs(60);
        last_tick = Instant::now();
        let keel = app.state::<Keel>();
        let (limits, distractions) = {
            let settings = keel.settings.lock().unwrap();
            let minutes = |m: u64| Duration::from_secs(m * 60);
            let limits = Limits {
                idle: minutes(settings.idle_minutes),
                pause: minutes(settings.pause_minutes),
                drift: Duration::from_secs(settings.drift_seconds),
                pause_on_drift: settings.pause_on_drift,
            };
            (limits, settings.distractions.clone())
        };
        // Probe outside the lock: idle every 15 s, the front window every 2 s.
        let idle = if tick % 15 == 0 {
            focus::idle_for()
        } else {
            None
        };
        if tick % 2 == 0 {
            reassert_on_top(app);
        }
        let title = (tick % 2 == 0).then(|| focus::foreground_title().unwrap_or_default());
        if let Some(t) = title.as_deref().filter(|t| !t.is_empty()) {
            last_title = t.to_string();
        }
        let drift = title
            .as_deref()
            .map(|t| focus::distraction(t, &distractions));

        let now = Instant::now();
        let mut guard = keel.session.lock().unwrap();
        let Some(s) = guard.as_mut().filter(|s| s.id == id) else {
            return;
        };
        if slept {
            s.skip(gap);
        }
        if s.is_done(now) {
            drop(guard);
            let _ = finish_focus(app, true);
            return;
        }
        let before = (s.nudge.clone(), s.is_drift_paused());
        let alert = s.step(now, idle, drift, limits);
        let changed = slept || (s.nudge.clone(), s.is_drift_paused()) != before;
        let toast = focus::toast(alert.as_ref(), s.nudge.as_ref());
        // Under the session lock, so a session that just ended is never saved again.
        remember_running(&keel, s, now);
        drop(guard);
        if let Some(text) = toast {
            let _ = app.notification().builder().title(text.clone()).show();
            show_card(app, &text, &last_title);
        }
        match alert {
            Some(Alert::BringBack) => warn(app),
            Some(Alert::Flash) => flash(app),
            None => {}
        }
        if changed {
            let _ = app.emit("focus-changed", ());
        }
    }
}

fn flash(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.request_user_attention(Some(UserAttentionType::Informational));
    }
}

/// Run `change` on the live session, then answer with a fresh screen.
fn with_session(app: &AppHandle, change: impl FnOnce(&mut Session, Instant)) -> Screen {
    let keel = app.state::<Keel>();
    if let Some(s) = keel.session.lock().unwrap().as_mut() {
        change(s, Instant::now());
    }
    // The other window (main or pop-out timer) shows the same session and must follow.
    let _ = app.emit("focus-changed", ());
    build_screen(app, &keel)
}

/// The running lock-in alone, for the pop-out timer, which needs no vault load.
#[tauri::command]
fn focus_status(keel: State<Keel>) -> Option<FocusStatus> {
    let session = keel.session.lock().unwrap();
    session.as_ref().map(|s| s.status(Instant::now()))
}

/// Minutes already logged today, so the pill can show the same total as the dashboard (#71).
// Async: it reads the vault, and a sync command would do that on the main thread.
#[tauri::command]
async fn focus_logged_today(app: AppHandle) -> u32 {
    let today = keel_fs::today();
    app.state::<Keel>()
        .vault()
        .and_then(|v| keel_fs::load(&v, today).ok())
        .map_or(0, |s| today_view(&s.vault, today).focus_minutes)
}

/// What the pop-out timer's idle face needs. `minutes` is None when counting up.
#[derive(Serialize)]
struct TimerIdle {
    minutes: Option<u64>,
    read_only: bool,
}

// Not `build_screen`: that tells the pop-out to load again, which would call this forever.
#[tauri::command]
async fn timer_idle(app: AppHandle) -> TimerIdle {
    let keel = app.state::<Keel>();
    let read_only = keel
        .vault()
        .and_then(|v| keel_fs::load(&v, keel_fs::today()).ok())
        .is_some_and(|s| s.read_only);
    let s = keel.settings.lock().unwrap();
    TimerIdle {
        minutes: (s.timer_mode == "down").then_some(s.default_length),
        read_only,
    }
}

const TIMER: &str = "timer";
const CURRENT: &str = "current";
const PILL: &str = "pill";

/// Add the bucket to the priority list, or take it off if it is there.
#[tauri::command]
fn priority_toggle(app: AppHandle, keel: State<Keel>, bucket: String) -> Result<Screen, String> {
    keel.update(
        |s| match s.priority_buckets.iter().position(|b| *b == bucket) {
            Some(i) => {
                s.priority_buckets.remove(i);
            }
            None => s.priority_buckets.push(bucket),
        },
    )?;
    // An open "now" window reloads on this event.
    let _ = app.emit("focus-changed", ());
    Ok(build_screen(&app, &keel))
}

#[derive(Serialize)]
struct NextTask {
    text: String,
    bucket: String,
    line: usize,
    raw_text: String,
    due: Option<NaiveDate>,
}

/// Open tasks for the "now" window, soonest due first and undated last. A bucket includes the ones
/// inside it; with no bucket, the starred buckets in their order, else every bucket.
fn next_tasks<'a>(
    tasks: &'a [keel_core::tasks::Task],
    bucket: Option<&str>,
    starred: &[String],
) -> Vec<&'a keel_core::tasks::Task> {
    let open = tasks.iter().filter(|t| !t.done);
    let mut out: Vec<_> = match bucket {
        // The root holds only tasks.md.
        Some(b) => open
            .filter(|t| t.bucket == b || (!b.is_empty() && t.bucket.starts_with(&format!("{b}/"))))
            .collect(),
        None if starred.is_empty() => open.collect(),
        None => starred
            .iter()
            .flat_map(|b| open.clone().filter(move |t| t.bucket == *b))
            .collect(),
    };
    out.sort_by_key(|t| t.due.unwrap_or(NaiveDate::MAX));
    out
}

#[derive(Serialize)]
struct CurrentView {
    current: Option<String>,
    locked_in: bool,
    /// The saved current bucket, if one is set ("" = root Tasks).
    bucket: Option<String>,
    /// Every bucket path except the root, for the picker.
    buckets: Vec<String>,
    next: Vec<NextTask>,
    /// Today's habits that are due and not done yet.
    habits: Vec<NowHabit>,
    /// Today, ISO `YYYY-MM-DD`, for `set_habit`.
    date: String,
}

#[derive(Serialize)]
struct NowHabit {
    name: String,
    slug: String,
}

/// The running lock-in, the saved current bucket's open tasks (and the buckets inside it; no bucket
/// = the starred buckets in their order, else every open task), then today's habits left to do.
#[tauri::command]
fn current_view(keel: State<Keel>) -> Result<CurrentView, String> {
    let (locked_in, current) = match keel.session.lock().unwrap().as_ref() {
        Some(s) => (true, s.label.clone()),
        None => (false, None),
    };
    let (saved, priority, order, bucket_order) = {
        let s = keel.settings.lock().unwrap();
        (
            s.current_bucket.clone(),
            s.priority_buckets.clone(),
            s.habit_order.clone(),
            s.bucket_order.clone(),
        )
    };
    let vault = keel.vault().ok_or("Choose a folder first.")?;
    let today = keel_fs::today();
    let (snapshot, _) = load_all(&keel, &vault, history_start(today)).map_err(|e| e.to_string())?;
    let mut view = today_view(&snapshot.vault, today);
    in_order(&mut view.habits, &order);
    view.buckets = bucket_tree_order(&view.buckets, &bucket_order);
    let bucket = known_bucket(saved, &view.buckets);
    let picked = next_tasks(&snapshot.vault.tasks, bucket.as_deref(), &priority);
    let next = picked
        .into_iter()
        .map(|t| NextTask {
            text: t.text.clone(),
            bucket: t.bucket.clone(),
            line: t.line_index,
            raw_text: t.raw_text.clone(),
            due: t.due,
        })
        .collect();
    let habits = view
        .habits
        .iter()
        .filter(|h| !h.done)
        .map(|h| NowHabit {
            name: h.name.clone(),
            slug: h.slug.clone(),
        })
        .collect();
    Ok(CurrentView {
        current,
        locked_in,
        bucket,
        buckets: view.buckets,
        next,
        habits,
        date: today.format("%Y-%m-%d").to_string(),
    })
}

/// Save the current bucket (None = no bucket) and point a running lock-in at it. The clock is untouched.
#[tauri::command]
async fn focus_bucket(app: AppHandle, bucket: Option<String>) -> Result<Screen, String> {
    app.state::<Keel>()
        .update(|s| s.current_bucket = bucket.clone())?;
    Ok(with_session(&app, |s, _| s.bucket = bucket))
}

/// Check a task off (or back on, for undo) from the "now" window; every window refreshes.
#[tauri::command]
fn current_done(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    bucket: Option<String>,
    done: bool,
) -> Result<(), String> {
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::set_task_done(file, i, done)
    })?;
    let _ = app.emit("focus-changed", ());
    Ok(())
}

/// Each monitor's work area (the screen minus the taskbar), the primary one first.
fn work_areas(window: &WebviewWindow) -> Vec<popout::Rect> {
    window
        .primary_monitor()
        .ok()
        .flatten()
        .into_iter()
        .chain(window.available_monitors().unwrap_or_default())
        .map(|m| {
            let area = m.work_area();
            popout::Rect {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        })
        .collect()
}

/// The work area of the monitor a floating window is on, plus its snap margin and snap distance
/// (12 and 96 logical px, in physical pixels). Shared by the pill and the Now window.
fn floating_area(window: &WebviewWindow) -> Option<(popout::Rect, i32, i32)> {
    let m = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())?;
    let (a, sf) = (m.work_area(), m.scale_factor());
    let area = popout::Rect {
        x: a.position.x,
        y: a.position.y,
        width: a.size.width,
        height: a.size.height,
    };
    Some((area, (12.0 * sf) as i32, (96.0 * sf) as i32))
}

/// Put `window` on a named spot of its monitor. False for "free" or when there is no monitor.
fn move_to_spot(window: &WebviewWindow, spot: &str) -> bool {
    let (Some((area, margin, _)), Ok(size)) = (floating_area(window), window.outer_size()) else {
        return false;
    };
    let Some((x, y)) = popout::spot_at(spot, (size.width, size.height), area, margin) else {
        return false;
    };
    let _ = window.set_position(PhysicalPosition::new(x, y));
    true
}

/// True while the left mouse button is held, so a drag is not snapped halfway.
#[cfg(windows)]
fn mouse_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // SAFETY: plain query of the keyboard/mouse state, no pointers.
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn mouse_down() -> bool {
    false
}

/// After a drag ends (no move for 60 ms and the button up), snap the pill or Now window to a
/// near spot. Each move bumps a counter so only the last move's thread acts.
fn snap_after_drop(window: &tauri::Window) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static GEN: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    let label = window.label().to_string();
    let slot = &GEN[usize::from(label == CURRENT)];
    let mine = slot.fetch_add(1, Ordering::SeqCst) + 1;
    let app = window.app_handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        while mouse_down() {
            std::thread::sleep(Duration::from_millis(30));
        }
        if slot.load(Ordering::SeqCst) != mine {
            return;
        }
        let Some(window) = app.get_webview_window(&label) else {
            return;
        };
        let (Some((area, margin, dist)), Ok(p), Ok(s)) = (
            floating_area(&window),
            window.outer_position(),
            window.outer_size(),
        ) else {
            return;
        };
        let win = popout::Rect {
            x: p.x,
            y: p.y,
            width: s.width,
            height: s.height,
        };
        if let Some(at) = popout::snap(win, area, margin, dist)
            && at != (p.x, p.y)
        {
            let _ = window.set_position(PhysicalPosition::new(at.0, at.1));
        }
    });
}

/// Whether Windows blurs what is behind a window. With its "Transparency effects" off it paints a
/// solid colour there, so the pages draw the painting behind the glass instead. Linux has no blur.
#[cfg(windows)]
fn see_through() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let (mut on, mut size) = (1u32, 4u32);
    // SAFETY: both names are constant wide strings, and the outputs are live values of the given size.
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows_sys::core::w!(
                "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            ),
            windows_sys::core::w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut on).cast(),
            &raw mut size,
        )
    };
    found != 0 || on != 0
}
#[cfg(not(windows))]
fn see_through() -> bool {
    false
}

/// Blur the desktop behind a see-through timer, Now window or drift card, and round the blur to the
/// 8 px corners the page draws. The pill, quick add and the count pop-up are smaller than their
/// windows, so a blur would show around them; the page tints them more instead.
fn blur_behind(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        use tauri::window::{Effect, EffectsBuilder};
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
        };
        let key = match window.label() {
            TIMER => "timer",
            CURRENT => "now",
            _ => "drift",
        };
        let glass = {
            let keel = window.state::<Keel>();
            let s = keel.settings.lock().unwrap();
            see_through() && GLASS.contains(&s.background_of(key))
        };
        let blur = glass.then(|| EffectsBuilder::new().effect(Effect::Blur).build());
        let _ = window.set_effects(blur);
        if let Ok(hwnd) = window.hwnd() {
            let corners = if glass {
                DWMWCP_ROUND
            } else {
                DWMWCP_DONOTROUND
            };
            // SAFETY: a live window of this process, and a pointer to a 4-byte value on this stack.
            unsafe {
                DwmSetWindowAttribute(
                    hwnd.0,
                    DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                    (&raw const corners).cast(),
                    4,
                );
            }
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Labels whose window is being built right now. Two fast presses can both pass the
/// `get_webview_window` check before either build lands; the window Tauri then loses track of
/// can never be closed (#48). Holding a slot makes the second call a no-op.
static OPENING: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

struct Opening(&'static str);

impl Opening {
    fn claim(label: &'static str) -> Option<Self> {
        let mut busy = OPENING.lock().unwrap();
        if busy.contains(&label) {
            return None;
        }
        busy.push(label);
        Some(Opening(label))
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        OPENING.lock().unwrap().retain(|l| *l != self.0);
    }
}

/// Small notepad-like "now and next" window, opened where it was last left. Async for the same
/// reason as `timer_open`.
#[tauri::command]
async fn current_open(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(CURRENT) {
        let _ = window.show();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let Some(_opening) = Opening::claim(CURRENT) else {
        return Ok(());
    };
    let (saved, spot, scale) = {
        let s = app.state::<Keel>().settings.lock().unwrap().clone();
        (
            s.now_window,
            s.now_spot.clone(),
            f64::from(s.now_scale) / 100.0,
        )
    };
    let window = WebviewWindowBuilder::new(&app, CURRENT, WebviewUrl::App("current.html".into()))
        .title("Narai now")
        .always_on_top(true)
        .decorations(false)
        .skip_taskbar(true)
        .transparent(true)
        .shadow(false)
        .inner_size(320.0 * scale, 340.0 * scale)
        .min_inner_size(220.0 * scale, 140.0 * scale)
        .center()
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    let _ = window.set_zoom(scale);
    blur_behind(&window);
    if let Some(saved) = saved {
        let at = popout::place(saved, &work_areas(&window));
        let _ = window.set_position(PhysicalPosition::new(at.x, at.y));
        let _ = window.set_size(PhysicalSize::new(at.width, at.height));
    }
    move_to_spot(&window, &spot);
    let _ = window.show();
    window.set_focus().map_err(|e| e.to_string())
}

/// Close the "now" window, keeping where it was so it opens there next time.
fn close_current(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CURRENT) {
        if let (Ok(p), Ok(s)) = (window.outer_position(), window.inner_size()) {
            let rect = popout::Rect {
                x: p.x,
                y: p.y,
                width: s.width,
                height: s.height,
            };
            let _ = app.state::<Keel>().update(|st| st.now_window = Some(rect));
        }
        let _ = window.destroy();
    }
}

#[tauri::command]
async fn current_close(app: AppHandle) {
    close_current(&app);
}

/// Open the lock-in clock in its own frameless window, where it was last left. Async on purpose:
/// building a window inside a sync command deadlocks on Windows.
#[tauri::command]
async fn timer_open(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(TIMER) {
        let _ = window.unminimize();
        let _ = window.show();
        reassert_on_top(&app);
        return window.set_focus().map_err(|e| e.to_string());
    }
    let Some(_opening) = Opening::claim(TIMER) else {
        return Ok(());
    };
    let on_top = app.state::<Keel>().settings.lock().unwrap().timer_on_top;
    let window = WebviewWindowBuilder::new(&app, TIMER, WebviewUrl::App("timer.html".into()))
        .title("Narai timer")
        .always_on_top(on_top)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .inner_size(340.0, 220.0)
        .min_inner_size(220.0, 140.0)
        .center()
        .visible(false) // `ready` shows it once painted
        .build()
        .map_err(|e| e.to_string())?;
    blur_behind(&window);
    let saved = app.state::<Keel>().settings.lock().unwrap().timer_window;
    if let Some(saved) = saved {
        let at = popout::place(saved, &work_areas(&window));
        // Move first: crossing to a monitor with another scale makes Windows resize the window.
        let _ = window.set_position(PhysicalPosition::new(at.x, at.y));
        let _ = window.set_size(PhysicalSize::new(at.width, at.height));
    }
    Ok(())
}

/// The small always-on-top clock window. Never takes focus. Async: a sync window build deadlocks on Windows.
#[tauri::command]
async fn pill_open(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(PILL) {
        return window.show().map_err(|e| e.to_string());
    }
    let Some(_opening) = Opening::claim(PILL) else {
        return Ok(());
    };
    let (on_top, saved, spot, scale) = {
        let s = app.state::<Keel>().settings.lock().unwrap().clone();
        (s.timer_on_top, s.pill_window, s.pill_spot, s.pill_scale)
    };
    let window = WebviewWindowBuilder::new(&app, PILL, WebviewUrl::App("pill.html".into()))
        .title("Narai floating clock")
        .inner_size(170.0, 34.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(on_top)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    let _ = window.set_zoom(f64::from(scale) / 100.0);
    if move_to_spot(&window, &spot) {
    } else if let Some(saved) = saved {
        let at = popout::place(saved, &work_areas(&window));
        let _ = window.set_position(PhysicalPosition::new(at.x, at.y));
        // Same size as when it closed, so `pill_fit` keeping the centre does not drift it.
        let _ = window.set_size(PhysicalSize::new(at.width, at.height));
    } else if let Some(m) = window.primary_monitor().ok().flatten() {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let size = window.outer_size().unwrap_or(PhysicalSize::new(0, 0));
        let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
        let y =
            area.position.y + area.size.height as i32 - size.height as i32 - (80.0 * scale) as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    Ok(()) // `pill_fit` shows it once the page has measured itself
}

/// Size the pill window to what the page measured (CSS px), keeping its centre, then show it.
#[tauri::command]
async fn pill_fit(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let Some(window) = app.get_webview_window(PILL) else {
        return Ok(());
    };
    let (spot, scale) = {
        let s = app.state::<Keel>().settings.lock().unwrap().clone();
        (s.pill_spot, s.pill_scale)
    };
    let k = window.scale_factor().map_err(|e| e.to_string())? * f64::from(scale) / 100.0;
    let size = PhysicalSize::new((width * k).ceil() as u32, (height * k).ceil() as u32);
    let (p, old) = (
        window.outer_position().map_err(|e| e.to_string())?,
        window.outer_size().map_err(|e| e.to_string())?,
    );
    let cur = popout::Rect {
        x: p.x,
        y: p.y,
        width: old.width,
        height: old.height,
    };
    let _ = window.set_size(size);
    if let Some((area, margin, dist)) = floating_area(&window) {
        let (x, y) = popout::refit(cur, (size.width, size.height), area, &spot, margin, dist);
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
    }
    Ok(())
}

/// Close the pill, keeping where it was so it opens there next time.
fn close_pill(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PILL) {
        if let (Ok(p), Ok(s)) = (window.outer_position(), window.inner_size()) {
            let rect = popout::Rect {
                x: p.x,
                y: p.y,
                width: s.width,
                height: s.height,
            };
            let _ = app.state::<Keel>().update(|st| st.pill_window = Some(rect));
        }
        let _ = window.destroy();
    }
}

#[tauri::command]
async fn pill_close(app: AppHandle) {
    close_pill(&app);
}

const QUICKADD: &str = "quickadd";
const PROMPT: &str = "prompt";
const DRIFT: &str = "drift";

/// Quick-add window size in logical pixels: the card at the bottom, and room above it for the suggestions.
const QUICKADD_SIZE: (f64, f64) = (440.0, 420.0);

/// Open the quick-add pill at the bottom of the monitor the mouse is on, above the taskbar.
/// Async on purpose: a sync window build deadlocks on Windows.
#[tauri::command]
async fn quickadd_open(app: AppHandle) -> Result<(), String> {
    popup_open(&app, QUICKADD, "quickadd.html", "Quick add")
}

/// The prompt box, in the same place and way as quick add. Async for the same reason.
async fn prompt_open(app: AppHandle) -> Result<(), String> {
    let off = app.state::<Keel>().settings.lock().unwrap().prompt_provider == "off";
    if off {
        return Ok(());
    }
    popup_open(&app, PROMPT, "prompt.html", "Prompt box")
}

/// Call from async code only: a window build in a sync command deadlocks.
fn popup_open(app: &AppHandle, label: &'static str, page: &str, title: &str) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        return window.set_focus().map_err(|e| e.to_string());
    }
    let Some(_opening) = Opening::claim(label) else {
        return Ok(());
    };
    let (w, h) = QUICKADD_SIZE;
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title(title)
        .inner_size(w, h)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let (pw, ph) = ((w * scale) as i32, (h * scale) as i32);
        let x = area.position.x + (area.size.width as i32 - pw) / 2;
        let y = area.position.y + area.size.height as i32 - ph - (24.0 * scale) as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    let _ = window.show();
    window.set_focus().map_err(|e| e.to_string())
}

/// The distinct tags of the open tasks, ignoring case (first spelling kept), A to Z.
fn open_tags(tasks: &[keel_core::tasks::Task]) -> Vec<String> {
    let mut tags = std::collections::BTreeMap::new();
    for tag in tasks.iter().filter(|t| !t.done).flat_map(|t| &t.tags) {
        tags.entry(tag.to_lowercase())
            .or_insert_with(|| tag.clone());
    }
    tags.into_values().collect()
}

/// What the quick-add window needs: the bucket names, the tags and the bucket used last.
#[tauri::command]
fn quickadd_state(app: AppHandle, keel: State<Keel>) -> serde_json::Value {
    let screen = build_screen(&app, &keel);
    let tags = match &screen {
        Screen::Today { today, .. } => open_tags(&today.tasks),
        _ => Vec::new(),
    };
    let screen = serde_json::to_value(screen).unwrap_or_default();
    let buckets = screen
        .pointer("/today/buckets")
        .cloned()
        .unwrap_or_default();
    // build_screen has already cleared a bucket that no longer exists.
    let current = keel.settings.lock().unwrap().current_bucket.clone();
    serde_json::json!({
        "current_bucket": current,
        "buckets": buckets,
        "tags": tags,
        "due_words": due_words(keel_fs::today())
    })
}

/// After a quick add: close the window, refresh the main window.
#[tauri::command]
fn quickadd_done(app: AppHandle) {
    if let Some(window) = app.get_webview_window(QUICKADD) {
        let _ = window.destroy();
    }
    let _ = app.emit("focus-changed", ());
}

/// Quick-add "/bucket Name": make the bucket, refresh the main window.
#[tauri::command]
fn quickadd_bucket(app: AppHandle, keel: State<Keel>, path: String) -> Result<(), String> {
    make_bucket(&keel, &path)?;
    let _ = app.emit("focus-changed", ());
    Ok(())
}

#[tauri::command]
async fn timer_close(app: AppHandle) {
    close_timer(&app);
}

/// Close the pop-out timer, if open; the clock goes back to the main window.
fn close_timer(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(TIMER) {
        remember_timer(app, &window.as_ref().window());
        let _ = window.destroy();
    }
}

/// Save where the pop-out timer is, so it opens there next time.
fn remember_timer(app: &AppHandle, window: &tauri::Window) {
    // A minimised or maximised window's spot is not where it should reopen.
    let odd = window.is_minimized().unwrap_or(true) || window.is_maximized().unwrap_or(true);
    let (false, Ok(at), Ok(size)) = (odd, window.outer_position(), window.inner_size()) else {
        return;
    };
    let rect = popout::Rect {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
    };
    let _ = app.state::<Keel>().update(|s| s.timer_window = Some(rect));
}

// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_pause(app: AppHandle) -> Screen {
    with_session(&app, |s, now| s.pause(now))
}

// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_resume(app: AppHandle) -> Screen {
    close_card(&app);
    with_session(&app, |s, now| s.resume(now))
}

/// "Yes, still on it" / "Back to work": clear the prompt and carry on.
// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_dismiss(app: AppHandle) -> Screen {
    let screen = with_session(&app, |s, now| s.dismiss(now));
    // Keep the window's on-top state matching the user's "Keep on top" choice.
    reassert_on_top(&app);
    close_card(&app);
    // The card can answer too, so tell the main window to redraw.
    let _ = app.emit("focus-changed", ());
    screen
}

// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_stop(app: AppHandle) -> Result<Screen, String> {
    finish_focus(&app, true)?;
    Ok(build_screen(&app, &app.state::<Keel>()))
}

/// Stop the session and throw it away: nothing is logged.
// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_discard(app: AppHandle) -> Result<Screen, String> {
    finish_focus(&app, false)?;
    Ok(build_screen(&app, &app.state::<Keel>()))
}

/// Apply `change` to the session the view showed, in today's file only (past days are read-only,
/// spec section 4). `becomes` is its length and label afterwards, None when it is deleted: the
/// habits it counted for move with it, in the same write.
fn edit_session(
    keel: &Keel,
    line: usize,
    minutes: u32,
    label: Option<&str>,
    becomes: Option<(u32, Option<String>)>,
    change: impl Fn(&str, usize) -> EditResult,
) -> Result<(), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let today = keel_fs::today();
    let path = vault.join("daily").join(format!("{today}.md"));
    let delta = i64::from(becomes.as_ref().map_or(0, |b| b.0)) - i64::from(minutes);
    let (mut gone, mut counted, mut names) = (false, None, Vec::new());
    keel_fs::edit(&path, None, |file| {
        (gone, counted, names) = (false, None, Vec::new());
        let unchanged = || EditResult {
            text: file.to_string(),
            changed: false,
        };
        let Some(i) = edits::locate_focus(file, line, minutes, label) else {
            gone = true;
            return unchanged();
        };
        let edited = change(file, i);
        if !edited.changed && delta != 0 {
            return edited;
        }
        let focus = parse_daily(file, today).focus;
        let Some(entry) = focus.into_iter().find(|e| e.line_index == i) else {
            return edited;
        };
        let remembered = keel.settings.lock().unwrap().session_buckets.clone();
        counted = remembered.into_iter().find(|w| {
            w.date == today.to_string()
                && Some(&w.start) == entry.start.as_ref()
                && w.label == entry.label
        });
        let Some(was) = &counted else {
            return edited;
        };
        let (next, reached) = keel_core::goals::add_minutes(
            &edited.text,
            today,
            Some(&was.bucket),
            delta,
            &snapshot.vault.habits,
            &snapshot.vault.counters,
        );
        names = reached;
        EditResult {
            changed: edited.changed || next.changed,
            ..next
        }
    })
    .map_err(|e| e.to_string())?;
    if gone {
        return Err(FOCUS_MOVED.into());
    }
    goals::queue(keel, &snapshot.vault.habits, today, names);
    if let Some(was) = counted {
        // The note is written; a failed save here only loses the link for a later edit.
        let _ = keel.update(|s| match becomes {
            None => s.session_buckets.retain(|w| *w != was),
            Some((_, label)) => {
                let now = SessionBucket {
                    label: focus::clean_label(label),
                    ..was
                };
                // The old label's entry stays: Undo in the prompt box puts that line back.
                if !s.session_buckets.contains(&now) {
                    s.session_buckets.push(now);
                }
            }
        });
    }
    Ok(())
}

/// The longest a session may be made, when `new` would end it after `now`. Shortening always works.
fn over_present(start: Option<&str>, now: &str, current: u32, new: u32) -> Option<u32> {
    let max = minutes_since(start?, now)?.max(1);
    (new > max && new > current).then_some(max)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn edit_focus(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    minutes: u32,
    label: Option<String>,
    start: Option<String>,
    new_minutes: u32,
    new_label: Option<String>,
) -> Result<Screen, String> {
    change_focus(&keel, line, minutes, label, start, new_minutes, new_label)?;
    goals::announce(&app);
    Ok(build_screen(&app, &keel))
}

fn change_focus(
    keel: &Keel,
    line: usize,
    minutes: u32,
    label: Option<String>,
    start: Option<String>,
    new_minutes: u32,
    new_label: Option<String>,
) -> Result<(), String> {
    if !(1..=600).contains(&new_minutes) {
        return Err("A session lasts a whole number of minutes, from 1 to 600.".into());
    }
    if start.is_none() && !edits::label_reads_back(new_label.as_deref(), None) {
        return Err(
            "Start the label with a word: a time there would read as the start time.".into(),
        );
    }
    let refused = Cell::new(None);
    let becomes = Some((new_minutes, new_label.clone()));
    edit_session(keel, line, minutes, label.as_deref(), becomes, |file, i| {
        // The start is read from the line itself: the page's copy is not to be trusted.
        let start = parse_daily(file, keel_fs::today())
            .focus
            .into_iter()
            .find(|e| e.line_index == i)
            .and_then(|e| e.start);
        let now = keel_fs::now_hhmm();
        refused.set(over_present(start.as_deref(), &now, minutes, new_minutes));
        if refused.get().is_some() {
            return EditResult {
                text: file.to_string(),
                changed: false,
            };
        }
        edits::set_focus(file, i, new_minutes, new_label.as_deref())
    })?;
    if let Some(max) = refused.get() {
        let unit = if max == 1 { "minute" } else { "minutes" };
        return Err(format!(
            "That would end in the future. Use {max} {unit} or less."
        ));
    }
    Ok(())
}

#[tauri::command]
fn delete_focus(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    minutes: u32,
    label: Option<String>,
) -> Result<Screen, String> {
    drop_focus(&keel, line, minutes, label)?;
    Ok(build_screen(&app, &keel))
}

fn drop_focus(keel: &Keel, line: usize, minutes: u32, label: Option<String>) -> Result<(), String> {
    edit_session(
        keel,
        line,
        minutes,
        label.as_deref(),
        None,
        edits::remove_focus,
    )
}

/// Windows can drop a window's topmost flag (hide/show, another topmost window closing), so
/// re-apply both "Keep on top" choices whenever a window is shown and on every watcher probe.
fn reassert_on_top(app: &AppHandle) {
    let keel = app.state::<Keel>();
    let (keel_on_top, timer_on_top) = {
        let s = keel.settings.lock().unwrap();
        (s.keel_on_top, s.timer_on_top)
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(keel_on_top);
    }
    for label in [TIMER, PILL] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.set_always_on_top(timer_on_top);
        }
    }
}

/// Change what the running lock-in is about; the logged line uses the label it ends with.
// Async: a sync command runs on the main thread, and build_screen reads the vault, freezing every window (#48).
#[tauri::command]
async fn focus_relabel(app: AppHandle, label: Option<String>) -> Screen {
    with_session(&app, |s, _| s.label = focus::clean_label(label))
}

#[derive(Clone, Serialize)]
struct FocusDone {
    minutes: u32,
    discarded: bool,
    /// Kept until the folder can be written again.
    waiting: bool,
    error: Option<String>,
}

/// End the session and, when `log` is set, log it to today's file. Unpins the window.
fn finish_focus(app: &AppHandle, log: bool) -> Result<u32, String> {
    let keel = app.state::<Keel>();
    let Some(session) = keel.session.lock().unwrap().take() else {
        return Ok(0);
    };
    let record = to_log(&session, Instant::now()).filter(|_| log);
    let minutes = record.as_ref().map_or(0, |r| r.minutes);
    let result = record.map_or(Ok(true), |r| log_or_keep(&keel, r));
    if result.is_ok() && keel.settings.lock().unwrap().running_session.is_some() {
        let _ = keel.update(|s| s.running_session = None);
    }
    close_card(app);
    close_timer(app);
    goals::announce(app);
    let error = result.as_ref().err().cloned();
    let _ = app.emit(
        "focus-finished",
        FocusDone {
            minutes,
            discarded: !log,
            waiting: result == Ok(false),
            error,
        },
    );
    result.map(|_| minutes)
}

/// The session as it would be logged now, or None before its first whole minute. Written to the
/// day it ends (spec section 4).
fn to_log(session: &Session, now: Instant) -> Option<WaitingSession> {
    let minutes = session.logged_minutes(now);
    (minutes > 0).then(|| WaitingSession {
        date: keel_fs::today().to_string(),
        minutes,
        label: session.label.clone(),
        start: Some(session.started_at.clone()),
        bucket: session.bucket.clone(),
    })
}

/// Save what a crash would otherwise lose. Writes only when it changed: once a minute.
fn remember_running(keel: &Keel, session: &Session, now: Instant) {
    let running = to_log(session, now);
    let saved = keel.settings.lock().unwrap().running_session == running;
    if !saved {
        let _ = keel.update(|s| s.running_session = running);
    }
}

/// Answer for a session a crash cut off: log it up to when Narai was last running, or drop it.
fn settle_interrupted(keel: &Keel, session: &WaitingSession, log: bool) -> Result<(), String> {
    if !keel
        .settings
        .lock()
        .unwrap()
        .interrupted_sessions
        .contains(session)
    {
        return Ok(()); // Already answered.
    }
    let logged = log && log_focus(keel, session).is_ok();
    keel.update(|s| {
        s.interrupted_sessions.retain(|w| w != session);
        if log && !logged {
            s.waiting_sessions.push(session.clone());
        }
    })
}

#[tauri::command]
async fn focus_interrupted(
    app: AppHandle,
    session: WaitingSession,
    log: bool,
) -> Result<Screen, String> {
    let keel = app.state::<Keel>();
    settle_interrupted(&keel, &session, log)?;
    Ok(build_screen(&app, &keel))
}

/// Log a finished session, or keep it in the settings until its folder can be written again.
/// True when it was logged.
fn log_or_keep(keel: &Keel, session: WaitingSession) -> Result<bool, String> {
    if log_focus(keel, &session).is_ok() {
        return Ok(true);
    }
    // One save for both, so a crash here cannot leave it in two places.
    keel.update(|s| {
        s.running_session = None;
        s.waiting_sessions.push(session);
    })?;
    Ok(false)
}

/// Log the sessions that were waiting for the folder; the ones that still can't be stay.
fn log_waiting(keel: &Keel) {
    // Two screens can load at once: one at a time, or a session would be logged twice.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = keel.settings.lock().unwrap().waiting_sessions.clone();
    for session in waiting {
        if log_focus(keel, &session).is_ok() {
            let _ = keel.update(|s| {
                if let Some(i) = s.waiting_sessions.iter().position(|w| *w == session) {
                    s.waiting_sessions.remove(i);
                }
            });
        }
    }
}

/// True when the day's note already has this session. Two logged sessions never share a start: each
/// lasts at least a minute.
fn already_logged(focus: &[FocusEntry], session: &WaitingSession) -> bool {
    session.start.is_some()
        && focus
            .iter()
            .any(|f| f.start == session.start && f.label == session.label)
}

fn log_focus(keel: &Keel, session: &WaitingSession) -> Result<(), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let day = parse_iso_date(&session.date).ok_or("That is not a date.")?;
    let path = vault.join("daily").join(format!("{day}.md"));
    let habits = &snapshot.vault.habits;
    let mut names = Vec::new();
    keel_fs::edit(&path, Some(&edits::new_daily_file(day)), |t| {
        names.clear();
        if already_logged(&parse_daily(t, day).focus, session) {
            return EditResult {
                text: t.to_string(),
                changed: false,
            };
        }
        let logged = edits::append_focus(
            t,
            session.minutes,
            session.label.as_deref(),
            session.start.as_deref(),
        );
        // The same write, so a session's minutes are never added twice.
        let (next, reached) = keel_core::goals::add_minutes(
            &logged.text,
            day,
            session.bucket.as_deref(),
            i64::from(session.minutes),
            habits,
            &snapshot.vault.counters,
        );
        names = reached;
        EditResult {
            changed: logged.changed || next.changed,
            ..next
        }
    })
    .map_err(|e| e.to_string())?;
    goals::queue(keel, habits, day, names);
    remember_bucket(keel, session);
    Ok(())
}

/// Keep which list today's session was on. Earlier days can't be edited, so theirs are dropped.
fn remember_bucket(keel: &Keel, session: &WaitingSession) {
    let today = keel_fs::today().to_string();
    let (Some(start), Some(bucket)) = (&session.start, &session.bucket) else {
        return;
    };
    if session.date != today {
        return;
    }
    let entry = SessionBucket {
        date: today,
        start: start.clone(),
        label: session.label.clone(),
        bucket: bucket.clone(),
    };
    // Logged either way.
    let _ = keel.update(|s| {
        s.session_buckets
            .retain(|w| w.date == entry.date && *w != entry);
        s.session_buckets.push(entry);
    });
}

/// Change one preference. Values come from the page, so each is checked here before it is saved.
#[tauri::command]
fn set_preference(
    app: AppHandle,
    keel: State<Keel>,
    key: String,
    value: serde_json::Value,
) -> Result<Screen, String> {
    let number = |max: u64| {
        value
            .as_u64()
            .filter(|n| *n <= max)
            .ok_or(format!("Use a whole number from 0 to {max}."))
    };
    let text = || {
        value
            .as_str()
            .map(str::trim)
            .unwrap_or_default()
            .to_string()
    };
    match key.as_str() {
        "idle_minutes" => {
            let n = number(240)?;
            keel.update(|s| s.idle_minutes = n)?
        }
        "pause_minutes" => {
            let n = number(120)?;
            keel.update(|s| s.pause_minutes = n)?
        }
        "drift_seconds" => {
            let n = number(600)?;
            keel.update(|s| s.drift_seconds = n)?
        }
        "timer_mode" => {
            let mode = parse_timer_mode(&value)?;
            keel.update(|s| s.timer_mode = mode.clone())?
        }
        "default_length" => {
            let n = parse_between(&value, 1, 600)?;
            keel.update(|s| s.default_length = n)?
        }
        "daily_goal_hours" => {
            let n = parse_between(&value, 1, 16)?;
            keel.update(|s| s.daily_goal_hours = n)?
        }
        "auto_steps" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.auto_steps = on)?
        }
        "default_due" => {
            let due = DefaultDue::parse(&value)?;
            keel.update(|s| s.default_due = due)?
        }
        "pause_on_drift" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.pause_on_drift = on)?
        }
        "close_quits" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.close_quits = on)?
        }
        "assistants" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.assistants = on)?;
            assistants::apply(&app);
        }
        "prompt_provider" => {
            let v = one_of(&value, prompting::PROVIDERS, "provider")?;
            prompting::closed(&app);
            if let Some(window) = app.get_webview_window(PROMPT) {
                let _ = window.destroy();
            }
            keel.update(|s| s.prompt_provider = v)?;
            let _ = app.global_shortcut().unregister_all();
            report_shortcut_failures(&app, register_shortcuts(&app));
            refresh_tray(&app);
        }
        "mode" | "painting" | "accent" | "motion" => {
            let v = match key.as_str() {
                "mode" => one_of(&value, &MODES, "mode")?,
                "painting" => one_of(&value, &PAINTINGS, "painting")?,
                "accent" => parse_accent(&value)?,
                _ => one_of(&value, &MOTIONS, "motion")?,
            };
            keel.update(|s| match key.as_str() {
                "mode" => s.mode = v,
                "painting" => s.painting = v,
                "accent" => s.accent = v,
                _ => s.motion = v,
            })?;
            // Every open window repaints now: main, the pop-out timer, the drift card.
            let _ = app.emit(
                "appearance-changed",
                Appearance::of(&keel.settings.lock().unwrap()),
            );
        }
        "window_style" | "window_background" => {
            if key == "window_style" {
                let v = parse_style(&value)?;
                keel.update(|s| s.window_style = v)?
            } else {
                let window = one_of(&value["window"], &WINDOWS, "window")?;
                let v = one_of(&value["background"], &BACKGROUNDS, "background")?;
                keel.update(|s| s.pick_background(&window, v))?
            }
            for label in [TIMER, CURRENT, DRIFT] {
                if let Some(window) = app.get_webview_window(label) {
                    blur_behind(&window);
                }
            }
            let _ = app.emit(
                "appearance-changed",
                Appearance::of(&keel.settings.lock().unwrap()),
            );
        }
        "toasts" => {
            let v = one_of(&value, &TOASTS, "toast style")?;
            keel.update(|s| s.toasts = v)?
        }
        "toast_seconds" => {
            let n = parse_toast_seconds(&value)?;
            keel.update(|s| s.toast_seconds = n)?
        }
        "floating_timer" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.floating_timer = on)?;
            if on {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = pill_open(handle).await;
                });
            } else {
                close_pill(&app);
            }
        }
        "timer_on_top" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.timer_on_top = on)?;
            if let Some(window) = app.get_webview_window(TIMER) {
                let _ = window.set_always_on_top(on);
            }
            if let Some(window) = app.get_webview_window(PILL) {
                let _ = window.set_always_on_top(on);
            }
        }
        "pill_spot" | "now_spot" => {
            let v = one_of(&value, &SPOTS, "position")?;
            let label = if key == "pill_spot" { PILL } else { CURRENT };
            if let Some(window) = app.get_webview_window(label) {
                move_to_spot(&window, &v);
            }
            keel.update(|s| {
                if key == "pill_spot" {
                    s.pill_spot = v
                } else {
                    s.now_spot = v
                }
            })?
        }
        "pill_scale" | "now_scale" => {
            let n = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| SCALES.contains(n))
                .ok_or("Use 80, 100, 125 or 150.")?;
            if key == "pill_scale" {
                keel.update(|s| s.pill_scale = n)?;
                if app.get_webview_window(PILL).is_some() {
                    close_pill(&app);
                    let handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = pill_open(handle).await;
                    });
                }
            } else {
                keel.update(|s| s.now_scale = n)?;
                if let Some(window) = app.get_webview_window(CURRENT) {
                    let _ = window.set_zoom(f64::from(n) / 100.0);
                }
            }
        }
        "text_size" => {
            let n = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| TEXT_SIZES.contains(n))
                .ok_or("Use 80, 90, 100, 110, 125 or 150.")?;
            keel.update(|s| s.text_size = n)?;
            if let Some(w) = app.get_webview_window("main") {
                w.set_zoom(f64::from(n) / 100.0)
                    .map_err(|e| e.to_string())?;
            }
        }
        "keel_on_top" => {
            let on = value.as_bool().ok_or("Use true or false.")?;
            keel.update(|s| s.keel_on_top = on)?;
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_always_on_top(on);
            }
        }
        "shelf" => {
            let v = Shelf::from_value(&value);
            keel.update(|s| s.shelf = v)?
        }
        "habit_order" => {
            let v = Vec::<String>::deserialize(&value).map_err(|_| "Use a list of habits.")?;
            keel.update(|s| s.habit_order = v)?
        }
        "day_start" => {
            let n = number(11)?;
            keel.update(|s| s.day_start = n as u32)?
        }
        "week_start" => {
            let v = one_of(&value, &WEEK_STARTS, "week start")?;
            keel.update(|s| s.week_start = v)?
        }
        "distractions" => {
            let words: Vec<String> = text()
                .split(',')
                .map(|w| w.trim().to_string())
                .filter(|w| !w.is_empty())
                .collect();
            keel.update(|s| s.distractions = words)?
        }
        "model" => {
            let model = text();
            if model.is_empty() || model.len() > 100 || model.contains(char::is_whitespace) {
                return Err("Use a model name like llama3.2:1b.".into());
            }
            keel.update(|s| s.model = model)?
        }
        "ollama_url" => {
            let url = text().trim_end_matches('/').to_string();
            // The privacy promise: the model must run on this PC, so only loopback addresses.
            let local = ["http://127.0.0.1:", "http://localhost:"].iter().any(|p| {
                url.strip_prefix(p)
                    .is_some_and(|port| port.parse::<u16>().is_ok())
            });
            if !local {
                return Err(
                    "Narai only talks to a model on this PC: http://127.0.0.1:<port>.".into(),
                );
            }
            keel.update(|s| s.ollama_url = url)?
        }
        _ => return Err(format!("Unknown setting {key}.")),
    }
    Ok(build_screen(&app, &keel))
}

/// The loud alert for a drift past the grace: the toast (shown by the watcher) over whatever is in
/// front, plus a taskbar flash that lasts until Narai is opened. Narai never jumps on top or takes
/// the focus: that covered the user's screen and, by taking focus, ended its own drift pause.
fn warn(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.request_user_attention(Some(UserAttentionType::Critical));
    }
}

/// A small card on top of the distraction until "Back to work". Built from the watcher thread,
/// never from a sync command (that deadlocks on Windows).
fn show_card(app: &AppHandle, text: &str, window_title: &str) {
    const CARD: (f64, f64) = (420.0, 250.0);
    if let Some(card) = app.get_webview_window(DRIFT) {
        let _ = card.show();
        return;
    }
    let script = format!(
        "window.__DRIFT__ = {};",
        serde_json::json!({ "text": text, "window": window_title })
    );
    let Ok(card) =
        tauri::WebviewWindowBuilder::new(app, DRIFT, tauri::WebviewUrl::App("drift.html".into()))
            .title("Narai")
            .inner_size(CARD.0, CARD.1)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .initialization_script(script)
            .build()
    else {
        return;
    };
    blur_behind(&card);
    // shortcut: the monitor under the mouse stands in for the distraction's monitor; switch to
    // MonitorFromWindow(GetForegroundWindow()) if the card ever lands on the wrong screen.
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let size = ((CARD.0 * scale) as u32, (CARD.1 * scale) as u32);
        let origin = (m.position().x, m.position().y);
        let (x, y) = focus::centered(origin, (m.size().width, m.size().height), size);
        // Position first: moving across monitors with different scaling resizes the window.
        let _ = card.set_position(tauri::PhysicalPosition::new(x, y));
        let _ = card.set_size(tauri::LogicalSize::new(CARD.0, CARD.1));
    }
    let _ = card.show();
}

fn close_card(app: &AppHandle) {
    if let Some(card) = app.get_webview_window(DRIFT) {
        let _ = card.destroy();
    }
}

/// Suggest first steps for a task with the local model. Async and off the main thread, so the
/// window stays responsive while the model thinks. Writes nothing: the user accepts steps first.
#[tauri::command]
async fn suggest_steps(app: AppHandle, task: String) -> Result<Vec<String>, String> {
    let (url, model) = {
        let settings = app.state::<Keel>().settings.lock().unwrap().clone();
        (settings.ollama_url, settings.model)
    };
    tauri::async_runtime::spawn_blocking(move || breakdown::suggest(&url, &model, &task))
        .await
        .map_err(|e| e.to_string())?
}

/// Write the steps the user accepted (suggested, edited or typed) under the task.
#[tauri::command]
fn add_steps(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    steps: Vec<String>,
    bucket: Option<String>,
) -> Result<Screen, String> {
    edit_task(&keel, bucket.as_deref(), line, &raw_text, |file, i| {
        edits::add_steps(file, i, &steps)
    })?;
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn set_step(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    step: String,
    done: bool,
    bucket: Option<String>,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let (path, _) = bucket_target(&keel.links(), &vault, bucket.as_deref())?;
    let mut gone = false;
    keel_fs::edit(&path, None, |file| {
        match edits::locate_step(file, line, &raw_text, &step) {
            Some(i) => edits::set_line_done(file, i, done),
            None => {
                gone = true;
                EditResult {
                    text: file.to_string(),
                    changed: false,
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;
    if gone {
        return Err(TASK_MOVED.into());
    }
    Ok(build_screen(&app, &keel))
}

#[tauri::command]
fn delete_step(
    app: AppHandle,
    keel: State<Keel>,
    line: usize,
    raw_text: String,
    step: String,
    bucket: Option<String>,
) -> Result<Screen, String> {
    let (vault, _) = writable_vault(&keel)?;
    let (path, _) = bucket_target(&keel.links(), &vault, bucket.as_deref())?;
    let mut gone = false;
    keel_fs::edit(&path, None, |file| {
        match edits::locate_step(file, line, &raw_text, &step) {
            Some(i) => edits::remove_line(file, i),
            None => {
                gone = true;
                EditResult {
                    text: file.to_string(),
                    changed: false,
                }
            }
        }
    })
    .map_err(|e| e.to_string())?;
    if gone {
        return Err(TASK_MOVED.into());
    }
    Ok(build_screen(&app, &keel))
}

/// Link a project folder: its `narai.md` becomes a top level bucket named after it.
#[tauri::command]
fn link_folder(app: AppHandle, keel: State<Keel>, folder: String) -> Result<Screen, String> {
    add_link(&keel, &folder)?;
    Ok(build_screen(&app, &keel))
}

fn add_link(keel: &Keel, folder: &str) -> Result<(), String> {
    let (vault, snapshot) = writable_vault(keel)?;
    let folder = PathBuf::from(folder.trim());
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Pick a folder that is there.".into());
    }
    let real = fs::canonicalize(&folder).map_err(|e| e.to_string())?;
    let home = fs::canonicalize(&vault).map_err(|e| e.to_string())?;
    if real.starts_with(&home) || home.starts_with(&real) {
        return Err("Pick a folder outside your Narai folder, and not one that holds it.".into());
    }
    let links = keel.links();
    let again = links
        .iter()
        .any(|l| l.folder == folder || fs::canonicalize(&l.folder).is_ok_and(|p| p == real));
    if again {
        return Err("That folder is already linked.".into());
    }
    let own = folder.file_name().unwrap_or_default().to_string_lossy();
    let bucket = folder_bucket_name(&own, |name| {
        let mut taken = snapshot
            .vault
            .buckets
            .iter()
            .chain(links.iter().map(|l| &l.bucket));
        taken.any(|b| same_name(b, name)) || keel_fs::clashes(&vault, name)
    });
    keel.update(|s| {
        s.linked_folders.push(LinkedFolder {
            bucket,
            folder,
            habit_name: None,
        })
    })
}

/// Whether the folder about to be linked already has its `narai.md`.
#[tauri::command]
fn linked_file_exists(folder: String) -> bool {
    Path::new(folder.trim())
        .join(keel_fs::LINKED_FILE)
        .symlink_metadata()
        .is_ok()
}

/// The one time Narai creates `narai.md`: the user pressed Create.
#[tauri::command]
fn create_linked_file(app: AppHandle, keel: State<Keel>, bucket: String) -> Result<Screen, String> {
    start_linked_file(&keel, &bucket)?;
    Ok(build_screen(&app, &keel))
}

fn start_linked_file(keel: &Keel, bucket: &str) -> Result<(), String> {
    let (vault, _) = writable_vault(keel)?;
    let links = keel.links();
    let link = linked(&links, &vault, bucket).ok_or("That list isn't linked.")?;
    match keel_fs::link_state(&vault, link) {
        // The folder is there, so nothing but the file gets created.
        keel_fs::LinkState::NoFile => {}
        keel_fs::LinkState::Ok => return Ok(()),
        state => return Err(refusal(state, &link.folder)),
    }
    let file = link.folder.join(keel_fs::LINKED_FILE);
    let text = new_bucket_file(std::slice::from_ref(&link.bucket));
    keel_fs::create_file(&file, &text).map_err(|e| e.to_string())?;
    Ok(())
}

/// Forget the link. The folder and its file stay as they are.
#[tauri::command]
fn unlink_folder(app: AppHandle, keel: State<Keel>, bucket: String) -> Result<Screen, String> {
    remove_link(&keel, &bucket)?;
    Ok(build_screen(&app, &keel))
}

fn remove_link(keel: &Keel, bucket: &str) -> Result<(), String> {
    // In a clash the saved places belong to the vault's own bucket.
    let ours = !keel
        .vault()
        .is_some_and(|vault| keel_fs::clashes(&vault, bucket));
    keel.update(|s| {
        s.linked_folders.retain(|l| l.bucket != bucket);
        if ours {
            s.current_bucket = s.current_bucket.take().filter(|b| b != bucket);
            s.priority_buckets.retain(|b| b != bucket);
            s.bucket_order.retain(|b| b != bucket);
        }
    })
}

/// Look at every linked file now and then, so a change made elsewhere (git, an editor) shows up.
fn watch_links(app: AppHandle) {
    std::thread::spawn(move || {
        let mut seen = None;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            // The settings lock is released before the disk is touched: a dead drive can block.
            let links = app.state::<Keel>().links();
            if links.is_empty() {
                seen = None;
                continue;
            }
            let now: Vec<_> = links
                .into_iter()
                .map(|l| {
                    let file = fs::symlink_metadata(l.folder.join(keel_fs::LINKED_FILE))
                        .ok()
                        .map(|m| (m.len(), m.modified().ok()));
                    (l.folder.is_dir(), l.folder, file)
                })
                .collect();
            if seen.as_ref().is_some_and(|s| *s != now) {
                let _ = app.emit("focus-changed", ());
            }
            seen = Some(now);
        }
    });
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    reassert_on_top(app);
}

/// Quit from the tray, Settings or the close button. A running lock-in still logs its minutes.
fn quit_narai(app: &AppHandle) {
    let _ = finish_focus(app, true);
    app.exit(0)
}

#[tauri::command]
async fn quit_app(app: AppHandle) {
    quit_narai(&app);
}

/// Said once: the first time the close button hides Narai, tell the user where it went (#72).
fn close_hint(app: &AppHandle) {
    let sent = app
        .notification()
        .builder()
        .title("Narai is still running in the tray")
        .body("Your shortcuts keep working. Quit from the tray icon, or change the close button in Settings.")
        .show();
    if sent.is_ok() {
        let _ = app.state::<Keel>().update(|s| s.close_hint_shown = true);
    }
}

/// The snow-covered logo is up for Christmas and New Year, December 1 to January 7.
fn festive(day: NaiveDate) -> bool {
    day.month() == 12 || (day.month() == 1 && day.day() <= 7)
}

/// Put today's logo on the taskbar button and the tray icon. The installer, the shortcut and a pinned
/// taskbar button always use the everyday one from the exe.
fn set_logo(app: &AppHandle, snow: bool) {
    // The small drawing everywhere: Windows makes the large one grainy when it shrinks it.
    let logo = if snow {
        tauri::include_image!("icons/festive-tray.png")
    } else {
        tauri::include_image!("icons/tray.png")
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_icon(logo.clone());
        #[cfg(windows)]
        set_taskbar_icon(
            &window,
            if snow {
                include_bytes!("../icons/festive-tray.png")
            } else {
                include_bytes!("../icons/tray.png")
            },
        );
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_icon(Some(logo));
    }
}

/// `set_icon` changes only the title bar. Without this the taskbar button shows what Windows cached
/// for the exe, which can be an older version's logo.
#[cfg(windows)]
fn set_taskbar_icon(window: &WebviewWindow, png: &'static [u8]) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, ICON_BIG, SendMessageW, WM_SETICON,
    };
    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: the bytes are a whole PNG and outlive the call, and the window belongs to this process.
    unsafe {
        let icon =
            CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, 48, 48, 0);
        if !icon.is_null() {
            SendMessageW(hwnd.0, WM_SETICON, ICON_BIG as usize, icon as isize);
        }
    }
}

/// The tray menu; the prompt box is in it only while it is on.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(app, "open", "Open Narai", true, None::<&str>)?;
    let lock_in = MenuItem::with_id(app, "lock_in", "Focus for 25 minutes", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quickadd", "Quick add task", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Narai", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &lock_in, &quick, &quit])?;
    if app.state::<Keel>().settings.lock().unwrap().prompt_provider != "off" {
        let ask = MenuItem::with_id(app, "prompt", "Prompt box", true, None::<&str>)?;
        menu.insert(&ask, 3)?;
    }
    Ok(menu)
}

fn refresh_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    TrayIconBuilder::with_id("main")
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip("Narai")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "lock_in" => {
                show_main(app);
                match start_focus(app, Some(25), None) {
                    Ok(()) => {
                        let _ = app.emit("focus-changed", ());
                    }
                    Err(e) => {
                        let _ = app.emit("focus-error", e);
                    }
                }
            }
            "quickadd" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = quickadd_open(app).await;
                });
            }
            "prompt" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = prompt_open(app).await;
                });
            }
            "quit" => quit_narai(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// A counter shortcut press: one step up or down. Returns the payload for the count pop-up.
fn counter_press(app: &AppHandle, slug: &str, add: bool) -> serde_json::Value {
    let found = writable_vault(&app.state::<Keel>())
        .ok()
        .and_then(|(_, snap)| snap.vault.counters.iter().find(|c| c.slug == slug).cloned());
    let Some(c) = found else {
        return serde_json::json!({ "name": "", "error": "Unknown counter." });
    };
    let delta = if add { c.step as i64 } else { -(c.step as i64) };
    let bumped = bump_today(&app.state::<Keel>(), slug, delta);
    goals::announce(app);
    match bumped {
        Ok((_, now)) => serde_json::json!({
            "name": c.name,
            "count": counters::format_amount(now),
            "unit": c.unit,
            "target": c.target.map(counters::format_amount),
        }),
        Err(e) => serde_json::json!({ "name": c.name, "error": e }),
    }
}

/// How long the count pop-up stays; the page fades it out by then.
const COUNT_MS: u64 = 6500;

/// Show a counter's new count in a small click-through window at the corner of the screen.
/// One window, updated in place: each call restarts the page's fade and the hide timer.
/// The count pop-up window, built hidden ahead of the first press: a page still loading would
/// miss the `count` events of a quick burst. Never call it from a sync command (window builds
/// deadlock there); `register_shortcuts` warms it from an async task.
fn countpop(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window("countpop") {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, "countpop", WebviewUrl::App("countpop.html".into()))
        .title("Narai count")
        .inner_size(240.0, 60.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    Some(w)
}

fn show_count(app: &AppHandle, payload: serde_json::Value) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT_GEN: AtomicU64 = AtomicU64::new(0);
    const SIZE: (f64, f64) = (240.0, 60.0);
    const EDGE: f64 = 16.0;
    let mine = COUNT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(w) = countpop(app) else {
        return;
    };
    // The corner of the monitor under the mouse, on every press.
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let (area, scale) = (m.work_area(), m.scale_factor());
        let x = area.position.x + area.size.width as i32 - ((SIZE.0 + EDGE) * scale) as i32;
        let y = area.position.y + area.size.height as i32 - ((SIZE.1 + EDGE) * scale) as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    let _ = app.emit_to("countpop", "count", payload);
    let _ = w.show();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(COUNT_MS));
        if COUNT_GEN.load(Ordering::SeqCst) == mine
            && let Some(w) = app.get_webview_window("countpop")
        {
            let _ = w.hide();
        }
    });
}

/// Register the system-wide shortcuts from settings. Returns one message per shortcut that failed.
// shortcut: Wayland may not deliver global shortcuts (needs the GlobalShortcuts portal); X11 and Windows work.
fn register_shortcuts(app: &AppHandle) -> Vec<String> {
    let s = app.state::<Keel>().settings.lock().unwrap().clone();
    let mut failed = Vec::new();
    let mut keys: Vec<(String, String)> = vec![
        (s.shortcut_timer.clone(), "timer".into()),
        (s.shortcut_pause.clone(), "pause".into()),
        (s.shortcut_quickadd.clone(), "quickadd".into()),
        (s.shortcut_now.clone(), "now".into()),
    ];
    for k in &s.counter_shortcuts {
        keys.push((k.add.clone(), format!("counter+:{}", k.counter)));
        keys.push((k.remove.clone(), format!("counter-:{}", k.counter)));
    }
    // Last, so keys already given to something else keep working.
    if s.prompt_provider != "off" {
        keys.push((s.shortcut_prompt.clone(), "prompt".into()));
    }
    #[cfg(windows)]
    if speech::is_installed(app) {
        keys.push((s.shortcut_speak.clone(), "speak".into()));
    }
    if s.counter_shortcuts
        .iter()
        .any(|k| !k.add.is_empty() || !k.remove.is_empty())
    {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            countpop(&app);
        });
    }
    for (accel, action) in keys {
        if accel.is_empty() {
            continue;
        }
        let result = app
            .global_shortcut()
            .on_shortcut(accel.as_str(), move |app, _, event| {
                // Held, not toggled.
                #[cfg(windows)]
                if action == "speak" {
                    match event.state {
                        ShortcutState::Pressed => speech::press(app),
                        ShortcutState::Released => speech::release(app),
                    }
                    return;
                }
                if event.state != ShortcutState::Pressed {
                    return;
                }
                let app = app.clone();
                // Every shortcut is a toggle: the pop-ups have no close button.
                if let Some((add, slug)) = action
                    .strip_prefix("counter+:")
                    .map(|s| (true, s))
                    .or_else(|| action.strip_prefix("counter-:").map(|s| (false, s)))
                {
                    let slug = slug.to_string();
                    tauri::async_runtime::spawn(async move {
                        let payload = counter_press(&app, &slug, add);
                        let _ = app.emit("focus-changed", ());
                        show_count(&app, payload);
                    });
                } else if action == "timer" {
                    if app.get_webview_window(PILL).is_some() {
                        close_pill(&app);
                        let _ = app.state::<Keel>().update(|s| s.floating_timer = false);
                    } else {
                        let _ = app.state::<Keel>().update(|s| s.floating_timer = true);
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = pill_open(app).await;
                        });
                    }
                    let _ = app.emit("focus-changed", ());
                } else if action == "quickadd" {
                    match app.get_webview_window(QUICKADD) {
                        Some(window) => drop(window.destroy()),
                        None => drop(tauri::async_runtime::spawn(async move {
                            let _ = quickadd_open(app).await;
                        })),
                    }
                } else if action == "prompt" {
                    match app.get_webview_window(PROMPT) {
                        Some(window) => drop(window.destroy()),
                        None => drop(tauri::async_runtime::spawn(async move {
                            let _ = prompt_open(app).await;
                        })),
                    }
                } else if action == "now" {
                    if app.get_webview_window(CURRENT).is_some() {
                        close_current(&app);
                    } else {
                        tauri::async_runtime::spawn(async move {
                            let _ = current_open(app).await;
                        });
                    }
                } else {
                    tauri::async_runtime::spawn(async move {
                        let paused = app
                            .state::<Keel>()
                            .session
                            .lock()
                            .unwrap()
                            .as_ref()
                            .map(|s| s.is_paused());
                        match paused {
                            Some(false) => drop(focus_pause(app).await),
                            Some(true) => drop(focus_resume(app).await),
                            None => {}
                        }
                    });
                }
            });
        if result.is_err() {
            failed.push(format!(
                "Shortcut {accel} could not be registered (another app may already use it)."
            ));
        }
    }
    failed
}

/// Report shortcuts that failed at startup to the main window.
fn report_shortcut_failures(app: &AppHandle, failed: Vec<String>) {
    if failed.is_empty() {
        return;
    }
    let app = app.clone();
    // The UI is not listening yet while setup runs, so wait for the main window to load.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        for msg in failed {
            eprintln!("{msg}");
            let _ = app.emit("shortcut-failed", msg);
        }
    });
}

/// Copies settings.json from the folder the app used before it was renamed (0.6.0). The old file
/// stays, so going back to an older build still works. True when a copy was made.
fn carry_over_settings(new_dir: &Path) -> std::io::Result<bool> {
    let Some(parent) = new_dir.parent() else {
        return Ok(false);
    };
    let old = parent.join("app.keel.desktop").join("settings.json");
    let new = new_dir.join("settings.json");
    if new.exists() || !old.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(new_dir)?;
    std::fs::copy(old, new)?;
    Ok(true)
}

/// Keel was this app's name before 0.6.0; remove the startup entry it registered under that name.
fn drop_old_startup_entry() {
    let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(String::from))
    else {
        return;
    };
    let old = auto_launch::AutoLaunchBuilder::new()
        .set_app_name("Keel")
        .set_app_path(&exe)
        .build();
    if let Ok(old) = old
        && old.is_enabled().unwrap_or(false)
    {
        let _ = old.disable();
    }
}

fn main() {
    let context = tauri::generate_context!();
    // Before the builder: the single-instance plugin would hand this off to the running app.
    if std::env::args_os().nth(1).is_some_and(|a| a == "--mcp") {
        assistants::stdio(&context.config().identifier);
        return;
    }
    tauri::Builder::default()
        // First, so a second launch (sign-in autostart plus a click on the shortcut) focuses
        // the running Narai instead of starting another.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            let _ = carry_over_settings(&config_dir);
            app.manage(Keel::load(config_dir.join("settings.json")));
            drop_old_startup_entry();
            app.manage(assistants::Assistants::default());
            app.manage(prompting::Prompts::default());
            #[cfg(windows)]
            app.manage(speech::Speech::default());
            assistants::apply(app.handle());
            // An upgrade or a moved exe can drop or break the startup entry; rewrite it with this exe.
            let wanted = app.state::<Keel>().settings.lock().unwrap().autostart;
            if wanted || app.autolaunch().is_enabled().unwrap_or(false) {
                let _ = toggle_autostart(app.handle(), true);
            }
            tray(app.handle())?;
            let handle = app.handle().clone();
            // Narai runs for weeks in the tray, so the date is looked at again every hour.
            std::thread::spawn(move || {
                let mut shown = None;
                loop {
                    let snow = festive(keel_fs::today());
                    if shown != Some(snow) {
                        set_logo(&handle, snow);
                        shown = Some(snow);
                    }
                    std::thread::sleep(Duration::from_secs(3600));
                }
            });
            watch_links(app.handle().clone());
            let failed = register_shortcuts(app.handle());
            report_shortcut_failures(app.handle(), failed);
            if app.state::<Keel>().settings.lock().unwrap().floating_timer {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = pill_open(handle).await;
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Unless the user chose quitting, closing hides to the tray, so reopening is instant;
            // Quit lives in the tray menu and in Settings.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                let app = window.app_handle();
                // Copied out so the lock is dropped: quitting and the hint lock it again.
                let (quits, hinted) = {
                    let s = app.state::<Keel>();
                    let s = s.settings.lock().unwrap();
                    (s.close_quits, s.close_hint_shown)
                };
                if quits {
                    quit_narai(app);
                } else {
                    let _ = window.hide();
                    if !hinted {
                        close_hint(app);
                    }
                }
            }
            if window.label() == PROMPT && matches!(event, WindowEvent::Destroyed) {
                prompting::closed(window.app_handle());
                #[cfg(windows)]
                speech::closed(window.app_handle());
            }
            if matches!(event, WindowEvent::Moved(_))
                && (window.label() == PILL || window.label() == CURRENT)
            {
                snap_after_drop(window);
            }
            // Alt+F4 on the pop-out timer: remember its spot. Either way it closes, and the
            // main window takes the clock back.
            if window.label() == TIMER {
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        remember_timer(window.app_handle(), window)
                    }
                    WindowEvent::Destroyed => {
                        let _ = window.app_handle().emit("timer-closed", ());
                    }
                    _ => {}
                }
            }
        })
        // shortcut: commands are sync, so a file locked past its retries freezes the window for
        // up to ~1.5 s; make them async behind a write lock if that is ever felt.
        .invoke_handler(tauri::generate_handler![
            screen,
            notes_read,
            appearance,
            ready,
            pick_folder,
            use_vault,
            set_habit,
            counter_bump,
            goals::habit_bump,
            save_counter,
            delete_counter,
            add_task,
            quickadd_open,
            pill_open,
            pill_fit,
            pill_close,
            quickadd_state,
            quickadd_done,
            quickadd_bucket,
            set_task,
            rename_task,
            create_bucket,
            rename_bucket,
            delete_bucket,
            reorder_bucket,
            link_folder,
            linked_file_exists,
            create_linked_file,
            unlink_folder,
            move_task,
            reorder_task,
            set_task_due,
            reorder_step,
            set_autostart,
            quit_app,
            open_vault,
            habits,
            save_habit,
            archive_habit,
            restore_habit,
            delete_habit,
            delete_task,
            undelete_task,
            delete_step,
            focus_start,
            focus_pause,
            focus_resume,
            focus_dismiss,
            focus_stop,
            focus_discard,
            focus_interrupted,
            edit_focus,
            delete_focus,
            focus_relabel,
            priority_toggle,
            current_view,
            current_open,
            current_close,
            current_done,
            focus_bucket,
            focus_status,
            focus_logged_today,
            timer_open,
            timer_close,
            timer_idle,
            set_preference,
            suggest_steps,
            add_steps,
            set_step,
            get_stats,
            habit_history,
            calendar_add,
            set_shortcut,
            calendar_remove,
            calendar_today,
            google::google_status,
            google::google_connect,
            google::google_cancel,
            google::google_disconnect,
            google::google_choose,
            check_updates,
            download_update,
            open_feedback,
            assistants::assistant_setup,
            prompting::prompt_ask,
            prompting::prompt_cancel,
            prompting::prompt_apply,
            prompting::prompt_undo,
            prompting::prompt_providers,
            prompting::set_api_key,
            prompting::clear_api_key,
            prompting::has_api_key,
            #[cfg(windows)]
            speech::speech_state,
            #[cfg(windows)]
            speech::speech_cancel,
            #[cfg(windows)]
            speech::speech_status,
            #[cfg(windows)]
            speech::speech_download,
            #[cfg(windows)]
            speech::speech_cancel_download,
            #[cfg(windows)]
            speech::speech_remove
        ])
        .run(context)
        .expect("Narai failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("narai-carry-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn quick_add_offers_each_open_tag_once_a_to_z() {
        let tasks = keel_core::tasks::parse_tasks(
            "- [ ] a #work #Errand\n- [ ] b #errand #Admin\n- [x] c #gone\n",
        );
        assert_eq!(open_tags(&tasks), ["Admin", "Errand", "work"]);
    }

    #[test]
    fn a_session_cannot_be_stretched_past_the_present() {
        let at = |new| over_present(Some("09:00"), "09:45", 30, new);
        assert_eq!(at(46), Some(45));
        assert_eq!(at(45), None);
        assert_eq!(over_present(Some("09:00"), "09:00", 1, 5), Some(1));
        // An odd line can still be relabelled or shortened.
        assert_eq!(over_present(Some("09:00"), "09:45", 90, 90), None);
        assert_eq!(over_present(Some("09:00"), "09:45", 90, 60), None);
        assert_eq!(over_present(None, "09:45", 30, 600), None);
    }

    #[test]
    fn settings_carry_over_from_the_old_folder_without_overwriting() {
        let root = temp_root("a");
        let (old, new) = (
            root.join("app.keel.desktop"),
            root.join("app.narai.desktop"),
        );
        assert!(!carry_over_settings(&new).unwrap());
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "old").unwrap();
        assert!(carry_over_settings(&new).unwrap());
        assert_eq!(
            std::fs::read_to_string(new.join("settings.json")).unwrap(),
            "old"
        );
        assert!(old.join("settings.json").exists());
        std::fs::write(new.join("settings.json"), "new").unwrap();
        assert!(!carry_over_settings(&new).unwrap());
        assert_eq!(
            std::fs::read_to_string(new.join("settings.json")).unwrap(),
            "new"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn counter_shortcuts_are_slots_and_never_duplicate() {
        let mut s = Settings::default();
        *shortcut_slot(&mut s, "counter+:water").unwrap() = "Ctrl+Alt+W".into();
        *shortcut_slot(&mut s, "counter-:water").unwrap() = "Ctrl+Alt+E".into();
        assert_eq!(s.counter_shortcuts.len(), 1);
        assert_eq!(s.counter_shortcuts[0].add, "Ctrl+Alt+W");
        assert_eq!(s.counter_shortcuts[0].remove, "Ctrl+Alt+E");
        assert!(shortcut_slot(&mut s, "nope").is_none());
        let all = all_actions(&s);
        assert_eq!(all.len(), 8);
        assert!(all.contains(&"counter-:water".to_string()));
    }

    #[test]
    fn parse_days_rejects_empty_and_unknown() {
        assert_eq!(parse_days(None), Ok(None));
        assert!(parse_days(Some(vec![])).is_err());
        assert_eq!(
            parse_days(Some(vec!["mon".into(), "funday".into()])),
            Err("Unknown weekday: funday.".into())
        );
        assert_eq!(
            parse_days(Some(vec!["mon".into(), "fri".into()])),
            Ok(Some(vec![Weekday::Mon, Weekday::Fri]))
        );
    }

    #[test]
    fn bucket_target_maps_root_and_nested() {
        let v = Path::new("V");
        let target = |b| bucket_target(&[], v, b);
        assert_eq!(
            target(None).unwrap(),
            (v.join("tasks.md"), Some(TASKS_FILE.to_string()))
        );
        assert_eq!(target(Some("")).unwrap().0, v.join("tasks.md"));
        let (p, init) = target(Some("School/Math")).unwrap();
        assert_eq!(p, v.join("tasks/School/Math.md"));
        assert_eq!(init.as_deref(), Some("# Math\n"));
        assert!(target(Some("a/..")).is_err());
    }

    #[test]
    fn a_linked_folder_is_a_bucket_with_its_own_rules() {
        let dir = temp_root("links");
        let vault = dir.join("vault");
        let project = dir.join("code/Site");
        std::fs::create_dir_all(vault.join("habits")).unwrap();
        std::fs::create_dir_all(vault.join("tasks")).unwrap();
        std::fs::write(vault.join("tasks/Home.md"), "# Home\n").unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(vault.clone()).unwrap();
        let path = project.to_str().unwrap();
        assert!(add_link(&keel, dir.to_str().unwrap()).is_err());
        assert!(add_link(&keel, vault.join("tasks").to_str().unwrap()).is_err());
        add_link(&keel, path).unwrap();
        assert_eq!(
            add_link(&keel, path).unwrap_err(),
            "That folder is already linked."
        );

        // No file: listed, and no write creates it.
        let err = new_task(&keel, "Ship", None, Some("Site")).unwrap_err();
        assert!(err.starts_with("There's no narai.md in "), "{err}");
        assert!(!project.join("narai.md").exists());
        start_linked_file(&keel, "Site").unwrap();
        new_task(&keel, "Ship", None, Some("Site")).unwrap();
        let file = || std::fs::read_to_string(project.join("narai.md")).unwrap();
        assert_eq!(file(), "# Site\n- [ ] Ship\n");

        assert_eq!(
            make_bucket(&keel, "Site/In").unwrap_err(),
            NO_BUCKETS_IN_LINK
        );
        assert!(make_bucket(&keel, "site").is_err());
        assert_eq!(
            move_bucket(&keel, "Home", "Site/Home").unwrap_err(),
            NO_BUCKETS_IN_LINK
        );
        assert!(move_bucket(&keel, "Site", "Home").is_err());
        assert!(move_bucket(&keel, "Site", "Home/Site").is_err());
        keel.update(|s| s.current_bucket = Some("Site".into()))
            .unwrap();
        move_bucket(&keel, "Site", "Web").unwrap();
        assert_eq!(keel.links()[0].bucket, "Web");
        assert_eq!(
            keel.settings.lock().unwrap().current_bucket.as_deref(),
            Some("Web")
        );
        assert!(!vault.join("tasks/Web.md").exists());
        move_to(&keel, Some("Web"), 1, "Ship", Some("Home"), None).unwrap();
        assert_eq!(file(), "# Site\n");

        std::fs::remove_dir_all(&project).unwrap();
        let err = new_task(&keel, "Ship", None, Some("Web")).unwrap_err();
        assert!(err.ends_with("isn't there. Nothing was changed."), "{err}");
        assert!(!project.exists());

        // The vault's own bucket wins the name, and unlinking leaves its places alone.
        std::fs::write(vault.join("tasks/Web.md"), "# Web\n").unwrap();
        new_task(&keel, "Own", None, Some("Web")).unwrap();
        remove_link(&keel, "Web").unwrap();
        assert!(keel.links().is_empty());
        assert_eq!(
            keel.settings.lock().unwrap().current_bucket.as_deref(),
            Some("Web")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_renamed_bucket_keeps_its_star_and_stays_current() {
        assert_eq!(after_rename("Home", "Home", "House"), "House");
        assert_eq!(
            after_rename("Home/Kitchen", "Home", "School/Home"),
            "School/Home/Kitchen"
        );
        assert_eq!(after_rename("Homework", "Home", "House"), "Homework");
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn buckets_keep_the_users_order_with_their_insides() {
        // As the vault hands them over: A to Z by full path.
        let all = strings(&[
            "Home",
            "School",
            "School - old",
            "School/Art",
            "School/Math",
            "Work",
        ]);
        let tree = |order: &[&str]| bucket_tree_order(&all, &strings(order));
        assert_eq!(
            tree(&[]),
            strings(&[
                "Home",
                "School",
                "School/Art",
                "School/Math",
                "School - old",
                "Work"
            ])
        );
        assert_eq!(
            tree(&["Work", "gone", "School/Math", "School/gone"]),
            strings(&[
                "Work",
                "Home",
                "School",
                "School/Math",
                "School/Art",
                "School - old"
            ])
        );
    }

    #[test]
    fn a_dropped_bucket_takes_its_place_among_its_siblings() {
        let all = strings(&["Home", "School", "School/Art", "School/Math", "Work"]);
        let order = strings(&["School/Math", "Work", "gone"]);
        assert_eq!(
            placed(&all, &order, "Home", 1),
            strings(&["School/Math", "Work", "Home", "School"]),
            "the parent's old entries, stale ones too, are replaced"
        );
    }

    #[test]
    fn a_task_needs_a_name_besides_its_date() {
        assert!(named_task("Renew (due 2030-01-01)").is_ok());
        assert!(named_task("(due 2030-01-01)").is_err());
        assert!(named_task("  ").is_ok(), "blank input stays a no-op");
    }

    #[test]
    fn one_bad_setting_costs_only_itself() {
        let read = |text: &str| read_settings(text.as_bytes());
        for bad in [
            r#""habit_order": {}"#,
            r#""bucket_order": {}"#,
            r#""idle_minutes": "5""#,
            r#""daily_goal_hours": -1"#,
            r#""distractions": null"#,
            r#""close_quits": "yes""#,
        ] {
            let (s, whole) = read(&format!(
                r#"{{"vault": "C:/v", {bad}, "toast_seconds": 9}}"#
            ));
            assert_eq!(s.vault, Some(PathBuf::from("C:/v")), "{bad}");
            assert_eq!(s.toast_seconds, 9, "{bad}");
            assert!(!whole, "{bad}");
        }
        let (s, whole) = read("\u{feff}{\"vault\": \"C:/v\"}");
        assert_eq!(s.vault, Some(PathBuf::from("C:/v")));
        assert!(whole);
        for junk in ["", "{", "[]", "null"] {
            let (s, whole) = read(junk);
            assert_eq!(s.vault, None);
            assert!(!whole, "{junk}");
        }
        let (s, _) = read(r#"{"daily_goal_hours": 0, "default_length": 9999, "toast_seconds": 0}"#);
        assert_eq!(
            (s.daily_goal_hours, s.default_length, s.toast_seconds),
            (1, 600, 2)
        );
    }

    #[test]
    fn a_damaged_settings_file_is_kept_beside_the_new_one() {
        let dir = temp_root("damaged");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, "{ broken").unwrap();
        let keel = Keel::load(path.clone());
        keel.update(|s| s.toast_seconds = 7).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("settings.damaged.json")).unwrap(),
            "{ broken"
        );
        assert_eq!(read_settings(&fs::read(&path).unwrap()).0.toast_seconds, 7);
        assert!(!dir.join("settings.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn whats_new_is_for_updates_not_first_installs() {
        let dir = temp_root("notes");
        let path = dir.join("settings.json");
        let seen = |keel: &Keel| keel.settings.lock().unwrap().notes_seen.clone();
        let first = Keel::load(path.clone());
        assert_eq!(seen(&first), NOTES);
        first.update(|s| s.toast_seconds = 7).unwrap();
        assert_eq!(seen(&Keel::load(path.clone())), NOTES);
        // 0.6.1 wrote no such setting.
        fs::write(&path, r#"{"idle_minutes":7}"#).unwrap();
        assert_ne!(seen(&Keel::load(path.clone())), NOTES);
        // The first 0.7.0 marked its page read after one stray click (#86).
        fs::write(&path, r#"{"notes_seen":"0.7.0"}"#).unwrap();
        assert_ne!(seen(&Keel::load(path)), NOTES);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_takes_its_styles_background_until_one_is_picked() {
        let mut s = Settings::default();
        assert_eq!(s.background_of("timer"), "follow");
        s.window_style = "pane".into();
        assert_eq!(s.background_of("timer"), "snowglass");
        s.pick_background("timer", "stars".into());
        assert_eq!(s.background_of("timer"), "stars");
        assert_eq!(s.background_of("pill"), "snowglass");
        s.window_style = "fall".into();
        assert_eq!(s.background_of("timer"), "stars");
        // Picking the style's own background follows the style again.
        s.pick_background("timer", "snow".into());
        s.window_style = "studio".into();
        assert_eq!(s.background_of("timer"), "lights");
    }

    #[test]
    fn bad_window_looks_fall_back_alone() {
        let (s, _) = read_settings(
            br#"{"window_style":"rain","window_backgrounds":{"timer":"pond","now":"paper"},"idle_minutes":7}"#,
        );
        assert_eq!(s.window_style, "sheet");
        assert_eq!(s.background_of("timer"), "follow");
        assert_eq!(s.background_of("now"), "paper");
        let (s, _) = read_settings(br#"{"window_backgrounds":7,"idle_minutes":7}"#);
        assert_eq!((s.background_of("now"), s.idle_minutes), ("follow", 7));
    }

    #[test]
    fn the_festive_logo_is_up_from_december_to_january_7() {
        let on = |m, d| festive(NaiveDate::from_ymd_opt(2026, m, d).unwrap());
        assert!(!on(11, 30));
        assert!(on(12, 1) && on(12, 25) && on(1, 1) && on(1, 7));
        assert!(!on(1, 8) && !on(7, 1));
    }

    #[test]
    fn a_killed_session_is_asked_about_once_and_never_logged_twice() {
        let dir = temp_root("killed");
        let vault = dir.join("vault");
        fs::create_dir_all(vault.join("habits")).unwrap();
        let settings = dir.join("settings.json");
        let keel = Keel::load(settings.clone());
        keel.set_vault(vault.clone()).unwrap();
        let t0 = Instant::now();
        let min = |m: u64| Duration::from_secs(m * 60);
        let mut live = Session::new(1, Some("Thesis".into()), None, t0);

        // Nothing to save in the first minute, then the pause stays out of it.
        remember_running(&keel, &live, t0 + Duration::from_secs(59));
        assert!(!fs::read_to_string(&settings).unwrap().contains("Thesis"));
        live.pause(t0 + min(12));
        remember_running(&keel, &live, t0 + min(40));

        // Killed here. The next start holds it as a question, not as a running session.
        let keel = Keel::load(settings.clone());
        let held = keel.settings.lock().unwrap().clone();
        assert_eq!(held.running_session, None);
        let [cut_off] = held.interrupted_sessions.as_slice() else {
            panic!("{:?}", held.interrupted_sessions);
        };
        assert_eq!(cut_off.minutes, 12);

        // Killed again after the note was written but before the question was forgotten.
        log_focus(&keel, cut_off).unwrap();
        let keel = Keel::load(settings.clone());
        settle_interrupted(&keel, cut_off, true).unwrap();
        settle_interrupted(&keel, cut_off, true).unwrap();
        let note = vault.join("daily").join(format!("{}.md", cut_off.date));
        let note = fs::read_to_string(note).unwrap();
        assert_eq!(note.matches("Thesis").count(), 1, "{note}");
        let after = Keel::load(settings).settings.lock().unwrap().clone();
        assert!(after.interrupted_sessions.is_empty() && after.waiting_sessions.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_killed_session_can_be_thrown_away_or_wait_for_the_folder() {
        let dir = temp_root("settle");
        let keel = Keel::load(dir.join("settings.json"));
        let one = |label: &str| WaitingSession {
            date: "2026-12-22".into(),
            minutes: 25,
            label: Some(label.into()),
            start: Some("21:46".into()),
            bucket: None,
        };
        keel.update(|s| s.interrupted_sessions = vec![one("A"), one("B")])
            .unwrap();
        settle_interrupted(&keel, &one("A"), false).unwrap();
        settle_interrupted(&keel, &one("B"), true).unwrap(); // No folder yet.
        let s = keel.settings.lock().unwrap().clone();
        assert!(s.interrupted_sessions.is_empty());
        assert_eq!(s.waiting_sessions, vec![one("B")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_that_cannot_be_logged_waits_for_the_folder() {
        let dir = temp_root("waiting");
        let (vault, away) = (dir.join("vault"), dir.join("away"));
        fs::create_dir_all(vault.join("habits")).unwrap();
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(vault.clone()).unwrap();
        let session = WaitingSession {
            date: "2026-12-22".into(),
            minutes: 25,
            label: Some("Thesis".into()),
            start: Some("21:46".into()),
            bucket: None,
        };

        fs::rename(&vault, &away).unwrap();
        assert_eq!(log_or_keep(&keel, session), Ok(false));
        log_waiting(&keel);
        // Still waiting after a restart.
        let keel = Keel::load(dir.join("settings.json"));
        assert_eq!(keel.settings.lock().unwrap().waiting_sessions.len(), 1);

        fs::rename(&away, &vault).unwrap();
        log_waiting(&keel);
        log_waiting(&keel);
        assert!(keel.settings.lock().unwrap().waiting_sessions.is_empty());
        let note = fs::read_to_string(vault.join("daily/2026-12-22.md")).unwrap();
        assert_eq!(note.matches("- 25m — 21:46 · Thesis").count(), 1, "{note}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_adds_its_minutes_to_a_bucket_habit_once_on_its_own_day() {
        let dir = temp_root("bucket-goal");
        let vault = dir.join("vault");
        fs::create_dir_all(vault.join("habits")).unwrap();
        fs::write(
            vault.join("habits/study.md"),
            "---\ntype: habit\nname: Study\ntarget: 45\nbucket: School\n---\n",
        )
        .unwrap();
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(vault.clone()).unwrap();
        let yesterday = keel_fs::today().pred_opt().unwrap().to_string();
        let on = |date: &str, start: &str, minutes| WaitingSession {
            date: date.into(),
            minutes,
            label: None,
            start: Some(start.into()),
            bucket: Some("School/Math".into()),
        };
        let note = |date: &str| {
            fs::read_to_string(vault.join("daily").join(format!("{date}.md"))).unwrap()
        };
        let today = keel_fs::today().to_string();

        log_focus(&keel, &on(&today, "09:00", 30)).unwrap();
        log_focus(&keel, &on(&today, "09:00", 30)).unwrap();
        assert!(
            note(&today).contains("- Study: 30 min\n"),
            "{}",
            note(&today)
        );
        assert!(keel.ticked.lock().unwrap().is_empty());

        log_focus(&keel, &on(&yesterday, "22:00", 50)).unwrap();
        let past = note(&yesterday);
        assert!(
            past.contains("- Study: 50 min\n") && past.contains("- [x] Study"),
            "{past}"
        );
        assert!(!note(&today).contains("[x]"));
        let ticked = keel.ticked.lock().unwrap().clone();
        assert_eq!(
            ticked,
            [goals::Ticked {
                name: "Study".into(),
                slug: "study".into(),
                date: yesterday,
            }]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn editing_or_deleting_a_session_moves_the_minutes_it_counted() {
        let dir = temp_root("recount");
        let vault = dir.join("vault");
        fs::create_dir_all(vault.join("habits")).unwrap();
        for (slug, name, target, bucket) in [
            ("study", "Study", 45, "School"),
            ("math", "Math", 20, "School/Math"),
        ] {
            let text = format!(
                "---\ntype: habit\nname: {name}\ntarget: {target}\nbucket: {bucket}\n---\n"
            );
            fs::write(vault.join(format!("habits/{slug}.md")), text).unwrap();
        }
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(vault.clone()).unwrap();
        let today = keel_fs::today();
        let path = vault.join(format!("daily/{today}.md"));
        let note = || fs::read_to_string(&path).unwrap();
        let has = |study: u32, math: u32| {
            let n = note();
            assert!(n.contains(&format!("- Study: {study} min\n")), "{n}");
            assert!(n.contains(&format!("- Math: {math} min\n")), "{n}");
        };
        let on = |start: &str, minutes, bucket: &str| WaitingSession {
            date: today.to_string(),
            minutes,
            label: Some("A".into()),
            start: Some(start.into()),
            bucket: Some(bucket.into()),
        };
        let find = |start: &str| {
            parse_daily(&note(), today)
                .focus
                .into_iter()
                .find(|e| e.start.as_deref() == Some(start))
                .unwrap()
        };
        let edit = |start: &str, minutes, label: &str| {
            let e = find(start);
            change_focus(
                &keel,
                e.line_index,
                e.minutes,
                e.label,
                e.start,
                minutes,
                Some(label.into()),
            )
        };
        let delete = |start: &str| {
            let e = find(start);
            drop_focus(&keel, e.line_index, e.minutes, e.label).unwrap();
        };

        log_focus(&keel, &on("00:00", 15, "School/Math")).unwrap();
        log_focus(&keel, &on("00:01", 10, "School")).unwrap();
        has(25, 15);
        assert!(!note().contains("[x]"));
        keel.ticked.lock().unwrap().clear();

        // Up: a raise can tick. The parent list's habit counts the nested one.
        edit("00:00", 40, "A").unwrap();
        has(50, 40);
        assert!(note().contains("- [x] Study") && note().contains("- [x] Math"));
        assert_eq!(keel.ticked.lock().unwrap().len(), 2);

        // Down: ticks stay.
        edit("00:00", 5, "A").unwrap();
        has(15, 5);
        assert!(note().contains("- [x] Math"));

        // A note that can't be written leaves it, and what is remembered, as they were.
        let before = (
            note(),
            keel.settings.lock().unwrap().session_buckets.clone(),
        );
        // Linux replaces a read-only file, so there the folder is locked.
        let locked = if cfg!(windows) {
            path.as_path()
        } else {
            path.parent().unwrap()
        };
        let mut perms = fs::metadata(locked).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(locked, perms.clone()).unwrap();
        assert!(edit("00:00", 4, "Z").is_err());
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(locked, perms).unwrap();
        let after = (
            note(),
            keel.settings.lock().unwrap().session_buckets.clone(),
        );
        assert_eq!(before, after);

        // Relabelled, then deleted: only the other session with that start label is left.
        edit("00:00", 5, "B").unwrap();
        delete("00:00");
        has(10, 0);

        // Logged with no list: nothing is remembered, no habit moves.
        log_focus(
            &keel,
            &WaitingSession {
                bucket: None,
                ..on("00:02", 8, "")
            },
        )
        .unwrap();
        edit("00:02", 30, "A").unwrap();
        delete("00:02");
        has(10, 0);
        delete("00:01");
        has(0, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_is_logged_and_editable_when_the_settings_cannot_be_saved() {
        let dir = temp_root("unsaved");
        let vault = dir.join("vault");
        fs::create_dir_all(vault.join("habits")).unwrap();
        let keel = Keel::load(dir.join("settings.json"));
        keel.set_vault(vault.clone()).unwrap();
        // A folder where the new settings file would go.
        fs::create_dir_all(dir.join("settings.json.tmp")).unwrap();
        let session = WaitingSession {
            date: keel_fs::today().to_string(),
            minutes: 25,
            label: None,
            start: Some("00:00".into()),
            bucket: Some("School".into()),
        };
        log_focus(&keel, &session).unwrap();
        let note = vault.join(format!("daily/{}.md", session.date));
        assert!(
            fs::read_to_string(note)
                .unwrap()
                .contains("- 25m — 00:00\n")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn habits_keep_counting_a_linked_list_renamed_on_this_pc() {
        let dir = temp_root("linked-rename");
        let vault = dir.join("vault");
        let project = dir.join("code/Site");
        fs::create_dir_all(vault.join("habits")).unwrap();
        fs::create_dir_all(&project).unwrap();
        let file = vault.join("habits/build.md");
        let text = "---\r\ntype: habit\r\nname: Build\r\ntarget: 500\r\nbucket: Site\r\n---\r\n";
        fs::write(&file, text).unwrap();
        // Saved before the field existed.
        let old = serde_json::json!({
            "vault": vault,
            "linked_folders": [{ "bucket": "Site", "folder": project }],
        });
        fs::write(dir.join("settings.json"), old.to_string()).unwrap();
        let keel = Keel::load(dir.join("settings.json"));
        let today = keel_fs::today();
        let note = || fs::read_to_string(vault.join(format!("daily/{today}.md"))).unwrap();
        let counted = |n: u32| {
            let note = note();
            assert!(note.contains(&format!("- Build: {n} min\n")), "{note}");
        };
        let log = |start: &str, bucket: &str| {
            let session = WaitingSession {
                date: today.to_string(),
                minutes: 10,
                label: None,
                start: Some(start.into()),
                bucket: Some(bucket.into()),
            };
            log_focus(&keel, &session).unwrap();
        };
        let kept = || {
            keel.settings.lock().unwrap().linked_folders[0]
                .habit_name
                .clone()
        };
        let shown = || {
            let (_, snapshot) = writable_vault(&keel).unwrap();
            let goal = snapshot.vault.habits[0].goal.clone().unwrap();
            let saved = stored_goal(&keel, &vault, &snapshot.vault.buckets, goal.clone());
            (goal.bucket.unwrap(), saved.bucket.unwrap())
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        log("00:00", "Site");
        assert_eq!(kept(), None);

        move_bucket(&keel, "Site", "Web").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert_eq!(kept().as_deref(), Some("Site"));
        log("00:01", "Web");
        counted(20);
        // The screen shows the present name, the form saves the one the file has.
        assert_eq!(shown(), pair("Web", "Site"));

        move_bucket(&keel, "Web", "Docs").unwrap();
        assert_eq!(kept().as_deref(), Some("Site"));
        // A session remembered before the renames still moves the count.
        let first = parse_daily(&note(), today).focus.remove(0);
        drop_focus(&keel, first.line_index, first.minutes, first.label).unwrap();
        counted(10);

        // An ordinary list with the old name has the habits to itself.
        make_bucket(&keel, "Site").unwrap();
        assert_eq!(shown(), pair("Site", "Site"));
        log("00:02", "Docs");
        counted(10);
        log("00:03", "Site");
        counted(20);
        fs::remove_file(vault.join("tasks/Site.md")).unwrap();

        move_bucket(&keel, "Docs", "Site").unwrap();
        assert_eq!(kept(), None);
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert_eq!(shown(), pair("Site", "Site"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_feedback_page_gets_only_kind_version_and_system() {
        let url = tauri::Url::parse(&feedback_url(true)).unwrap();
        let names: Vec<_> = url.query_pairs().map(|(k, _)| k.into_owned()).collect();
        assert_eq!(names, ["kind", "version", "os"]);
        assert!(url.as_str().contains("kind=bug"));
        assert!(feedback_url(false).contains("kind=suggestion"));
    }

    #[test]
    fn inside_means_strictly_below() {
        assert!(inside("a", "a/b"));
        assert!(!inside("a", "ab"));
        assert!(!inside("a", "a"));
        assert!(!inside("a/b", "a"));
    }

    #[test]
    fn settings_saved_before_default_due_existed_keep_no_date() {
        let s: Settings = serde_json::from_value(json!({ "auto_steps": false })).unwrap();
        assert_eq!(s.default_due, DefaultDue::None);
        assert!(!s.auto_steps);
    }

    #[test]
    fn settings_saved_before_speech_have_no_shortcut_for_it() {
        let mut s: Settings = serde_json::from_value(json!({ "shortcut_prompt": "F8" })).unwrap();
        assert_eq!(s.shortcut_speak, "");
        assert_eq!(shortcut_slot(&mut s, "speak"), Some(&mut String::new()));
        assert!(all_actions(&s).contains(&"speak".to_string()));
    }

    #[test]
    fn default_due_takes_only_today_or_none() {
        assert_eq!(DefaultDue::parse(&json!("today")), Ok(DefaultDue::Today));
        assert_eq!(DefaultDue::parse(&json!("none")), Ok(DefaultDue::None));
        for bad in [
            json!("tomorrow"),
            json!("Today"),
            json!(true),
            json!(null),
            json!(1),
        ] {
            assert!(DefaultDue::parse(&bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn an_unknown_stored_default_due_falls_back_to_no_date_and_keeps_the_rest() {
        for stored in [
            &br#"{"default_due":"tomorrow","idle_minutes":7}"#[..],
            br#"{"default_due":3,"idle_minutes":7}"#,
        ] {
            let s: Settings = serde_json::from_slice(stored).unwrap();
            assert_eq!(s.default_due, DefaultDue::None);
            assert_eq!(s.idle_minutes, 7);
        }
        let s: Settings = serde_json::from_slice(br#"{"default_due":"today"}"#).unwrap();
        assert_eq!(s.default_due, DefaultDue::Today);
    }

    #[test]
    fn an_old_settings_file_keeps_closing_to_the_tray() {
        let s: Settings = serde_json::from_value(json!({"idle_minutes": 7})).unwrap();
        assert_eq!(
            (s.close_quits, s.close_hint_shown, s.idle_minutes),
            (false, false, 7)
        );
        let s = Settings {
            close_quits: true,
            ..s
        };
        let back: Settings = serde_json::from_value(serde_json::to_value(s).unwrap()).unwrap();
        assert!(back.close_quits);
    }

    #[test]
    fn default_due_reaches_the_page_as_a_word() {
        let s = Settings {
            default_due: DefaultDue::Today,
            ..Settings::default()
        };
        assert_eq!(serde_json::to_value(s).unwrap()["default_due"], "today");
    }

    #[test]
    fn timer_settings_default_when_missing_and_reject_bad_values() {
        let s: Settings = serde_json::from_value(json!({ "auto_steps": false })).unwrap();
        assert_eq!(
            (s.timer_mode.as_str(), s.default_length, s.daily_goal_hours),
            ("up", 25, 8)
        );
        let s: Settings = serde_json::from_value(json!({ "timer_mode": "sideways" })).unwrap();
        assert_eq!(s.timer_mode, "up");
        assert_eq!(parse_timer_mode(&json!("down")), Ok("down".to_string()));
        for bad in [json!("Up"), json!(""), json!(1), json!(null)] {
            assert!(parse_timer_mode(&bad).is_err(), "{bad} was accepted");
        }
        for (lo, hi) in [(1, 600), (1, 16)] {
            assert_eq!(parse_between(&json!(lo), lo, hi), Ok(lo));
            assert_eq!(parse_between(&json!(hi), lo, hi), Ok(hi));
            for bad in [json!(0), json!(hi + 1), json!(-1), json!("5"), json!(2.5)] {
                assert!(parse_between(&bad, lo, hi).is_err(), "{bad} was accepted");
            }
        }
    }

    #[test]
    fn each_bad_shelf_field_falls_back_alone() {
        let d = Shelf::from_value(&json!(null));
        assert_eq!(
            (d.clock.as_str(), d.sheet, d.side.as_str(), d.wide, d.fold),
            ("left", 70, "left", false, true)
        );
        assert_eq!(
            [&d.calendar, &d.time, &d.year, &d.counters],
            ["chip", "chip", "chip", "pin"]
        );
        let v = Shelf::from_value(&json!({
            "clock": "center", "sheet": 200, "side": 4, "wide": true, "fold": "no",
            "calendar": "pin", "time": "gone", "year": "off", "counters": "chip", "extra": 1
        }));
        assert_eq!(
            (v.clock.as_str(), v.sheet, v.side.as_str(), v.wide, v.fold),
            ("center", 70, "left", true, true)
        );
        assert_eq!(
            [&v.calendar, &v.time, &v.year, &v.counters],
            ["pin", "chip", "off", "chip"]
        );
        for n in [42, 88] {
            assert_eq!(Shelf::from_value(&json!({ "sheet": n })).sheet, n);
        }
    }

    #[test]
    fn habits_follow_the_users_order_and_new_ones_come_last() {
        let habit = |slug: &str| keel_core::vault::HabitToday {
            goal: None,
            slug: slug.into(),
            name: slug.into(),
            identity: None,
            minimum: None,
            time: None,
            done: false,
            nudge: false,
        };
        let mut habits = ["a", "b", "c", "d"].map(habit);
        in_order(&mut habits, &["c".into(), "gone".into(), "a".into()]);
        assert_eq!(habits.map(|h| h.slug), ["c", "a", "b", "d"]);
    }

    #[test]
    fn the_shelf_survives_a_save_and_a_load() {
        let mut s = Settings::default();
        s.shelf.clock = "right".into();
        s.shelf.sheet = 55;
        s.painting = "mist".into();
        let back: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back.shelf, s.shelf);
        assert_eq!(back.painting, "mist");
    }

    #[test]
    fn the_old_default_accent_follows_the_painting_once() {
        let load = |v| serde_json::from_value::<Settings>(v).unwrap().migrated();
        let old = load(json!({ "accent": "#f2602b" }));
        assert_eq!(old.accent, "painting");
        assert_eq!(load(json!({ "accent": "#22c55e" })).accent, "#22c55e");
        // Picked again after the paintings arrived: a choice, so it stays.
        let mut chosen = old;
        chosen.accent = "#f2602b".into();
        assert_eq!(
            load(serde_json::to_value(&chosen).unwrap()).accent,
            "#f2602b"
        );
    }

    #[test]
    fn accent_is_a_six_digit_hex_or_mono() {
        assert_eq!(parse_accent(&json!("painting")), Ok("painting".into()));
        assert_eq!(parse_accent(&json!("#ABCDEF")), Ok("#abcdef".into()));
        assert_eq!(parse_accent(&json!("#f2602b")), Ok("#f2602b".into()));
        assert_eq!(parse_accent(&json!("mono")), Ok("mono".into()));
        for bad in [
            json!("#abc"),
            json!("abcdef"),
            json!("#abcdeg"),
            json!("#abcdef0"),
            json!("Mono"),
            json!(5),
            json!(null),
        ] {
            assert!(parse_accent(&bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn toast_seconds_stay_within_2_and_15() {
        assert!(parse_toast_seconds(&json!(1)).is_err());
        assert_eq!(parse_toast_seconds(&json!(2)), Ok(2));
        assert_eq!(parse_toast_seconds(&json!(15)), Ok(15));
        assert!(parse_toast_seconds(&json!(16)).is_err());
        assert!(parse_toast_seconds(&json!("5")).is_err());
    }

    #[test]
    fn a_saved_pill_notification_spot_reads_as_stack() {
        let (s, _) = read_settings(br#"{"toasts":"pill"}"#);
        assert_eq!(s.toasts, "stack");
    }

    #[test]
    fn word_settings_take_only_their_values() {
        for (set, what) in [
            (&MODES[..], "mode"),
            (&PAINTINGS[..], "painting"),
            (&MOTIONS[..], "motion"),
            (&TOASTS[..], "toast style"),
            (&WEEK_STARTS[..], "week start"),
        ] {
            for v in set {
                assert_eq!(one_of(&json!(v), set, what), Ok(v.to_string()));
            }
            for bad in [
                json!("neon"),
                json!("Dark"),
                json!(""),
                json!(true),
                json!(null),
            ] {
                assert!(one_of(&bad, set, what).is_err(), "{what}: {bad} accepted");
            }
        }
    }

    #[test]
    fn known_bucket_keeps_only_existing_buckets() {
        let list = vec!["School".to_string(), "School/Math".to_string()];
        assert_eq!(known_bucket(Some("Gone".into()), &list), None);
        assert_eq!(
            known_bucket(Some("School/Math".into()), &list),
            Some("School/Math".into())
        );
        assert_eq!(
            known_bucket(Some(String::new()), &list),
            Some(String::new())
        );
        assert_eq!(known_bucket(None, &list), None);
        let s: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(s.current_bucket, None);
    }

    #[test]
    fn settings_saved_before_appearance_existed_get_the_defaults() {
        let s: Settings = serde_json::from_value(json!({ "auto_steps": false })).unwrap();
        assert_eq!(
            (s.mode.as_str(), s.painting.as_str(), s.accent.as_str()),
            ("system", "snow", "painting")
        );
        assert_eq!((s.motion.as_str(), s.toasts.as_str()), ("system", "stack"));
        assert_eq!(
            (s.toast_seconds, s.floating_timer, s.timer_on_top),
            (5, true, true)
        );
        assert_eq!(s.week_start, "mon");
    }

    #[test]
    fn now_lists_every_open_task_soonest_due_first() {
        let task = |text: &str, bucket: &str, due: Option<&str>, done: bool| {
            let mut t = keel_core::tasks::parse_tasks(&format!("- [ ] {text}\n"))
                .pop()
                .unwrap();
            t.bucket = bucket.into();
            t.due = due.map(|d| d.parse().unwrap());
            t.done = done;
            t
        };
        let mut tasks: Vec<_> = (0..12)
            .map(|i| task(&format!("n{i}"), "Work", None, false))
            .collect();
        tasks.push(task("late", "School/Math", Some("2026-12-20"), false));
        tasks.push(task("done", "", Some("2026-01-01"), true));
        tasks.push(task("today", "", Some("2026-12-22"), false));
        let names = |bucket: Option<&str>, starred: &[String]| -> Vec<String> {
            next_tasks(&tasks, bucket, starred)
                .iter()
                .map(|t| t.text.clone())
                .collect()
        };
        let all = names(None, &[]);
        assert_eq!(all.len(), 14);
        assert_eq!(&all[..3], ["late", "today", "n0"]);
        assert_eq!(names(Some("School"), &[]), ["late"]);
        assert_eq!(names(Some(""), &[]), ["today"]);
        assert_eq!(names(Some("Work"), &[]).len(), 12);
        assert_eq!(names(None, &["School/Math".into()]), ["late"]);
    }

    #[test]
    fn a_deleted_task_goes_back_exactly_or_to_the_end_of_a_changed_file() {
        let before = "- [ ] a\n    - [ ] step\n\n## Later\n- [ ] b";
        let d = Deleted {
            path: PathBuf::new(),
            raw_text: "a".into(),
            before: before.into(),
            after: edits::remove_task(before, 0).text,
            entry: edits::task_entry(before, 0),
        };
        assert_eq!(d.restore(&d.after).text, before);
        assert_eq!(
            d.restore("- [ ] c\n").text,
            "- [ ] c\n- [ ] a\n    - [ ] step\n"
        );
    }

    #[test]
    fn a_bad_stored_value_falls_back_and_keeps_the_rest() {
        let s: Settings = serde_json::from_slice(
            br##"{"mode":"neon","accent":"#abc","painting":7,"shelf":"x","idle_minutes":7}"##,
        )
        .unwrap();
        assert_eq!((s.mode.as_str(), s.accent.as_str()), ("system", "painting"));
        assert_eq!(s.painting, "snow");
        assert_eq!(s.shelf, Shelf::from_value(&json!(null)));
        assert_eq!(s.idle_minutes, 7);
    }

    fn migrated(theme: &str) -> Settings {
        let stored = format!(r#"{{"theme":{theme},"idle_minutes":7}}"#);
        serde_json::from_str::<Settings>(&stored)
            .unwrap()
            .migrated()
    }

    #[test]
    fn an_old_theme_becomes_a_mode_once() {
        for (theme, mode) in [
            (r#""keel-dark""#, "dark"),
            (r#""midnight""#, "dark"),
            (r#""system""#, "system"),
            (r#""keel-light""#, "light"),
            (r#""paper""#, "light"),
            (r#""forest""#, "light"),
            (r#""ocean""#, "light"),
            (r#""sunset""#, "light"),
            (r#""high-contrast""#, "light"),
            (r#""mono""#, "light"),
            (r#""neon""#, "system"),
            ("7", "system"),
        ] {
            let s = migrated(theme);
            assert_eq!(s.mode, mode, "theme {theme}");
            assert_eq!(s.idle_minutes, 7);
            // Not written back.
            assert!(serde_json::to_value(&s).unwrap().get("theme").is_none());
        }
    }

    #[test]
    fn a_migrated_theme_is_saved_as_a_mode_and_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("keel-theme-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, br#"{"theme":"midnight","idle_minutes":7}"#).unwrap();
        let keel = Keel::load(path.clone());
        keel.update(|s| s.accent = "#112233".into()).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        let again = Keel::load(path).settings.lock().unwrap().clone();
        let _ = fs::remove_dir_all(&dir);
        assert!(!saved.contains("theme"), "{saved}");
        assert_eq!(
            (again.mode.as_str(), again.accent.as_str()),
            ("dark", "#112233")
        );
        assert_eq!(again.idle_minutes, 7);
    }
}
