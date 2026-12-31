<p align="center">
  <a href="https://narai-orpin.vercel.app/"><img src="docs/readme/banner.png" alt="Narai. What you repeat, you become." width="100%"></a>
</p>

# The to-do app that comes and gets you

Narai keeps your habits, tasks and focus time. Open Instagram halfway through a session, and it stops the
clock and calls you back. It is free, for Windows and Linux.

**[Download Narai](https://narai-orpin.vercel.app/)** from the website, where you can also see how it looks.

I got sick of to-do apps that lock the useful parts behind a subscription and keep my data on someone
else's server, so I made my own. Every feature is free, there is no account, and your days are saved as
plain text files in a folder you pick.

## What you get

- **Focus sessions that notice when you get distracted.** Say what you're working on and press Start. If a site or
  app you named is in front for 20 seconds, a card lands on top of it and asks you back. Those minutes
  are never logged as work, and nothing is blocked.
- **Habits without streaks.** Tick off what you did today. Miss a day and every other box stays filled,
  because losing a streak is how people quit. The whole year is one grid. A habit can have a target, such
  as 3 problems or 30 minutes on a list, and ticks itself when you reach it.
- **Tasks in lists.** School, work and home sit side by side, each with its own colour. Tasks can have a
  date and steps, and Ctrl+Alt+N adds one from any other app.
- **Linked project folders.** A list can live as a `narai.md` file inside a project folder. If that
  folder is a public repository and you commit the file, anyone can read those tasks.
- **Counters** for anything you count in a day, such as glasses of water or pages.
- **Small windows** for the timer, your next tasks and quick add, in six styles you can match to your desktop.
- **Your own assistant, if you want one.** Claude Code or OpenCode on the same PC can read today's tasks,
  habits and counters, change them, and run your timer. Off until you [turn it on](docs/GUIDE.md#assistants).

The [guide](docs/GUIDE.md) explains every part, and the [changelog](CHANGELOG.md) lists what is new.

## Install

| Your system | File |
| --- | --- |
| Windows 10 or 11 | [Narai-Windows-Setup.exe](https://github.com/2nieGarcia/narai/releases/latest/download/Narai-Windows-Setup.exe) |
| Ubuntu, Debian, Mint | [Narai-Linux-Ubuntu-Debian.deb](https://github.com/2nieGarcia/narai/releases/download/v0.7.1/Narai-Linux-Ubuntu-Debian.deb) |
| Fedora, openSUSE | [Narai-Linux-Fedora-openSUSE.rpm](https://github.com/2nieGarcia/narai/releases/download/v0.7.1/Narai-Linux-Fedora-openSUSE.rpm) |
| Any other Linux | [Narai-Linux-Any.AppImage](https://github.com/2nieGarcia/narai/releases/download/v0.7.1/Narai-Linux-Any.AppImage) |

**Windows.** Run the file. It needs no admin rights. The installer is not code-signed yet, so SmartScreen
warns you: choose **More info**, then **Run anyway**. If **Smart App Control** is on, Windows blocks Narai
and offers no way around it ([code signing policy](docs/CODE_SIGNING.md)).

**Linux.** Linux stays at 0.7.1 for now, so newer features are Windows only.
Install the package, or make the AppImage executable and run it:

```bash
sudo apt install ./Narai-Linux-Ubuntu-Debian.deb        # Ubuntu, Debian, Mint
sudo dnf install ./Narai-Linux-Fedora-openSUSE.rpm      # Fedora
sudo zypper install ./Narai-Linux-Fedora-openSUSE.rpm   # openSUSE
chmod +x Narai-Linux-Any.AppImage                       # any other
```

On the first start you pick a folder. Choose one that OneDrive or another service syncs, and your files
follow you to your other PCs. Upgrading keeps your folder and settings, also from Keel, which is what Narai
was called up to 0.5.0.

## Privacy

Narai has no account, no server and no telemetry. It goes online only for what you ask of it:

- **Check for updates** asks GitHub for the latest version number, and only when you click it.
- **Calendar feeds** are fetched from the addresses you add yourself.
- **Google Calendar**, only if you connect it: Narai reads the names of your calendars and today's
  events, straight from Google to your PC, and can change nothing there.
- **The prompt box**, off until you choose who reads it, sends your sentence and today's tasks,
  habits and counters to Claude Code, OpenCode or Anthropic, using your account there.
- **Speaking to the prompt box** (Windows) needs one download, only if you click it: whisper.cpp from
  GitHub and its model from Hugging Face. Your voice is turned into words on your PC. Sound is never
  saved or sent.

If you turn on assistants, what an assistant reads goes to the company behind it. Narai itself only
talks to programs on your PC and opens no network port, except while you sign in to Google, when it
waits on your own PC for your browser to come back.

To notice that you are distracted, Narai reads the title of the window in front. It does that only during a
session, and never saves or sends it.

## Your files

```
Narai/
├── habits/read.md          what you're trying to become
├── daily/2026-09-08.md     what actually happened
├── tasks.md                tasks outside any list
├── tasks/School.md         one file per list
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

## Known limits in this beta

- Narai is in open beta. It is usable every day, but keep your folder synced or backed up.
- The Windows app is not code-signed (see [Install](#install)).
- On Linux, noticing that you are distracted needs an X11 session. Wayland does not let apps read window titles.
  The guide lists [what works on Linux](docs/GUIDE.md#what-works-on-linux).
- Calendar events are read-only, and there are no recurring tasks.
- Past days are read-only in the app. To fix a forgotten tick, edit that day's file.

Something broken or missing? [Open an issue](https://github.com/2nieGarcia/narai/issues/new/choose).

## Contributing

If you're sick of paywalls too, come build it with me. Start with [CONTRIBUTING.md](CONTRIBUTING.md). To vote
on what gets built next, add a 👍 to the [issues](https://github.com/2nieGarcia/narai/issues) you care about.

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

## The name

習い (narai) is Japanese for practice, custom or habit. The proverb 習い性となる says that practice becomes
second nature.

## Licence

The code is [Apache-2.0](LICENSE). The [file format](spec/FORMAT.md) is in the public domain under CC0, so
anyone can write an app that reads your files.

Influenced by the practical ideas in James Clear's *Atomic Habits*. Not affiliated with or endorsed by the
author or publisher.
