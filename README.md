<p align="center">
  <img src="docs/readme/banner.png" alt="Narai. What you repeat, you become." width="100%">
</p>

<p align="center">
  <a href="https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Windows-Setup.exe"><b>Download for Windows</b></a> ·
  <a href="#linux">Linux (.deb · .rpm · .AppImage)</a> ·
  <a href="CHANGELOG.md">What's new in 0.7</a>
</p>

<table>
<tr>
<td><b>Offline</b><br>Nothing about you leaves your PC. No account, no telemetry.</td>
<td><b>Yours</b><br>Plain Markdown in a folder you pick. Sync it with OneDrive, open it in Obsidian.</td>
<td><b>Small</b><br>A 4 MB app that sits in the tray and opens instantly.</td>
</tr>
</table>

I got sick of simple to-do apps locked behind a paywall: the features I wanted only came with a
subscription, and my data sat on someone else's server. So I made my own. In Narai every feature
is free, nothing is hidden behind a subscription, and your data stays yours. The core is written in
Rust, so it's small and opens in a blink.

Every day you show up is one square. Narai keeps the habits, tasks and focus time that fill them
in, and gets out of the way the rest of the time:

- **Habits** built on Atomic Habits: make the good ones easy and the bad ones hard. No streak to
  lose: miss a day and the grid just keeps filling in.
- **Tasks** that don't turn into one endless list: steps inside tasks, tasks inside buckets, and a
  shortcut (Ctrl+Alt+N) that adds a task from any app.
- **Lock-in** that catches you drifting: switch to a distraction mid-session and Narai pauses the
  timer and pulls you back to work.

No account. No subscription. No server. No telemetry: nothing about you, your vault or
your use ever leaves your PC. (The one request Narai makes to the internet is the **Check for updates**
button in Settings, only when you click it: one HTTPS `GET` asking GitHub for the latest version
number. If you add a calendar feed, it fetches that address too.) If you delete the app, you still have a readable, hand-editable record of what you did
every day.

**Why "Narai"?** 習い (narai) is Japanese for practice, custom, habit. The proverb 習い性となる
says practice becomes second nature. Narai was called Keel up to 0.5.0.

> **Status: open beta (0.6), Windows and Linux.** Usable every day, but expect rough edges and keep
> your folder synced or backed up. Not yet code-signed. Try it, break it, and tell me what's
> missing: [open an issue](https://github.com/2nieGarcia/narai/issues/new/choose).
> What changed in this version: [CHANGELOG.md](CHANGELOG.md).

**[Download Narai for Windows](https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Windows-Setup.exe)**
(about 4 MB). Linux:
[.deb](https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Linux-Ubuntu-Debian.deb) (Ubuntu, Debian,
Mint), [.rpm](https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Linux-Fedora-openSUSE.rpm) (Fedora,
openSUSE), [.AppImage](https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Linux-Any.AppImage)
(any distro). Older versions and notes: [Releases](https://github.com/2nieGarcia/narai/releases).

**Which file do I need?**

| Your system | File |
| --- | --- |
| Windows 10 or 11 | `Narai-Windows-Setup.exe` |
| Ubuntu, Debian, Mint | `Narai-Linux-Ubuntu-Debian.deb` |
| Fedora, openSUSE | `Narai-Linux-Fedora-openSUSE.rpm` |
| Any other Linux | `Narai-Linux-Any.AppImage` |

---

## Install

1. Run the downloaded `Narai-Windows-Setup.exe`. It installs for your user only and needs no admin rights.
   Windows SmartScreen will warn that the publisher is unknown, because the installer is not
   code-signed yet: choose **More info → Run anyway**. If your PC has **Smart App Control** on
   (some Windows 11 PCs), Windows blocks Narai with no way past it, so Narai can't run there until it
   is signed. See the [code signing policy](docs/CODE_SIGNING.md).
2. A short welcome walks you through the first run in four steps, with **Back** on every step. Pick a folder: Narai suggests `OneDrive\Narai` when OneDrive is set up, so your files sync
   to your other devices with nothing else to configure. Any folder works, including one inside
   an Obsidian vault. Already use Narai on another PC? Pick the same synced folder and Narai opens
   it as it is.
3. Leave **Open Narai when I sign in** ticked, and Narai is the first thing you see each morning.
   Closing the window keeps it in the tray, so reopening is instant and your shortcuts keep
   working. To quit, use the tray icon or Settings, where you can also make the close button quit.
   In a new folder, tick a few starter habits (Drink water, Read, Walk, Journal, Stretch,
   Meditate) or none, and you land on today's dashboard.

### Linux

- **Ubuntu, Debian, Mint:** `sudo apt install ./Narai-Linux-Ubuntu-Debian.deb`
- **Fedora, openSUSE:** `sudo dnf install ./Narai-Linux-Fedora-openSUSE.rpm` (or `sudo zypper install`)
- **Any distro:** `chmod +x Narai-Linux-Any.AppImage`, then run it.

Then pick a folder as above. What works depends on the desktop:

- **Idle check:** works on GNOME and KDE Plasma (it asks the desktop over D-Bus). On other
  desktops it may never fire.
- **Pull me back (drift):** works on X11 only. **Wayland does not let apps read other apps'
  window titles**, so on a Wayland session Narai cannot see that you switched to a distraction and
  says so in Settings. Choose an "on Xorg" session at the login screen if you want it.
- **Drift card and pop-out timer:** some Wayland compositors ignore "always on top" and window
  positions, so the card may open behind other windows and the pop-out may not reopen where you
  left it.
- The tray icon needs `libayatana-appindicator`, which the .deb and .rpm pull in. GNOME hides tray
  icons unless the AppIndicator extension is on (Ubuntu ships it on).

## What it does

Everything is on one screen: a large clock on a painting, and under it one glass sheet with today's
habits, your task board and your counters. Drag the sheet's handle to give the clock or the lists
more room, or click it to raise the sheet over the clock for a moment. The calendar, your time and
the year are buttons in the header; open one, or **Pin** it beside the clock.

**Layout** in the header (also in Settings) sets the rest: the clock left, centred or right, habits
on either side in one or two columns, what is pinned, a button or off, and four arrangements to
start from. **+** adds a task, a habit or a counter. On a narrow window everything stacks.

- **Habits.** The habits due today, each with a box per day of this week. From ten habits on, the
  finished ones fold away. Press **Habits** to see the whole month, a habit's name to change it, and
  **Edit** to reorder or archive.
  Create them from Atomic Habits prompts: who you're becoming, the two-minute version, and when
  you will do it. Give a habit an optional time of day (for example 07:30) and Today lists the
  timed ones first, earliest first. It is only a hint for order and display, not a reminder.
  Rename one and its history still counts; archive one and nothing is deleted. Restore an archived
  habit, or delete its file for good. A habit with ticks in the last 30 days can't be deleted:
  keep it archived so they still count.
- **Tasks.** Four views of the same tasks, picked from the **View** menu in the card header:
  **Board** (a card per task, a coloured column per bucket), **Folders** (a column per level, like a file
  browser), **Columns** and **Projects** (a tree of buckets beside the list). Group by bucket or
  by due date. Group tasks into **buckets** (School, School/Math); each is a file under `tasks/`.
  Drag a task onto another bucket or group to move it, drag to reorder tasks and steps, and drag a
  bucket onto another to nest it. Set a due date from a small calendar with quick picks (Today,
  Tomorrow, Weekend, Next week). Open a task to rename it, add steps, change its date or bucket, or
  delete it; a delete asks first. Ticks, moves, new dates, renames and task deletes offer **Undo** in
  the notification, and Ctrl+Z does the same while it shows.
  In Settings, sub-buckets on the board either sit inside their parent's column (the default) or
  get columns of their own.
- **Timer.** Count up with no end (the dashboard and the floating pill both show your total for
  today), toward a daily goal of 1 to 16 hours you set in Settings, or
  count down from 25, 50 or 90 minutes or any length from 1 to 600 that you type. Say what you are
  working on if you like; the session is saved with that label. It is a plain timer: it does not pick a task for you. Pauses don't count toward
  your time, and a long pause gets a gentle "resume or finish?". If the PC sees no keyboard or
  mouse input for a while, Narai asks whether to break the task down smaller (it adds a task; it
  does not suggest steps). When it ends, or you stop it, the minutes are written to that day's
  file with the local time the session started. **Don't log** throws a session away, after asking
  "Throw away N minutes?". **Pop the clock out** into its own
  window you can drag to a second monitor (it reopens where you left it), or keep it **on top** of
  other apps.
- **Pull me back.** During a timer, Narai checks the title of the window in front against a short
  list you set in Settings (`instagram, facebook` by default). On a match it flashes its taskbar
  icon. After 20 seconds a small card appears on top of Instagram, on the screen your mouse is
  on, saying "You drifted to Instagram. Back to work?", along with a Windows notification. Narai's
  own window stays where it is. From then on the clock is paused, counting from the moment you
  switched, until you click **Back to work** or **Resume**, so time on a distraction is never
  logged as focus. Nothing is blocked, closed, saved or sent anywhere, and nothing is checked
  while the timer is off.
- **Calendar.** A month grid. Each day is shaded by the share of that day's habits you did, and a
  dot marks a day with an open task due. Click a day to see what is due and how many habits were
  done. The arrows go to the previous or next month, and **Today** comes back. Pinned, it shows this week
  and what is next.
- **Counters.** Count anything through the day: glasses of water, pages, orders. They sit in one row
  at the foot of the sheet, each with a step, optional quick amounts and an optional daily target. Add or remove with buttons, by
  typing, or with a global shortcut. **Reset** sets today's count back to 0, after asking; past days
  are never touched.
- **Session rhythm and Today's sessions.** A chart of today's sessions through the day: each
  session climbs to its length and drops, and a running one grows live. Below it, the list, newest
  or longest first. Edit a session's minutes or label, or delete it (only today's: past days are
  read-only). Sessions logged without a start time are listed but left off the chart.
- **Consistency.** A GitHub-style grid for the last year, 26 weeks or 12 weeks. It shows all
  habits (each day shaded by the share of scheduled habits done) or one habit (done, missed or not
  scheduled). Under it: the percentage of scheduled days done, the number of ticks, and a rate bar
  per habit; click one to show just that habit. There are no streaks, on purpose.
- **Small windows.** Each has a global shortcut you can change in Settings: the floating clock
  (Ctrl+Alt+K), quick add (Ctrl+Alt+N) and the **Now window** (Ctrl+Alt+J), which lists the open tasks
  in your current bucket (all of them with no bucket), soonest due first, then today's habits. In quick add, `/fri` sets a day and `/School` a
  bucket; a `/word` it doesn't know is questioned before it is saved as text.
- **Notifications.** Short messages for what just happened, bottom right by default; Settings can
  move them to a pill on the floating timer or to the top, and set how long they stay (errors
  stay until closed).
- **Settings.** Everything is yours to change, and changes apply to every Narai window at once.
  Appearance: mode (System, the default, follows Windows light or dark; or Light or Dark), the
  painting (Snow night, Handscroll, Mist, or Range, whose ridges are your year of habits), the accent
  colour (the painting's own, any hex colour, or Mono), text
  size (100 to 150%) and motion (System, Full, Subtle or Off; Off turns the animations away entirely).
  Small windows: one of six styles for the pop-out timer, the pill, the Now window, quick add, the drift
  card and the count pop-up, a background for each (a painting, snow, glass, night sky, northern lights,
  ink, paper or plain), and their size and place. On Linux the glass backgrounds are a plain ground.
  Timer: count up or down, default length, daily goal and keeping Narai on top.
  Staying locked in: the idle check (default 5 minutes, 0 = off), the pause limit (5 minutes), the
  pull-back delay (20 seconds, 0 = at once), whether the timer pauses while you drift (on) and the
  distraction words. Tasks and calendar: the date a new task starts with (No date or Today), the
  first day of the week, how sub-buckets show on the board, and **Day starts at**: work past
  midnight and, until the hour you pick, everything still counts for the day before. Also the
  folder, opening at sign-in, and what the close button does.
- **Step suggestions are on hold.** Narai used to suggest first steps for a new task using a small
  model running on your PC. That is switched off for now while it is reworked; add steps by hand.
- **Updates.** Settings shows the installed version, and **What's new** lists what changed in it. **Check for updates** sends one
  `GET https://api.github.com/repos/2nieGarcia/narai/releases/latest` with the header
  `User-Agent: Narai/<version>` and nothing else about you, your vault or your use. It runs only
  when you click it, never at startup or in the background. If a newer version exists,
  **Download** opens its installer in your browser; running it installs over Narai and keeps your
  folder and settings.
- **Calendar feeds.** Besides the update check, calendar feeds are the one thing Narai fetches from the
  network: only from iCal URLs you add in Settings, over HTTPS, read-only, and never stored in your vault.

There are no streak counters. A number that resets to zero is the mechanism that turns one missed
day into quitting. Instead, a single "don't miss twice" line appears after a missed day and
disappears the moment you're back.

## Upgrading from Keel

Installing Narai removes Keel and keeps your settings and your vault folder. Nothing in the vault
changes.

## Known limits in this beta

- Windows and Linux only. The Windows app is not code-signed, so SmartScreen warns on first run
  and Smart App Control blocks it ([code signing policy](docs/CODE_SIGNING.md)). On Linux, drift detection needs an X11
  session (see [Linux](#linux)).
- Calendar events are read-only, and there are no recurring tasks.
- Past days are read-only in the app. To fix a forgotten tick, edit that day's file.
- Step suggestions are on hold: add steps by hand.
- Narai opens a few seconds after you sign in, because Windows delays sign-in apps.

## Your files

```
Narai/
├── habits/read.md          what you're trying to become
├── daily/2026-09-08.md     what actually happened
├── tasks.md                tasks outside any bucket
├── tasks/School.md         one file per bucket
├── counters/water.md       what a counter counts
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
habits there. There is no Narai phone app, and none is needed.

## Data safety

A bug that loses data is unacceptable; a bug that breaks the screen is merely annoying.

- Edits change **one line**, never the whole file. Your own notes, headings, unknown settings,
  line endings and formatting all survive. This is checked by property tests over thousands of
  generated files.
- Every save re-reads the file first. If another device changed it meanwhile, Narai applies your
  change to the new version instead of overwriting it. It writes to a temporary file and swaps it
  in, so a crash or a sync client can never see half a file.
- A file that looks damaged (cut short by an interrupted sync) is shown to you and **never
  written to**. Sync conflict copies are listed and never deleted.
- On startup Narai reads only the last 30 days, so ten years of notes open as fast as one month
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

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the decisions behind this, and
[docs/EXTENSIONS.md](docs/EXTENSIONS.md) for the extension proposal (not built yet).

## Contributing

If you're sick of paywalls too, come build it with me. Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. To vote on what gets
built next, add a 👍 to the issues you care about; the roadmap is the open issues sorted by
that reaction. Rough ideas go to Discussions, in the Ideas category.

## Licence

Code is [Apache-2.0](LICENSE). The format specification is released separately into the public
domain under **CC0**, so anyone can implement a reader or writer with no licensing obligation at
all — the real hedge against lock-in.

Influenced by the practical ideas in James Clear's *Atomic Habits*. Not affiliated with or endorsed
by the author or publisher.
