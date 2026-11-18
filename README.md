# Keel

Habits, tasks and focus time, kept as plain Markdown files in a folder you own.

No account. No subscription. No server. No telemetry: nothing about you, your vault or
your use ever leaves your PC. (The optional task breakdown talks to a model running on this PC,
never to the internet. The one request Keel makes to the internet is the **Check for updates**
button in Settings, only when you click it: one HTTPS `GET` asking GitHub for the latest version
number.) If you delete the app, you still have a readable, hand-editable record of what you did
every day.

> **Status: 0.3.0 beta, Windows and Linux.** Usable every day, but expect rough edges and keep your
> folder synced or backed up. Not yet code-signed. "Keel" is a working title.
> What changed in this version: [CHANGELOG.md](CHANGELOG.md).

**[Download Keel for Windows](https://github.com/2nieGarcia/keel/releases/latest/download/Keel_x64-setup.exe)**
(about 3 MB). Linux:
[.deb](https://github.com/2nieGarcia/keel/releases/latest/download/Keel_amd64.deb) (Ubuntu, Debian,
Mint), [.rpm](https://github.com/2nieGarcia/keel/releases/latest/download/Keel_x86_64.rpm) (Fedora,
openSUSE), [.AppImage](https://github.com/2nieGarcia/keel/releases/latest/download/Keel_amd64.AppImage)
(any distro). Older versions and notes: [Releases](https://github.com/2nieGarcia/keel/releases).

---

## Install

1. Run the downloaded `Keel_x64-setup.exe`. It installs for your user only and needs no admin rights.
   Windows SmartScreen will warn that the publisher is unknown, because the installer is not
   code-signed yet: choose **More info → Run anyway**.
2. A short welcome walks you through the first run, one step at a time, with **Back** on every
   step. Pick a folder: Keel suggests `OneDrive\Keel` when OneDrive is set up, so your files sync
   to your other devices with nothing else to configure. Any folder works, including one inside
   an Obsidian vault. Already use Keel on another PC? Pick the same synced folder and Keel opens
   it as it is.
3. Leave **Open Keel when I sign in** ticked, and Keel is the first thing you see each morning.
   Closing the window keeps it in the tray, so reopening is instant. In a new folder, tick a few
   starter habits (Drink water, Read, Walk, Journal, Stretch, Meditate) or **Skip**, and you land
   on today's dashboard.

### Linux

- **Ubuntu, Debian, Mint:** `sudo apt install ./Keel_amd64.deb`
- **Fedora, openSUSE:** `sudo dnf install ./Keel_x86_64.rpm` (or `sudo zypper install`)
- **Any distro:** `chmod +x Keel_amd64.AppImage`, then run it.

Then pick a folder as above. What works depends on the desktop:

- **Idle check:** works on GNOME and KDE Plasma (it asks the desktop over D-Bus). On other
  desktops it may never fire.
- **Pull me back (drift):** works on X11 only. **Wayland does not let apps read other apps'
  window titles**, so on a Wayland session Keel cannot see that you switched to a distraction and
  says so in Settings. Choose an "on Xorg" session at the login screen if you want it.
- **Drift card and pop-out timer:** some Wayland compositors ignore "always on top" and window
  positions, so the card may open behind other windows and the pop-out may not reopen where you
  left it.
- The tray icon needs `libayatana-appindicator`, which the .deb and .rpm pull in. GNOME hides tray
  icons unless the AppIndicator extension is on (Ubuntu ships it on).

## What it does

Everything is on one screen. On a wide window it reads as three cards side by side: Habits,
then Now and Tasks, then the last 30 days. On a narrow one the same cards stack.

- **Today.** The habits due today, each showing its two-minute version and who you're becoming,
  plus your open tasks, with overdue and due-today ones first. Adding a task takes one click for
  the date: **Today**, **Tomorrow**, **This week** (this Sunday), **No date**, or **Other…** to
  pick one, then Enter.
  Group tasks into **buckets** (School, School/Math) with **New bucket**; each is a file under
  `tasks/`. Pick a bucket when adding a task, or move one later with **Move to…**.
  Delete a task (and its steps) with **×**, or a single step with the **×** beside it.
- **Habits.** Create them from Atomic Habits prompts: who you're becoming, the two-minute version,
  and when you will do it, right in the Habits card. Give a habit an optional time of day (for
  example 07:30) and Today lists the timed ones first, earliest first. It is only a hint for order
  and display, not a reminder. Rename one and its history still counts; archive one and nothing
  is deleted. Restore an archived habit, or delete its file for good. A habit with ticks in the
  last 30 days can't be deleted: keep it archived so they still count.
- **Now.** The day opens on one thing to do, not a list: a habit you're about to miss twice,
  then anything due, then the next open item. Everything else stays quietly below.
- **Lock in.** 25, 50 or 90 minutes, or any length from 1 to 600 minutes you type, in the same
  window. Pick any open task or habit from the Now card (or type something else), and change it
  mid-session with **Change**; the logged line uses the label it ends with. The log line also records the local time the session started. Focus Mode folds everything away except
  the task and the clock, which you can make as big as the window (tick **Keep on top** to keep
  it over other apps). Pauses don't count toward your time, and a long pause gets a gentle
  "resume or finish?". If the PC sees no keyboard or mouse input for a while, Keel asks whether to
  break the task down smaller. When it ends (or you stop early), the minutes are written to that
  day's file. **Stop, don't log** throws a session away instead. Today's logged sessions are listed
  under Last 30 days, where you can edit or delete them (today only: past days are read-only).
  **Pop out** moves the clock into its own window you can drag to a second monitor and
  resize; it reopens where you left it, and the main screen stays fully usable meanwhile.
  A lock-in can also count up with no end, toward a daily goal of 1 to 16 hours that you set
  in Settings (default 8).
- **Pull me back.** During a lock-in, Keel checks the title of the window in front against a short
  list you set in Settings (`instagram, facebook` by default). On a match it flashes its taskbar
  icon. After 20 seconds a small card appears on top of Instagram, on the screen your mouse is
  on, saying "You drifted to Instagram. Back to work?", along with a Windows notification. Keel's
  own window stays where it is. From then on the lock-in clock is paused, counting from the
  moment you switched, until you click **Back to work** or **Resume**, so time on a distraction
  is never logged as focus.
  Nothing is blocked, closed, saved or sent anywhere, and nothing is checked outside a lock-in.
- **Your settings.** Every threshold is yours to change in Settings: the idle check (default 5
  minutes, 0 = off), the pause limit (5 minutes), the pull-back delay (20 seconds, 0 = at once),
  whether the timer pauses while you drift (on), the distraction words, the clock size, the date a
  new task starts with (No date or Today), and which local model suggests steps. The
  look is yours too and changes in every Keel window at once: mode (System, the default, follows
  Windows light or dark; or Light or Dark), the dark background (Charcoal, Black, Graphite or
  Navy), the accent colour (any hex colour, or Mono) and motion (System, Full, Subtle or Off).
- **First steps.** Add a task and a small language model on your own PC (through
  [Ollama](https://ollama.com)) suggests 3–5 tiny first steps under it. You edit, remove or add
  your own before anything is saved; they become indented checkboxes in `tasks.md`. Optional:
  install Ollama, then run `ollama pull llama3.2:1b`.
- **Stats.** Always in view in their own card. The last 30 days: each habit's completion rate over the days it was scheduled, a
  day-by-day grid, and your focus time per day.
- **Updates.** Settings shows the installed version. **Check for updates** sends one
  `GET https://api.github.com/repos/2nieGarcia/keel/releases/latest` with the header
  `User-Agent: Keel/<version>` and nothing else about you, your vault or your use. It runs only
  when you click it, never at startup or in the background. If a newer version exists,
  **Download** opens its installer in your browser; running it installs over Keel and keeps your
  folder and settings. While the repository is private the check always says "Couldn't check for
  updates".

There are no streak counters. A number that resets to zero is the mechanism that turns one missed
day into quitting. Instead, a single "don't miss twice" line appears after a missed day and
disappears the moment you're back.

## Known limits in this beta

- Windows and Linux only. The Windows installer is not code-signed, so SmartScreen warns on
  first run. On Linux, drift detection needs an X11 session (see [Linux](#linux)).
- No calendar or events yet, no recurring tasks.
- Past days are read-only in the app. To fix a forgotten tick, edit that day's file.
- Step suggestions need [Ollama](https://ollama.com) installed; without it, add steps by hand.
- Keel opens a few seconds after you sign in, because Windows delays sign-in apps.

## Your files

```
Keel/
├── habits/read.md          what you're trying to become
├── daily/2026-09-08.md     what actually happened
├── tasks.md                a flat list
└── habits.config.md        optional settings
```

A daily file is an ordinary Markdown note:

```markdown
# 2026-09-08

## Habits
- [x] Read — 12 pages
- [ ] Exercise

## Focus
- 50m — Write chapter 3

## Notes
Slept badly, kept it to the minimum version.
```

So on your phone, open the same synced folder in Obsidian (or any Markdown editor) and tick
habits there. There is no Keel phone app, and none is needed.

## Data safety

A bug that loses data is unacceptable; a bug that breaks the screen is merely annoying.

- Edits change **one line**, never the whole file. Your own notes, headings, unknown settings,
  line endings and formatting all survive. This is checked by property tests over thousands of
  generated files.
- Every save re-reads the file first. If another device changed it meanwhile, Keel applies your
  change to the new version instead of overwriting it. It writes to a temporary file and swaps it
  in, so a crash or a sync client can never see half a file.
- A file that looks damaged (cut short by an interrupted sync) is shown to you and **never
  written to**. Sync conflict copies are listed and never deleted.
- On startup Keel reads only the last 30 days, so ten years of notes open as fast as one month
  (about 9 ms measured).

The format is specified in **[spec/FORMAT.md](spec/FORMAT.md)**. If the spec and the code
disagree, the spec is right and the code is a bug.

## Development

Needs Rust (stable, MSVC) with the Visual Studio C++ Build Tools, and Node.js. On Linux, Rust
and Node.js plus `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
libssl-dev build-essential` (Debian/Ubuntu names).

CI (`.github/workflows/ci.yml`) runs the tests, clippy, rustfmt and tsc on Ubuntu and Windows
for every push. Pushing a `v*` tag runs `.github/workflows/release.yml`, which builds the Windows
installer and the Linux packages and attaches them to that release under fixed names.

```bash
cargo test --workspace               # format, file and app logic
cd apps/desktop && npm install
npm run tauri dev                    # run the app
npm run tauri build                  # build the installer
```

- `crates/keel-core`: pure parsing, editing and views. No disk, network or clock; a test enforces
  it.
- `crates/keel-fs`: the only code that touches the disk.
- `apps/desktop`: the Tauri shell and the TypeScript screen.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the decisions behind this.

## Licence

Code is [Apache-2.0](LICENSE). The format specification is released separately into the public
domain under **CC0**, so anyone can implement a reader or writer with no licensing obligation at
all — the real hedge against lock-in.

Influenced by the practical ideas in James Clear's *Atomic Habits*. Not affiliated with or endorsed
by the author or publisher.
