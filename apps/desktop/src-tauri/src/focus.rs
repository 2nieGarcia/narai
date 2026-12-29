//! The lock-in session: a pure model of its time (tested below), plus the two read-only Windows
//! probes the watcher uses. Rust owns the session, so no window state can lose or stall it.

use std::time::{Duration, Instant};

use serde::Serialize;

/// An inline prompt shown inside Narai's own window. Only a drift past the grace also gets a
/// Windows notification (see `toast`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Nudge {
    /// No keyboard or mouse input anywhere on the PC for `minutes`.
    Idle { minutes: u64 },
    /// Paused for longer than the pause limit.
    Paused,
    /// A window matching the distraction list stayed in front past the drift grace.
    Drift { app: String },
}

/// The user's thresholds, from settings. A zero idle or pause limit switches that check off; a
/// zero drift grace raises the drift alert the moment a distraction is in front.
#[derive(Clone, Copy)]
pub struct Limits {
    pub idle: Duration,
    pub pause: Duration,
    pub drift: Duration,
    /// Stop the clock once a drift passes the grace, until the user is back.
    pub pause_on_drift: bool,
}

/// How to raise a nudge: a quiet taskbar flash, or the drift alert (`BringBack`): a Windows
/// notification over the distraction and a taskbar flash that lasts until Narai is opened. Narai's
/// window never jumps to the front.
#[derive(Debug, PartialEq, Eq)]
pub enum Alert {
    Flash,
    BringBack,
}

pub struct Session {
    pub id: u64,
    pub label: Option<String>,
    /// Bucket the lock-in is for ("" = root Tasks); can change mid-session without touching the clock.
    pub bucket: Option<String>,
    /// `None` counts up and never finishes by itself.
    pub planned: Option<Duration>,
    pub nudge: Option<Nudge>,
    /// Times a distracting window came to the front this session.
    pub drifts: u32,
    /// When the current stretch in a distracting window began.
    pub drift_since: Option<Instant>,
    /// The idle nudge fires once per idle stretch, not every check.
    pub idle_nudged: bool,
    /// Local wall-clock `HH:MM` when the session began, written to the log line.
    pub started_at: String,
    started: Instant,
    paused_total: Duration,
    paused_since: Option<Instant>,
    /// Drift pauses, kept apart from the user's own pauses so they never meet the pause limit.
    drifted_total: Duration,
    drifted_since: Option<Instant>,
}

/// What the screen needs to draw the session.
#[derive(Clone, Debug, Serialize)]
pub struct FocusStatus {
    pub label: Option<String>,
    pub bucket: Option<String>,
    pub planned_minutes: Option<u64>,
    /// Active time so far (pauses and drift pauses excluded), the rule logged time uses.
    pub elapsed_ms: u64,
    /// Time left on the clock; frozen while paused. 0 when counting up.
    pub remaining_ms: u64,
    pub paused: bool,
    /// Paused by Narai because a distraction is in front, not by the user.
    pub drift_paused: bool,
    pub nudge: Option<Nudge>,
    pub drifts: u32,
}

impl Session {
    pub fn new(id: u64, label: Option<String>, planned: Option<Duration>, now: Instant) -> Self {
        Session {
            id,
            label,
            bucket: None,
            planned,
            nudge: None,
            drifts: 0,
            drift_since: None,
            idle_nudged: false,
            started_at: keel_fs::now_hhmm(),
            started: now,
            paused_total: Duration::ZERO,
            paused_since: None,
            drifted_total: Duration::ZERO,
            drifted_since: None,
        }
    }

    /// Time actually spent locked in: wall time minus every pause, the current one included.
    pub fn active(&self, now: Instant) -> Duration {
        let pausing = self
            .paused_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        let drifting = self
            .drifted_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        now.saturating_duration_since(self.started)
            .saturating_sub(self.paused_total)
            .saturating_sub(pausing)
            .saturating_sub(self.drifted_total)
            .saturating_sub(drifting)
    }

    pub fn is_paused(&self) -> bool {
        self.paused_since.is_some()
    }

    pub fn is_drift_paused(&self) -> bool {
        self.drifted_since.is_some()
    }

    /// The user is back from a distraction: restart the clock and start any next drift afresh.
    pub fn end_drift(&mut self, now: Instant) {
        if let Some(since) = self.drifted_since.take() {
            self.drifted_total += now.saturating_duration_since(since);
        }
        self.drift_since = None;
    }

    /// "Still on it" / "Back to work": clear the prompt and carry on.
    pub fn dismiss(&mut self, now: Instant) {
        self.nudge = None;
        self.end_drift(now);
    }

    pub fn pause(&mut self, now: Instant) {
        // A drift is over once the user acts in Narai, so the two never take the same time out.
        self.end_drift(now);
        self.paused_since.get_or_insert(now);
    }

    pub fn resume(&mut self, now: Instant) {
        if let Some(since) = self.paused_since.take() {
            self.paused_total += now.saturating_duration_since(since);
        }
        self.end_drift(now);
        if self.nudge == Some(Nudge::Paused) {
            self.nudge = None;
        }
    }

    /// The PC slept for `gap`: that is not active time. A pause already leaves it out.
    pub fn skip(&mut self, gap: Duration) {
        if !self.is_paused() && !self.is_drift_paused() {
            self.paused_total += gap;
        }
    }

    pub fn is_done(&self, now: Instant) -> bool {
        !self.is_paused() && self.planned.is_some_and(|p| self.active(now) >= p)
    }

    pub fn pause_overdue(&self, now: Instant, limit: Duration) -> bool {
        self.paused_since
            .is_some_and(|since| now.saturating_duration_since(since) >= limit)
    }

    /// Whole minutes done, never more than planned: a laptop asleep through the end must not
    /// inflate the record, and pauses never count.
    pub fn logged_minutes(&self, now: Instant) -> u32 {
        let active = self.active(now);
        (self.planned.map_or(active, |p| active.min(p)).as_secs() / 60) as u32
    }

    /// One watcher second. `idle` is the PC's idle time when it was probed this second; `drift` is
    /// `Some(match)` when the front window was probed. Sets at most one new nudge and says how
    /// loudly to raise it. Pure, so every rule here is tested without Windows.
    pub fn step(
        &mut self,
        now: Instant,
        idle: Option<Duration>,
        drift: Option<Option<&str>>,
        limits: Limits,
    ) -> Option<Alert> {
        if !limits.pause.is_zero()
            && self.pause_overdue(now, limits.pause)
            && self.nudge != Some(Nudge::Paused)
        {
            self.nudge = Some(Nudge::Paused);
            return Some(Alert::Flash);
        }
        if self.is_paused() {
            return None;
        }
        // While drift-paused the drift prompt stays the one shown; a video playing is not news.
        if let Some(idle) = idle.filter(|_| !limits.idle.is_zero() && !self.is_drift_paused()) {
            if idle < limits.idle {
                self.idle_nudged = false;
            } else if !self.idle_nudged {
                self.idle_nudged = true;
                self.nudge = Some(Nudge::Idle {
                    minutes: idle.as_secs() / 60,
                });
                return Some(Alert::Flash);
            }
        }
        match drift {
            Some(Some(app)) => {
                if self.drift_since.is_none() {
                    self.drifts += 1;
                    self.drift_since = Some(now);
                }
                let since = self.drift_since.unwrap_or(now);
                let showing = matches!(self.nudge, Some(Nudge::Drift { .. }));
                let past = now.saturating_duration_since(since) >= limits.drift;
                if past && limits.pause_on_drift {
                    // Backdated to the first sight: the grace was spent on the distraction too.
                    self.drifted_since.get_or_insert(since);
                }
                if past && !showing {
                    self.nudge = Some(Nudge::Drift {
                        app: app.to_string(),
                    });
                    return Some(Alert::BringBack);
                }
                if since == now {
                    return Some(Alert::Flash); // First moment in a distraction: a quiet flash.
                }
            }
            // Leaving inside the grace forgets the glance. A drift past it waits for "Back to
            // work" or Resume: Narai itself comes to the front when the user looks at it.
            Some(None) if !self.is_drift_paused() => self.drift_since = None,
            Some(None) => {}
            None => {}
        }
        None
    }

    pub fn status(&self, now: Instant) -> FocusStatus {
        FocusStatus {
            bucket: self.bucket.clone(),
            label: self.label.clone(),
            planned_minutes: self.planned.map(|p| p.as_secs() / 60),
            elapsed_ms: self.active(now).as_millis() as u64,
            remaining_ms: self
                .planned
                .map_or(0, |p| p.saturating_sub(self.active(now)).as_millis() as u64),
            paused: self.is_paused(),
            drift_paused: self.is_drift_paused(),
            nudge: self.nudge.clone(),
            drifts: self.drifts,
        }
    }
}

/// The Windows notification to show with `alert`, if any. Only a drift past the grace gets one:
/// Windows will not let a background app take focus, so the toast is the signal that always lands.
pub fn toast(alert: Option<&Alert>, nudge: Option<&Nudge>) -> Option<String> {
    let (Some(Alert::BringBack), Some(Nudge::Drift { app })) = (alert, nudge) else {
        return None;
    };
    let mut name = app.chars();
    let name: String = name.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(name).collect()
    });
    Some(format!("You got distracted by {name}. Back to work?"))
}

/// Top-left corner, in physical pixels, that centres a `card` on a monitor at `origin` of `size`.
/// Monitors left of or above the primary one have negative origins.
pub fn centered(origin: (i32, i32), size: (u32, u32), card: (u32, u32)) -> (i32, i32) {
    let half_gap = |space: u32, item: u32| (space.saturating_sub(item) / 2) as i32;
    (
        origin.0 + half_gap(size.0, card.0),
        origin.1 + half_gap(size.1, card.1),
    )
}

/// The first entry of `list` that appears in a window title, case-insensitively. Only the user's
/// own short list is checked, so everything else (a Google search, an editor) is never touched.
pub fn distraction<'a>(title: &str, list: &'a [String]) -> Option<&'a str> {
    let title = title.to_lowercase();
    list.iter()
        .map(|word| word.trim())
        .find(|word| !word.is_empty() && title.contains(&word.to_lowercase()))
}

/// How long since the last keyboard or mouse input anywhere on this PC. System-wide on purpose:
/// working in another app is not idleness.
#[cfg(windows)]
pub fn idle_for() -> Option<Duration> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, correctly sized LASTINPUTINFO that outlives the call.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // Both counters wrap every ~49.7 days; wrapping subtraction keeps the difference right.
    let ms = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
    Some(Duration::from_millis(ms as u64))
}

/// Linux has no one call for this: ask the desktop over D-Bus. GNOME answers on Mutter's
/// IdleMonitor; KDE and most others on org.freedesktop.ScreenSaver. Both reply in milliseconds.
#[cfg(target_os = "linux")]
pub fn idle_for() -> Option<Duration> {
    use std::sync::OnceLock;
    use zbus::blocking::Connection;

    static BUS: OnceLock<Option<Connection>> = OnceLock::new();
    let bus = BUS.get_or_init(|| Connection::session().ok()).as_ref()?;
    let ask = |service, path, interface, method| {
        bus.call_method(Some(service), path, Some(interface), method, &())
            .ok()
    };
    if let Some(reply) = ask(
        "org.gnome.Mutter.IdleMonitor",
        "/org/gnome/Mutter/IdleMonitor/Core",
        "org.gnome.Mutter.IdleMonitor",
        "GetIdletime",
    ) && let Ok(ms) = reply.body().deserialize::<u64>()
    {
        return Some(Duration::from_millis(ms));
    }
    let reply = ask(
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "GetSessionIdleTime",
    )?;
    let ms = reply.body().deserialize::<u32>().ok()?;
    Some(Duration::from_millis(ms.into()))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn idle_for() -> Option<Duration> {
    None
}

/// Whether Narai can see the front window's title here. Wayland deliberately hides other apps'
/// windows, and XWayland's DISPLAY only shows X11 apps, so X11 counts only without Wayland.
pub fn drift_available() -> bool {
    cfg!(windows)
        || (cfg!(target_os = "linux")
            && x11_session(
                std::env::var_os("DISPLAY").as_deref(),
                std::env::var_os("WAYLAND_DISPLAY").as_deref(),
            ))
}

/// A plain X11 session: DISPLAY set and WAYLAND_DISPLAY not.
fn x11_session(display: Option<&std::ffi::OsStr>, wayland: Option<&std::ffi::OsStr>) -> bool {
    display.is_some_and(|d| !d.is_empty()) && wayland.is_none_or(|w| w.is_empty())
}

/// The title of the window in front, read only during a lock-in and never stored.
#[cfg(windows)]
pub fn foreground_title() -> Option<String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};

    let mut buf = [0u16; 512];
    // SAFETY: the buffer pointer and length describe `buf`, which outlives the call.
    let len = unsafe { GetWindowTextW(GetForegroundWindow(), buf.as_mut_ptr(), buf.len() as i32) };
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// X11 only: the root window's `_NET_ACTIVE_WINDOW`, then that window's `_NET_WM_NAME`.
#[cfg(target_os = "linux")]
pub fn foreground_title() -> Option<String> {
    use std::sync::Mutex;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
    use x11rb::rust_connection::RustConnection;

    struct X {
        conn: RustConnection,
        root: Window,
        active: u32,
        name: u32,
        utf8: u32,
    }
    fn connect() -> Option<X> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atom = |name: &[u8]| Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom);
        let (active, name, utf8) = (
            atom(b"_NET_ACTIVE_WINDOW")?,
            atom(b"_NET_WM_NAME")?,
            atom(b"UTF8_STRING")?,
        );
        Some(X {
            conn,
            root,
            active,
            name,
            utf8,
        })
    }

    // Not a OnceLock: at sign-in Narai can start before the display is up, and a failed connect
    // must not disable drift for the whole run. A connection that errors is dropped and retried.
    static DISPLAY: Mutex<Option<X>> = Mutex::new(None);
    if !drift_available() {
        return None;
    }
    /// Err only when the root query fails, which means the connection is gone.
    fn read(x: &X) -> Result<Option<String>, ()> {
        let prop = |window, property, kind, len| {
            x.conn
                .get_property(false, window, property, kind, 0, len)
                .ok()?
                .reply()
                .ok()
        };
        let reply = prop(x.root, x.active, AtomEnum::WINDOW.into(), 1).ok_or(())?;
        let Some(front) = reply
            .value32()
            .and_then(|mut v| v.next())
            .filter(|&w| w != 0)
        else {
            return Ok(None);
        };
        // Some apps set only the old Latin-1 WM_NAME, not _NET_WM_NAME.
        let title = prop(front, x.name, x.utf8, 1024)
            .map(|r| r.value)
            .filter(|v| !v.is_empty())
            .or_else(|| {
                prop(
                    front,
                    AtomEnum::WM_NAME.into(),
                    AtomEnum::STRING.into(),
                    1024,
                )
                .map(|r| r.value)
            })
            .unwrap_or_default();
        Ok((!title.is_empty()).then(|| String::from_utf8_lossy(&title).into_owned()))
    }

    let mut slot = DISPLAY.lock().unwrap();
    let x = match slot.take() {
        Some(x) => x,
        None => connect()?,
    };
    let title = read(&x);
    if title.is_ok() {
        *slot = Some(x);
    }
    title.ok().flatten()
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn foreground_title() -> Option<String> {
    None
}

/// A session label as the user typed it: whitespace collapsed, and nothing at all means no label.
pub fn clean_label(label: Option<String>) -> Option<String> {
    label
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_label_collapses_whitespace_and_drops_empty() {
        assert_eq!(clean_label(None), None);
        assert_eq!(clean_label(Some("".into())), None);
        assert_eq!(clean_label(Some("   ".into())), None);
        assert_eq!(
            clean_label(Some("  Write   ch 3 ".into())),
            Some("Write ch 3".into())
        );
    }

    const PAUSE_LIMIT: Duration = Duration::from_secs(5 * 60);

    const LIMITS: Limits = Limits {
        idle: Duration::from_secs(5 * 60),
        pause: PAUSE_LIMIT,
        drift: Duration::from_secs(20),
        pause_on_drift: true,
    };

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn a_zero_grace_brings_narai_back_at_once_and_zero_limits_switch_checks_off() {
        let off = Limits {
            idle: Duration::ZERO,
            pause: Duration::ZERO,
            drift: Duration::ZERO,
            pause_on_drift: false,
        };
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        assert_eq!(s.step(t0, Some(min(60)), None, off), None, "idle check off");
        assert_eq!(
            s.step(t0, None, Some(Some("instagram")), off),
            Some(Alert::BringBack)
        );
        assert_eq!(s.drifts, 1);

        let mut p = Session::new(2, None, Some(min(25)), t0);
        p.pause(t0);
        assert_eq!(
            p.step(t0 + min(90), None, None, off),
            None,
            "pause limit off"
        );
    }

    #[test]
    fn a_night_asleep_is_not_focus_time_and_a_pause_is_not_taken_out_twice() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        s.skip(min(480));
        assert!(!s.is_done(t0 + min(490)));
        assert_eq!(s.logged_minutes(t0 + min(490)), 10);
        s.pause(t0 + min(490));
        s.skip(min(60));
        s.resume(t0 + min(550));
        assert_eq!(s.logged_minutes(t0 + min(552)), 12);
    }

    #[test]
    fn a_distracting_window_flashes_first_and_brings_narai_back_after_the_grace() {
        let t0 = Instant::now();
        let mut s = Session::new(1, Some("Essay".into()), Some(min(25)), t0);
        assert_eq!(
            s.step(t0 + secs(2), None, Some(Some("instagram")), LIMITS),
            Some(Alert::Flash)
        );
        assert_eq!(s.drifts, 1);
        assert_eq!(
            s.step(t0 + secs(12), None, Some(Some("instagram")), LIMITS),
            None
        );
        assert_eq!(
            s.step(t0 + secs(22), None, Some(Some("instagram")), LIMITS),
            Some(Alert::BringBack)
        );
        assert_eq!(
            s.nudge,
            Some(Nudge::Drift {
                app: "instagram".into()
            })
        );
        // The prompt is showing: no second alert while it stays up.
        assert_eq!(
            s.step(t0 + secs(30), None, Some(Some("instagram")), LIMITS),
            None
        );
    }

    #[test]
    fn the_drift_card_is_centred_on_its_monitor_even_left_of_the_primary_one() {
        assert_eq!(centered((0, 0), (1920, 1080), (630, 300)), (645, 390));
        assert_eq!(centered((-1920, 0), (1920, 1080), (630, 300)), (-1275, 390));
        // A card larger than a tiny monitor still starts on it rather than above-left of it.
        assert_eq!(centered((100, 50), (400, 200), (630, 300)), (100, 50));
    }

    #[test]
    fn only_the_drift_that_brings_narai_back_shows_a_notification() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let at = |t: u64, s: &mut Session| {
            let alert = s.step(t0 + secs(t), None, Some(Some("instagram")), LIMITS);
            toast(alert.as_ref(), s.nudge.as_ref())
        };
        assert_eq!(at(2, &mut s), None, "the first moment only flashes");
        assert_eq!(at(12, &mut s), None, "still inside the grace");
        assert_eq!(
            at(22, &mut s),
            Some("You got distracted by Instagram. Back to work?".into())
        );
        assert_eq!(at(30, &mut s), None, "one toast per drift, not every check");

        // Idle and pause prompts stay inside Narai's window.
        let idle = Nudge::Idle { minutes: 6 };
        assert_eq!(toast(Some(&Alert::Flash), Some(&idle)), None);
        assert_eq!(toast(Some(&Alert::Flash), Some(&Nudge::Paused)), None);
    }

    #[test]
    fn leaving_the_distraction_resets_the_grace_and_a_return_counts_again() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        s.step(t0 + secs(2), None, Some(Some("facebook")), LIMITS);
        s.step(t0 + secs(4), None, Some(None), LIMITS);
        assert_eq!(
            s.step(t0 + secs(30), None, Some(Some("facebook")), LIMITS),
            Some(Alert::Flash)
        );
        assert_eq!(s.drifts, 2);
        // Seconds without a probe change nothing; the next matching probe past the grace does.
        assert_eq!(s.step(t0 + secs(40), None, None, LIMITS), None);
        assert_eq!(
            s.step(t0 + secs(60), None, Some(Some("facebook")), LIMITS),
            Some(Alert::BringBack)
        );
    }

    #[test]
    fn a_drift_past_the_grace_stops_the_clock_from_the_first_sight_of_it() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let insta = Some(Some("instagram"));
        s.step(t0 + secs(2), None, insta, LIMITS);
        assert!(
            !s.is_drift_paused(),
            "a glance inside the grace is not a drift"
        );
        assert_eq!(s.active(t0 + secs(12)), secs(12));
        assert_eq!(
            s.step(t0 + secs(22), None, insta, LIMITS),
            Some(Alert::BringBack)
        );
        assert!(s.is_drift_paused());
        // The whole stretch is taken out, the grace included: only the 2 s before it count.
        assert_eq!(s.active(t0 + secs(60)), secs(2));
        let status = s.status(t0 + secs(60));
        assert!(status.drift_paused && !status.paused);
        assert_eq!(status.remaining_ms, (min(25) - secs(2)).as_millis() as u64);
    }

    #[test]
    fn a_drift_pause_never_meets_the_pause_limit_or_the_idle_check() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let insta = Some(Some("instagram"));
        s.step(t0, None, insta, LIMITS);
        s.step(t0 + secs(20), None, insta, LIMITS);
        assert!(!s.pause_overdue(t0 + min(30), PAUSE_LIMIT));
        assert_eq!(s.step(t0 + min(30), Some(min(30)), insta, LIMITS), None);
        assert_eq!(
            s.nudge,
            Some(Nudge::Drift {
                app: "instagram".into()
            })
        );
        assert!(!s.is_done(t0 + min(60)), "the clock is stopped");
    }

    #[test]
    fn a_drift_pause_holds_until_the_user_answers_it() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let insta = Some(Some("instagram"));
        s.step(t0 + min(5), None, insta, LIMITS);
        s.step(t0 + min(5) + secs(20), None, insta, LIMITS);
        // Narai or any other window coming to the front does not restart the clock.
        assert_eq!(s.step(t0 + min(15), None, Some(None), LIMITS), None);
        assert!(s.is_drift_paused());
        s.dismiss(t0 + min(15));
        // Ten minutes on Instagram, then ten back at work: 15 minutes logged, not 25.
        assert_eq!(s.logged_minutes(t0 + min(25)), 15);
        // The prompt stays until answered, but a second drift still stops the clock.
        s.step(t0 + min(16), None, insta, LIMITS);
        s.step(t0 + min(16) + secs(20), None, insta, LIMITS);
        assert!(s.is_drift_paused());
        assert_eq!(s.drifts, 2);
        assert_eq!(s.active(t0 + min(20)), min(6));
    }

    #[test]
    fn back_to_work_restarts_the_clock_and_clears_the_prompt() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let insta = Some(Some("instagram"));
        s.step(t0 + min(1), None, insta, LIMITS);
        s.step(t0 + min(2), None, insta, LIMITS);
        s.dismiss(t0 + min(4));
        assert_eq!(s.nudge, None);
        assert!(!s.is_drift_paused());
        assert_eq!(s.active(t0 + min(5)), min(2));
        // Resume on the clock controls does the same.
        s.step(t0 + min(6), None, insta, LIMITS);
        s.step(t0 + min(7), None, insta, LIMITS);
        s.resume(t0 + min(8));
        assert!(!s.is_drift_paused());
        assert_eq!(s.active(t0 + min(9)), min(4));
    }

    #[test]
    fn a_manual_pause_and_a_drift_never_take_the_same_time_out_twice() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let insta = Some(Some("instagram"));
        s.step(t0 + min(1), None, insta, LIMITS);
        s.pause(t0 + min(1) + secs(5));
        s.resume(t0 + min(10));
        s.step(t0 + min(11), None, insta, LIMITS);
        s.step(t0 + min(11) + secs(20), None, insta, LIMITS);
        assert!(s.is_drift_paused());
        // 1:05 before the pause, then 10:00 to 11:00 before the new drift.
        assert_eq!(s.active(t0 + min(20)), min(2) + secs(5));
        // Pausing by hand during a drift pause hands the time over instead of doubling it.
        s.pause(t0 + min(20));
        assert!(!s.is_drift_paused());
        assert_eq!(s.active(t0 + min(30)), min(2) + secs(5));
    }

    #[test]
    fn with_the_setting_off_a_drift_only_brings_narai_back() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        let limits = Limits {
            pause_on_drift: false,
            ..LIMITS
        };
        let insta = Some(Some("instagram"));
        s.step(t0, None, insta, limits);
        assert_eq!(
            s.step(t0 + secs(20), None, insta, limits),
            Some(Alert::BringBack)
        );
        assert!(!s.is_drift_paused());
        assert_eq!(s.active(t0 + min(3)), min(3));
    }

    #[test]
    fn idle_nudges_once_per_idle_stretch() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(50)), t0);
        assert_eq!(s.step(t0, Some(min(4)), None, LIMITS), None);
        assert_eq!(s.step(t0, Some(min(6)), None, LIMITS), Some(Alert::Flash));
        assert_eq!(s.nudge, Some(Nudge::Idle { minutes: 6 }));
        s.nudge = None; // "Still on it"
        assert_eq!(
            s.step(t0, Some(min(7)), None, LIMITS),
            None,
            "same stretch, no repeat"
        );
        assert_eq!(s.step(t0, Some(secs(3)), None, LIMITS), None);
        assert_eq!(
            s.step(t0, Some(min(5)), None, LIMITS),
            Some(Alert::Flash),
            "a new stretch"
        );
    }

    #[test]
    fn a_paused_session_only_ever_asks_about_the_pause() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        s.pause(t0);
        assert_eq!(
            s.step(t0 + min(1), Some(min(30)), Some(Some("instagram")), LIMITS),
            None
        );
        assert_eq!(
            s.step(t0 + PAUSE_LIMIT, None, None, LIMITS),
            Some(Alert::Flash)
        );
        assert_eq!(s.nudge, Some(Nudge::Paused));
        assert_eq!(s.step(t0 + PAUSE_LIMIT + secs(1), None, None, LIMITS), None);
    }

    fn min(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    #[test]
    fn pauses_do_not_count_as_locked_in_time() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        s.pause(t0 + min(10));
        // Pausing twice does not restart the pause clock.
        s.pause(t0 + min(11));
        assert_eq!(s.active(t0 + min(12)), min(10));
        s.resume(t0 + min(13));
        assert_eq!(s.active(t0 + min(20)), min(17));
        assert_eq!(
            s.status(t0 + min(20)).remaining_ms,
            min(8).as_millis() as u64
        );
    }

    #[test]
    fn a_session_is_done_only_when_running_and_out_of_time() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        assert!(!s.is_done(t0 + min(24)));
        s.pause(t0 + min(24));
        assert!(
            !s.is_done(t0 + min(40)),
            "a paused session never finishes on its own"
        );
        s.resume(t0 + min(40));
        assert!(s.is_done(t0 + min(41)));
    }

    #[test]
    fn a_pause_is_overdue_after_the_limit_and_resuming_clears_the_prompt() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, Some(min(25)), t0);
        s.pause(t0);
        assert!(!s.pause_overdue(t0 + PAUSE_LIMIT - Duration::from_secs(1), PAUSE_LIMIT));
        assert!(s.pause_overdue(t0 + PAUSE_LIMIT, PAUSE_LIMIT));
        s.nudge = Some(Nudge::Paused);
        s.resume(t0 + PAUSE_LIMIT);
        assert_eq!(s.nudge, None);
        assert!(!s.pause_overdue(t0 + min(30), PAUSE_LIMIT));
    }

    #[test]
    fn logged_minutes_counts_whole_minutes_done_and_never_more_than_planned() {
        let t0 = Instant::now();
        let s = Session::new(1, None, Some(min(25)), t0);
        assert_eq!(s.logged_minutes(t0 + Duration::from_secs(12 * 60 + 59)), 12);
        assert_eq!(s.logged_minutes(t0 + Duration::from_secs(59)), 0);
        // Laptop slept through the end: the session counts as planned, not as hours.
        assert_eq!(s.logged_minutes(t0 + min(180)), 25);
    }

    #[test]
    fn a_count_up_session_never_finishes_by_itself_and_keeps_counting() {
        let t0 = Instant::now();
        let s = Session::new(1, None, None, t0);
        assert!(!s.is_done(t0 + min(600)));
        assert_eq!(s.logged_minutes(t0 + min(90)), 90);
    }

    #[test]
    fn a_count_up_leaves_pauses_out_of_elapsed_and_logged_time() {
        let t0 = Instant::now();
        let mut s = Session::new(1, None, None, t0);
        s.pause(t0 + min(10));
        s.resume(t0 + min(15));
        let now = t0 + min(30);
        assert_eq!(s.status(now).elapsed_ms, 25 * 60_000);
        assert_eq!(s.logged_minutes(now), 25);
        s.pause(now);
        assert_eq!(s.status(now + min(40)).elapsed_ms, 25 * 60_000, "frozen");
    }

    #[test]
    fn a_count_up_status_has_no_plan_and_no_remaining_time() {
        let t0 = Instant::now();
        let st = Session::new(1, None, None, t0).status(t0 + min(3));
        assert_eq!(st.planned_minutes, None);
        assert_eq!(st.remaining_ms, 0);
        assert_eq!(st.elapsed_ms, 3 * 60_000);
        let st = Session::new(1, None, Some(min(25)), t0).status(t0 + min(3));
        assert_eq!(st.planned_minutes, Some(25));
        assert_eq!(st.remaining_ms, 22 * 60_000);
        assert_eq!(st.elapsed_ms, 3 * 60_000);
    }

    #[test]
    fn distraction_matches_only_the_users_own_list() {
        let list = vec![
            "instagram".to_string(),
            " Facebook ".to_string(),
            String::new(),
        ];
        assert_eq!(
            distraction("(3) Instagram • Google Chrome", &list),
            Some("instagram")
        );
        assert_eq!(
            distraction("Facebook - Microsoft Edge", &list),
            Some("Facebook")
        );
        assert_eq!(
            distraction("tauri window - Google Search - Google Chrome", &list),
            None
        );
        assert_eq!(distraction("Narai", &list), None);
    }

    #[test]
    fn window_titles_are_read_only_in_a_plain_x11_session() {
        let os = |s: &'static str| Some(std::ffi::OsStr::new(s));
        assert!(x11_session(os(":0"), None));
        assert!(x11_session(os(":0"), os("")));
        // XWayland sets DISPLAY too, but it only sees X11 apps, not the window in front.
        assert!(!x11_session(os(":0"), os("wayland-0")));
        assert!(!x11_session(None, os("wayland-0")));
        assert!(!x11_session(os(""), None));
        assert!(!x11_session(None, None));
    }
}
