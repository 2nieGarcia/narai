# Architecture

The decisions here are the ones that are expensive to reverse. Everything else is an
implementation detail and should be changed freely.

## The shape

```
crates/keel-core/  Pure Rust. Parse, model, compute, produce edited text. Zero I/O.
crates/keel-fs/    The filesystem port: load, read-verify-write, atomic replace, conflict scan.
apps/desktop/      Tauri 2 shell + TypeScript UI. Thin.
```

What an assistant may do is one list, `apps/desktop/src-tauri/src/actions.rs` ([ACTIONS.md](ACTIONS.md)).

`keel-core` takes file text in and returns file text out. It never opens a file, never reaches
the network, and never reads a clock: callers hand it `today`. This is enforced by
`crates/keel-core/tests/purity.rs`, because it is easy to violate by accident and invisible in
review once violated.

Two things follow from that constraint, and they are the reason for it:

1. The entire format layer is testable exhaustively without a disk — which is what makes the
   property tests in `crates/keel-core/tests/preservation.rs` possible at all.
2. The shell is replaceable. Moving from Tauri to Electron, or adding a phone client later, means
   reimplementing `fs`, not rewriting the product.

## Decisions worth defending

### Markdown is canonical; there is no database

Not even SQLite. Ten years of daily notes is roughly 3,650 files and under a megabyte. Parsing them
is cheap (about 30 ms); *opening* them is not. On Windows each open costs about 70 µs warm and over
a millisecond for a file the antivirus has not scanned yet, and in a OneDrive Files On-Demand folder
opening a file downloads it. So a load lists `daily/` (about 2 ms for 3,650 names) but opens only
the days the views need (`history_start`: the 30-day stats window). Measured: about 9 ms for a
ten-year vault, against 270 ms when every file is opened.

An in-memory model rebuilt from the files on every load is simpler, always correct, and
*structurally incapable* of drifting from them. The "cache must be rebuildable" problem disappears
when there is no cache. Revisit only if profiling on a real vault says otherwise.

### Completions live in the daily file, not the habit file

The daily file is append-mostly and becomes effectively immutable once the day passes. So the blast
radius of any sync conflict is a single day — almost always *today*, the one day whose contents a
user can reconstruct from memory.

Storing history inside each habit file would instead make every habit file hot, ever-growing, and
writable forever. Habit files are therefore written only when the user edits a habit, never by the
act of completing one.

### Habits are matched by name, not by an embedded ID

An opaque ID on every line would be more robust. It would also make every file uglier, and
readability is the higher priority. The cost is paid explicitly: names must be unique, renaming
adds an alias, and an unmatched line becomes an orphan that is surfaced and never touched.

### Dates are local calendar dates, with no timestamps anywhere

"Did I do it today?" is a question about the local calendar, not an instant. Two devices in
different timezones or with skewed clocks cannot disagree about which day a completion belongs to.
This removes a whole category of sync bug by construction rather than by careful handling.

**Day starts at** (issue #73) moves the hour the date changes, 00:00 to 11:00. It lives in one place,
`keel_fs::today()`, which every command asks for the date, so no reader or writer can disagree. It
is a per-PC setting, not part of the vault: two devices with different hours write to different
dates between those hours, which is what each was told to do. A lock-in that runs across the
boundary is logged whole to the day it ends, exactly as at midnight, because a past day is never
written (spec section 4).

### Buckets are files, and a move copies before it removes

A bucket is a Markdown file under `tasks/` (`School/Math` is `tasks/School/Math.md`); `tasks.md`
stays the root. Moving a task writes it to the target file first, then removes it from the source,
so a crash or a sync conflict can leave a double but never lose the task.

### A linked folder is one file outside the vault

A project folder can be linked, and the `narai.md` inside it is a top level bucket. Narai reads and
writes that file and nothing else there, so a project's tasks are versioned with the project. The
list of links is per PC in `settings.json`, because paths differ between PCs. A missing folder or
file is never created by a write: a moved drive or another git branch must not grow a stray file.
A symlink is never followed. If the vault has its own bucket by the same name, that one wins.
Changes are picked up by looking at each file's size and time every two seconds; a file watcher
would be a new dependency for one file per link.

### Only today's sessions can be edited

Spec section 4 makes a past day immutable, so a logged lock-in session can be corrected or deleted
only in today's file. Each edit is a one-line splice, found again by its line, minutes and label,
and refused with "changed somewhere else" if the file moved underneath the screen.

### Sync is a filesystem problem, not a server problem

The app ships no sync code and knows about no provider. It runs on top of Syncthing, iCloud Drive,
Dropbox, OneDrive or Git. What it owes the user is behaving well when files change underneath it:

1. **Semantic, line-level edits** — never whole-file serialisation.
2. **Read-verify-write** — hash at read; re-stat and re-hash before writing; if it changed, re-read
   and re-apply the *intent* ("tick Read") rather than overwriting.
3. **Atomic replace** — temp file in the same directory, flush, fsync, rename over. On Windows this
   needs retry-with-backoff: antivirus, OneDrive and Obsidian all take transient locks.
4. **Never hold locks**, so sync clients always have free access.
5. **Quarantine unparseable files** — surfaced read-only, never written.
6. **Surface conflict copies**, never delete them.
7. **Trash, not delete** — archiving is explicit and reversible.

Rules 2, 3 and 5 belong to `keel-fs`. Rules 1, 5 and 6 are already in `keel-core`.

Two devices editing the same day still produce a conflict copy. That is inherent to filesystem sync
and no client-side design removes it. The goal is that it is always recoverable and visible, never
silent.

### No streak counter

A product decision encoded as an architectural one, because it is cheap to honour now and very hard
to walk back once the UI has trained you to chase a number. `should_nudge` fires only when the
previous scheduled day was missed and today is not yet done, and it disappears on completion — so
it can never accumulate into a running tally of failure.

### The shell is thin, and in Rust

The desktop app is Tauri 2: every rule above lives in `keel-core` and `keel-fs`, and the screen
is a few hundred lines of plain TypeScript (no framework, no bundler) that renders what a command
returns. Each command loads the vault fresh, applies one edit through `keel_fs::edit`, and answers
with a new screen, so the screen can never hold state that disagrees with the files.

- **No file watcher.** The screen re-reads on focus, every 60 s while visible, and after every
  write. It can be up to a minute stale; writes stay correct because they re-read first.
- **Tasks are addressed by line and text.** The screen sends back the line number and text it
  showed; `locate_task` finds that task again if lines moved, and refuses to guess if it is gone or
  ambiguous. Ticking the wrong task is worse than asking the user to try again.
- **A deleted task can come back.** `delete_task` keeps the file's text from before and after the
  delete, for the last 20 deletes, in memory only. `undelete_task` restores the exact text if the
  file has not changed since. If it has, it adds the task and its steps at the end instead of
  overwriting the newer version.
- **One window, one screen.** Tasks, habits, the timer and the history all live in the main window,
  on one page with no page switching. Habit history loads with a second `habit_history`
  call after the screen paints, so first paint stays fast. A few small windows are the exceptions:
  - the **drift card** (`ui/drift.html`), always on top, built by the watcher thread and
    destroyed when the drift is answered;
  - the optional **pop-out timer** (label `timer`, `ui/timer.html`), a frameless big clock for a
    second monitor, built by the async `timer_open` command. It is another view of the one
    `Keel.session` in Rust, kept in step with the main window by `focus-changed`; only the main
    window plays the chime. Its size and spot are kept as `timer_window` in settings.json and
    clamped back onto a live monitor (`popout::place`) when that monitor is gone;
  - the **floating pill** (`ui/pill.html`), **quick add** (`ui/quickadd.html`) and the **Now window**
    (`ui/current.html`), each opened by a global shortcut from any app;
  - the **count pop-up** (`ui/countpop.html`), which shows a counter's new value after its shortcut and
    lets clicks through.

  All six share one look: a style (`window_style`) and a background per window
  (`window_backgrounds`, only the ones the user picked; the rest follow the style). Their windows are
  transparent and the page draws the rounded shape. With a glass background, Windows also blurs what is
  behind the timer, the Now window and the drift card (`blur_behind`). The other three are smaller than
  their windows, so they are tinted more instead. Linux has no blur, and neither has Windows
  with its transparency effects off (`see_through`), so there the painting is drawn behind the glass.

  The dashboard, the pill and the pop-out timer all show today's total when counting up (issue #71).
  The minutes already logged come from Rust; `logged-today` tells the small windows when they change.

  Building a window from a sync command deadlocks on Windows, so only the watcher thread and
  async commands build them.
- **The lock-in session runs in Rust**, on a monotonic clock, so a closed or hidden window cannot
  lose it. Pauses are excluded from its time. It writes once, at the end, to the day it ended,
  and never more minutes than planned. A gap of over a minute between the watcher's ticks means the
  PC slept, and is taken out of the time.
- **A crash loses at most a minute of a session.** As each minute passes, the watcher saves what would
  be logged now to `running_session` in settings.json. If it is still there at startup, Narai died: it
  moves to `interrupted_sessions` and the screen asks whether to log it or throw it away. Logging looks
  for a session with the same start and label in that day's note first, so dying between writing the
  note and clearing the setting never logs it twice.
- **One watcher per session**, once a second: it ends the session on time and raises at most one
  inline nudge. Its rules (`Session::step`) are pure and unit-tested; the watcher only probes and
  acts. Idle is the whole PC's last input (`GetLastInputInfo`), because watching only Narai's own
  window would call every minute spent in another app "idle". Distraction is the front window's
  title matched against the user's own short list, read only during a lock-in and never stored.
  A nudge flashes the taskbar. A distraction left in front past 20 s gets the drift card and a
  Windows notification (`tauri-plugin-notification`, used from Rust only). Narai's main window
  never jumps to the front: that covered the screen and took the focus. The drift also pauses
  the clock, backdated to the first sight of the distraction.
  It is kept apart from manual pauses (it never counts toward the pause limit or triggers the
  idle check) and lasts until the user answers it: the front window changing is not an answer,
  because Narai itself comes to the front when the user looks at it.
  Nothing is ever blocked or closed: that would need admin rights or a browser extension, and
  would break "easy to install for everyone".
- **The same probes on Linux**, in `focus.rs` behind `cfg(target_os = "linux")`, both pure Rust
  (no C libraries to link). Idle asks the desktop over the session D-Bus (`zbus`, already pulled
  in by the plugins): GNOME's `org.gnome.Mutter.IdleMonitor.GetIdletime` first, then
  `org.freedesktop.ScreenSaver.GetSessionIdleTime` (KDE and others); no answer means no idle
  check. The front window's title is X11's `_NET_ACTIVE_WINDOW`, then its `_NET_WM_NAME`
  (`x11rb`), read only when `DISPLAY` is set and `WAYLAND_DISPLAY` is not. Wayland deliberately
  hides other apps' windows, and XWayland only sees X11 apps, so a Wayland session has no drift
  detection; the screen gets `drift_available: false` and says so next to the distraction list
  instead of silently never firing. Wayland compositors may also ignore always-on-top and window
  positions, which affects the drift card and the pop-out timer.
- **Builds run on GitHub Actions.** Tauri cannot cross-compile Linux packages from Windows.
  `ci.yml` runs fmt, clippy, the tests and tsc on Ubuntu and Windows for every push and pull
  request. `release.yml` runs on a `v*` tag: it builds the NSIS installer on Windows and the
  .deb, .rpm and AppImage on Ubuntu 22.04 (the oldest supported, for the widest glibc reach),
  renames them to fixed names (`Narai-Windows-Setup.exe`, `Narai-Linux-Ubuntu-Debian.deb`, `Narai-Linux-Fedora-openSUSE.rpm`,
  `Narai-Linux-Any.AppImage`) so `releases/latest/download/...` links never change, and uploads them
  to the tag's release, creating it only if it is missing so hand-written notes survive. Run by
  hand with `dry_run`, it only keeps the files as workflow artifacts. The Linux build is switched
  off for now: Linux stays at 0.7.1 and its links name that release. `ci.yml` still checks Linux.
- **Autostart uses the HKCU Run key** (no admin). Windows delays Run-key apps a few seconds after
  sign-in; the window is shown only after first paint, and closing hides it to the tray, so every
  later open is instant. The first close says so once in a notification, and Settings can make the
  close button quit instead. Every way of quitting goes through `quit_narai`, which logs a running
  lock-in first.
- **The update check goes over the network only on click.** No telemetry, no background or
  startup check. The **Check for updates** button in Settings sends one HTTPS
  `GET https://api.github.com/repos/2nieGarcia/narai/releases/latest` with
  `User-Agent: Narai/<version>` and `Accept: application/vnd.github+json` (ureq with rustls on
  ring, a 10 s timeout, no cookies, no identifiers beyond what any HTTPS request carries), reads
  `tag_name` and compares it as numbers (0.10.0 > 0.9.0). Any failure (no network, a timeout)
  shows "Couldn't check for updates".
  **Download** opens `releases/latest/download/Narai-Windows-Setup.exe` in the browser; updates are
  still a new installer run by the user (no in-place updater, which would need a signing key and
  a `latest.json` per release). The Ollama client stays loopback-only.
- **What's new ships inside the app** (`src/notes.ts`), so it works offline. settings.json keeps
  `notes_seen`, and the page opens when that differs from `NOTES` in `main.rs`. A first install starts
  with it, so only people who update see the page. Change `NOTES` whenever there are new notes. Only the
  page's own buttons mark it read: a click beside it does nothing and Esc puts it away until the next
  start (issue #86).
- **The logo follows the date.** From December 1 to January 7 the taskbar button and the tray icon wear
  snow (`set_logo`, checked every hour). The exe, the installer and shortcuts keep the everyday one.
- **The prompt box is the third network use, off by default** (below).
- **Speech for the prompt box is optional and local** (`speech.rs`, Windows). whisper.cpp and its
  model are not in the installer: they are fetched on click from fixed addresses, checked by SHA-256
  before use. The microphone (waveIn) is open only while the shortcut is held; sound stays in memory
  and reaches `whisper-cli` on stdin.
- **Calendar feeds are another.** Narai fetches only the iCal URLs the user adds, over
  HTTPS (ureq, 10 s timeout), every 15 minutes while the app is open. The URLs live in
  settings.json, never in the vault; events are parsed by the pure `keel_core::ical` and not stored.
- **Google Calendar is one more, only once connected** (`google.rs`, Windows only). OAuth for desktop
  apps: the browser signs in and comes back to a listener on 127.0.0.1 that exists only for that
  moment and answers only a request carrying the random `state`; the code is traded with PKCE. The
  scopes are `calendar.calendarlist.readonly` and `calendar.events.readonly`. Only the refresh token
  is stored (Credential Manager), the chosen calendar ids are in settings.json, and today's events
  are kept in one file in the cache folder for when there is no network. The client id and secret
  come from `NARAI_GOOGLE_CLIENT_ID` and `NARAI_GOOGLE_CLIENT_SECRET` at build time; without them
  there is no button. Google does not treat a desktop app's secret as confidential.

### The screen is a set of small modules

`apps/desktop/src` compiles with `tsc` alone (strict, no bundler) to `ui/js/`:

- `main.ts` wires Tauri events to the render loop; `app.ts` holds the current `Screen`, the
  remembered view state (`narai-ui` in localStorage), `act()` (run a command, show the fresh
  screen) and `render()`, which rebuilds the page and then restores scroll, focus and animation.
  A refresh nobody asked for goes through `refreshScreen()`, which waits while a question, menu or
  picker is open: rebuilding the page would close it under the user's hand.
- `ui/` is the toolkit: `dom` (element builder, icons), `pop` (popover, listbox, menu, calendar,
  due picker), `confirm` (delete, stop and reset questions), `bucket-tree` (the shared bucket
  picker), `toast`, `motion` (FLIP moves, press feedback, `swapRender`) `drag`
  (the pointer drag engine, which calls back to commit), `paintings` (the four pictures' colours),
  `glass` (see below), and for the small windows `backgrounds` (styles, backgrounds and their colours),
  `sky` (draws them), `dress` (puts the colours on an element) and `small` (runs one window's look).
- `shelf.ts` arranges the main screen: how the height is shared, the handle, the header buttons,
  pinned and open panels, and the layout choices.
- `tiles/` has one file per part (`hero`, `habits`, `tasks*`, `calendar`, `eventsTile`, `counter`,
  `rhythm`, `sessions`, `consistency`); `history.ts` caches `habit_history` and redraws the parts that
  show it (`redrawn`) when it arrives.
- `settings.ts` is the Settings pane, one group at a time, and `welcome.ts` the first-run and missing-folder screens.
- `theme.ts` applies mode, painting, accent and motion to every window, including the pop-out
  timer and the drift card. The accent can be any colour, so text never uses it directly:
  `--accent-text` is the accent moved toward black or white until it reads at 4.5:1.
- Styles in markup strings do nothing: the page's CSP drops inline `style` attributes. Set them from
  script (`h(..., { style })`).

The arrangement is saved as `shelf` in settings.json (`Shelf` in `main.rs`; a bad field falls back
alone). `fit()` turns it and the window size into a sheet height, a digit size and one of three modes
for the clock's row. While the handle is dragged only CSS variables change; the page is rendered once,
when the choice is saved.

The painting and the glass are one WebGL canvas behind the page. It draws the painting into a texture,
then a refracting pane under every element with `data-glass`, whose box and corner radius it reads each
frame. It draws at 30 frames a second (55 to 80 while it snows, or 30 on a PC that cannot keep up) while Narai is the window in use, at full rate for a moment after
input, and not at all otherwise or with motion set to Subtle or Off. A lost graphics context is rebuilt;
with no WebGL the panes are plain translucent boxes.

The small windows draw their background only when something changes, and move it only while the window is
in use or under the mouse: the pill and the timer are on screen all day.

The clock never re-renders the page: `show()` anchors the end time when a fresh screen arrives and
only the clock text updates every 250 ms. Motion level comes from `html[data-motion]`.

**Step suggestions are disabled in the screen** (issue #29): no button, no setting. `breakdown.rs`
and its command stay in Rust so the feature can come back without a rewrite.

### Assistants come in through a local pipe

`narai --mcp` is a relay: MCP on stdin and stdout on one side, and on the other a named pipe (a Unix
socket on Linux) to the running app, which does the work through the same code as the buttons
([ACTIONS.md](ACTIONS.md)). A second process writing the files itself would not know about the
running timer and would not refresh the screen. A local HTTP server would be a network port that
web pages can reach. It is off by default, and nothing else depends on it. `mcp.rs` is the protocol,
`bridge*.rs` the transport (all its unsafe code is in `bridge_windows.rs`), `assistants.rs` joins
them to the app. No new dependency.

### The prompt box proposes, the user applies

A sentence goes to a model the user chose: Claude Code or OpenCode already on the PC, or Anthropic's
API with the user's key. No model ships with Narai and no server of Narai's exists, so this is the
only way to read free text without either. Decisions:

- **The reply is only a list of [actions](ACTIONS.md)** (`prompt.rs`, strict), planned by the code
  that performs them, without writing (`actions::plan`). The window gets the lines and an id; Rust
  keeps the list, plans it again on apply and shows it again if a line reads differently. Text in the
  vault can steer a model, so the list on screen is the protection, and nothing can be deleted.
- **The installed program gets no tools** and runs in an empty folder of Narai's own (`ask.rs`).
  The prompt goes in on stdin, never as an argument, because an npm `.cmd` goes through cmd.exe.
  One request at a time, 60 s, 1 MiB, and Cancel ends the process and its children (a job object).
- **The API key is in the Windows Credential Manager only.** It never returns to the screen. Linux
  has no such choice yet, to avoid a new dependency.
- **One Undo for the list** (`keel_fs::keep`): the bytes of each file before, put back only where
  the file still holds what the list wrote. The two files of a move go back together or not at all.

## Roadmap

- **M0 — Format first.** Spec, fixtures, parser, round-trip tests. ✅
- **0.1 — Rust rewrite, daily use.** Core and filesystem layer in Rust; Today, habit
  create/edit/archive, lock-in timer with focus log, 30-day stats, tray, autostart, per-user
  installer. ✅
- **Next — a month of real use**, then only what was actually missed. Candidates: editing a past
  day's ticks, recurring tasks, reminders.
- **Release.** A GitHub release workflow and Linux builds of the same code. ✅ Next: code
  signing ([policy](CODE_SIGNING.md); SignPath Foundation is free for open source) and macOS.
- **Extensions.** A proposal only: [EXTENSIONS.md](EXTENSIONS.md).
- **Later — Phone.** Only after the format has survived months of real use; until then, any
  Markdown editor on the synced folder works.

## Still open

1. Whether the app offers to auto-commit when the vault is a Git repo (lean: offer, off by default).
2. Frequency beyond `daily` and a weekday list — "3× per week" is a different UI.
3. Measuring sign-in-to-window time on real machines, and whether a Task Scheduler logon task is
   worth it over the Run key.
