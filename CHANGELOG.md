# Changelog

## Unreleased

### Added

- **Habit targets** ([#99](https://github.com/2nieGarcia/narai/issues/99)). A habit can have a count (3 problems)
  or minutes of focus on a list, or follow one of your counters. It ticks itself when you reach the target, with
  Undo. A habit you untick by hand stays unticked.
- **Tags** ([#98](https://github.com/2nieGarcia/narai/issues/98)). A `#word` in a task shows as a label. Click it to
  see only those tasks; typing `#` suggests the tags you use.
- **Linked project folders** ([#100](https://github.com/2nieGarcia/narai/issues/100)). A list can live as a
  `narai.md` file in a project folder. If the folder is not there, the list says so and nothing is recreated.
- **Assistants** ([#101](https://github.com/2nieGarcia/narai/issues/101),
  [#106](https://github.com/2nieGarcia/narai/issues/106)). Claude Code, OpenCode or another MCP client on this PC can
  read today's list and change it. They can't delete anything. Off until you turn it on in Settings.
- **Prompt box** ([#102](https://github.com/2nieGarcia/narai/issues/102)). Ctrl+Alt+A, then "gym done, essay due
  Friday". Narai shows the changes, Enter applies them, and one Undo takes them back. Off until you choose who reads
  what you type: Claude Code, OpenCode, or Anthropic with your own API key (Windows only).
- **Google Calendar** ([#104](https://github.com/2nieGarcia/narai/issues/104)). Sign in once in your browser and
  today's events show beside those of your feeds. Narai can only read. Windows only, in builds that have a Google
  client.
- **Speak to the prompt box** ([#105](https://github.com/2nieGarcia/narai/issues/105)). Hold a shortcut, talk, and
  correct the words before you use them. It runs on your PC after an optional 69 MB download; sound is never saved or
  sent. English, Windows only.
- **Send feedback** and **Report a bug** in Settings open a form that needs no account
  ([#64](https://github.com/2nieGarcia/narai/issues/64)).
- Drag lists into your own order ([#95](https://github.com/2nieGarcia/narai/issues/95)) and drag today's habits
  ([#96](https://github.com/2nieGarcia/narai/issues/96)). Both work from the keyboard too.
- Ctrl with plus, minus and 0 changes the size of the main window, from 80% to 150%
  ([#97](https://github.com/2nieGarcia/narai/issues/97)).
- A button beside Start opens the pop-out timer, which can start a session itself
  ([#93](https://github.com/2nieGarcia/narai/issues/93)).
- The counter strip has a minus button ([#94](https://github.com/2nieGarcia/narai/issues/94)).
- The habit form can change a habit's cue ([#76](https://github.com/2nieGarcia/narai/issues/76)).
- The add boxes on the dashboard read `/fri`, `/tomorrow` and `/School`, as quick add does
  ([#77](https://github.com/2nieGarcia/narai/issues/77)).

### Changed

- This version is for Windows only. Linux stays at 0.7.1 for now, and its downloads still work.
- The notification position "In the pill" is gone: it did nothing. If you had picked it, you now get "Bottom right".
- Plainer words ([#78](https://github.com/2nieGarcia/narai/issues/78)): a lock-in is now a focus session, a bucket is
  a list, the pill is the floating clock, and drifting is getting distracted. Your files and settings keep their
  names. `/list Name` makes a list; `/bucket Name` still works.

### Fixed

- A session can no longer be edited to end in the future ([#75](https://github.com/2nieGarcia/narai/issues/75)).
- A pinned calendar shows today's events without opening it first.
- Renaming a list in the Projects view updates its title ([#91](https://github.com/2nieGarcia/narai/issues/91)).
- In Brush, the line of the pop-out timer stays between the clock and the task at every window size
  ([#92](https://github.com/2nieGarcia/narai/issues/92)).

## 0.7.1 beta — December 2026

### Changed

- The six styles of the small windows show their picture from the start of a session. Progress bars and the
  brush stroke show their whole length, and Snowfall's snow and Horizon's hills start higher.
- Horizon puts the clock in the middle of the pop-out timer.
- Ink in water is easier to see in dark mode.

### Fixed

- The taskbar shows the new logo. It kept the old one, because Narai only set the icon of the title bar.
  The installer also makes Windows look at the icons of the shortcuts again.
- Falling snow is smooth. It used to move about 15 times a second on the main screen and 25 in the small windows.
- Snow on glass had dark snow in dark mode.
- With Windows transparency effects off, and on Linux, the glass backgrounds show your painting behind them
  instead of an empty panel.
- In Pane, the clock no longer touches the ring of a square pop-out timer.

### Docs

- Narai has a [website](https://narai-orpin.vercel.app/). The README is shorter, and the details of every
  feature moved to the [guide](docs/GUIDE.md).

## 0.7.0 beta — December 2026

Merry Christmas, and thank you for using Narai. This is the biggest update so far: a new look
([#84](https://github.com/2nieGarcia/narai/issues/84)), your feedback from the beta, and the fixes from a full user test
([#79](https://github.com/2nieGarcia/narai/pull/79)).

### New look

- The main screen is a large clock on a painting, with one glass sheet for habits, tasks and counters.
  Drag the sheet's handle, or click it to raise the sheet for a moment.
- Four paintings: Snow night (the default), Handscroll, Mist and Range, whose ridges are your year of
  habits. The accent colour can follow the painting, and the small windows match it.
- Habits show this week as boxes, and the whole month when you press **Habits**. From ten habits on,
  finished ones fold away. **Edit** reorders them.
- The task board has a colour per bucket.
- Counters sit in one row that scrolls sideways, however many you have.
- Calendar, Time and Year are header buttons that open a panel. Pin one beside the clock, or hide it.
  Time has a new chart of your last seven days.
- **Layout**: clock left, centred or right, sheet height, habit side and columns, what is pinned, and
  four arrangements to start from. It replaces the card grid and **Edit layout**, so a layout you
  arranged before starts fresh.
- **Settings** is one pane of glass in the middle of the window, with its groups on the left.
  ([#87](https://github.com/2nieGarcia/narai/issues/87))
- The pop-out timer, the pill, the Now window, quick add, the drift card and the count pop-up match the new
  look. Settings → Small windows has six styles (Sheet, Pane, Horizon, Studio, Snowfall and Brush) and
  thirteen backgrounds, one for each window. ([#87](https://github.com/2nieGarcia/narai/issues/87))
- New logo: an N written with one brush. From December 1 to January 7 it wears snow in the taskbar and the
  tray. ([#88](https://github.com/2nieGarcia/narai/issues/88))
- The painting stands still while you work in another window, and with motion set to Subtle or Off.

### New

- **What's new** opens once after an update and lists what changed. Settings can open it again.
- If Narai is killed or the PC loses power during a session, the next start asks whether to log the time
  up to then or throw it away. At most the last minute is lost.
  ([#81](https://github.com/2nieGarcia/narai/issues/81))
- **Day starts at** (Settings → Tasks and calendar): pick an hour up to 11:00, and until then habits,
  counters, focus time and due dates still count for the day before. The default stays midnight.
  ([#73](https://github.com/2nieGarcia/narai/issues/73))
- Counters have a reset button. It asks first and sets only today's count to 0.
  ([#74](https://github.com/2nieGarcia/narai/issues/74))
- Settings can make the close button quit Narai instead of keeping it in the tray, and has a **Quit**
  button of its own. ([#72](https://github.com/2nieGarcia/narai/issues/72))
- Deleting a task offers **Undo**, and Ctrl+Z runs the Undo of the notification on screen.
- The timer asks what you are working on (optional) and shows it while it runs.
- **+** in the header adds a task, a habit or a counter from anywhere on the page.
- An open task has a bucket menu, so moving it no longer needs a drag.
- **Text size** in Settings (100, 110, 125 or 150%).

### Changed

- Time the PC spends asleep no longer counts as focus time.
- The welcome has four steps instead of eight, and offers an 8-hour goal.
- In Tasks, the header and the add box stay put and each column scrolls by itself. The four
  views moved into one **View** menu.
- A counter keeps the box for typing an amount in view, and has a labelled menu for shortcuts and
  editing.
- The Now window lists every open task, overdue and soonest first, with its date, and a click checks one off.
- Quick add points out a `/word` that is neither a bucket nor a day before saving it as text.
- The pop-out timer shows your total for today when counting up, like the dashboard and the pill.
- **Today** in the calendar comes back to this month.
- Small text and accent-coloured text are darker in light mode and lighter in dark mode, so every
  theme reads at 4.5:1 or better.
- Settings has links to its sections.
- When counting up, the floating pill shows your total for today, the same number as the dashboard,
  instead of only the current session. Counting down still shows the time left.
  ([#71](https://github.com/2nieGarcia/narai/issues/71))

### Fixed

- The What's new page no longer closes for good after one stray click. Only its own buttons mark it as read.
  ([#86](https://github.com/2nieGarcia/narai/issues/86))
- A focus session that ends while your folder can't be reached is kept and logged when the folder is back.
- One bad value in the settings file no longer resets every setting. The damaged file is kept next to it.
- OneDrive conflict copies named after a Windows PC, such as `tasks-DESKTOP-4F7K2QX.md`, are reported and no
  longer read as extra tasks and habits. So are copies from a PC with a name of its own, such as
  `Work-MYPC.md`, when the content matches the file beside it. A bucket like `Work-Home` stays a bucket.
  ([#82](https://github.com/2nieGarcia/narai/issues/82))
- An open task or session stays the same one when its file changes on another device.
- A session that ends or pauses while you type no longer saves or clears the half-typed text.
- A habit named like the start of another one ("Walk" and "Walk - 5km") can be ticked.
- A date you pick replaces a date typed in the task's text.
- Renaming or moving a bucket keeps its star and keeps it as the current bucket.
- Two saves at the same moment no longer lose one of them.
- Large task lists open and tick faster. Above 500 tasks, each group shows its first 10 and a button for the
  rest. ([#83](https://github.com/2nieGarcia/narai/issues/83))
- The first time you close the window, Narai says that it is still running in the tray.
  ([#72](https://github.com/2nieGarcia/narai/issues/72))
- A refresh no longer closes an open question, menu or date picker.
- Settings and dialogs take the keyboard focus, keep Tab inside, close with Esc and give the focus back.
  Start, Pause and Resume keep it too.
- The Session rhythm labels are on their axes instead of piled up in a corner.
- Notifications set to **Top** show at the top of the window, not at the end of the page.
- Date pickers and menus stay whole inside the window.
- Unticking a habit or task removes its "done" notification, and the same error shows once.

### Docs

- A [code signing policy](docs/CODE_SIGNING.md) and a [proposal for extensions](docs/EXTENSIONS.md).
  The README now says that Smart App Control blocks Narai until it is signed.

## 0.6.1 beta — December 2026

### Changed

- New app icon: a small habit grid whose lit days spell N, replacing Keel's hull. The README opens
  with the same grid at full width.

## 0.6.0 beta — December 2026

### New

- Counter cards: count anything through the day (glasses of water, pages, items made, calories) with
  a card per counter. Each has a name, an optional unit, a step (decimals allowed), optional quick
  amounts and an optional daily target; with no target there is no limit. Add or remove with the
  buttons, type any amount, or bind a global add and remove shortcut per counter from the card's
  keyboard button or Settings → Shortcuts. A press anywhere shows the new count in a small pop-up in
  the corner that fades out and lights up again on the next press. Counts are written to a
  `## Counters` section of the daily note, so past days stay readable without the app; definitions
  live in `counters/` in the vault. Create counters from the layout editor. ([#65](https://github.com/2nieGarcia/keel/issues/65))
- Quick add: `/bucket Name` makes a new bucket inside the current one and picks it, so the next
  line goes straight in. Tab still picks an existing bucket. ([#61](https://github.com/2nieGarcia/keel/issues/61))

### Changed

- Keel is now Narai: "What you repeat, you become." Installing it removes Keel and carries your
  settings over (theme, shortcuts, the vault path, start at sign-in). The vault and its files are
  untouched. New users get a suggested folder named Narai. Release files are now named Narai-*,
  and links point to github.com/2nieGarcia/narai
  ([#62](https://github.com/2nieGarcia/narai/issues/62)).
- A new welcome for first runs: eight short steps with a progress rail (folder, look, daily goal and
  lock-in length, drift apps, pill and sign-in, a first habit and task). Every choice applies live and
  is saved as you go; Enter moves on, Alt+Left goes back, and "Use defaults and open" skips the rest.
  Picking a folder that already holds Keel files opens it straight away.
  ([#62](https://github.com/2nieGarcia/keel/issues/62))

### Fixed

- The dashboard no longer flashes when it refreshes after a button, a global shortcut or coming back
  from another Keel window: segmented-control highlights stopped leaving fading copies behind, and
  the header stays solid when the page is scrolled. ([#60](https://github.com/2nieGarcia/keel/issues/60))

## 0.5.0 beta — November 2026

### New

- A current bucket you can set at any time, with or without a lock-in. A lock-in starts with it, and
  changing it mid-session keeps the clock running. A bucket that was renamed or deleted falls back to
  none. ([#51](https://github.com/2nieGarcia/keel/issues/51))
- One bucket picker on the dashboard, in the Now window (Tab) and in quick add (Tab): one level at a
  time, arrow keys to move and go in or out of nested buckets, Enter picks, Esc closes.
  ([#51](https://github.com/2nieGarcia/keel/issues/51), [#54](https://github.com/2nieGarcia/keel/issues/54))
- The Now window lists the current bucket's open tasks and then today's habits that are still due.
  Enter checks either off, Ctrl+Z undoes. ([#51](https://github.com/2nieGarcia/keel/issues/51))
- Dashboard cards on a grid: move, resize and hide each card. The grid button in the header turns on
  edit mode; hidden cards wait in a tray. Current session and daily goal are separate cards, and small
  cards switch to a compact form. Your old row layout carries over.
  ([#44](https://github.com/2nieGarcia/keel/issues/44))
- The floating pill sizes itself to the clock, bucket and button, so nothing gets cut off.
  ([#52](https://github.com/2nieGarcia/keel/issues/52))
- The floating pill and the Now window can sit on a fixed spot (a corner or the top or bottom centre),
  snap to the screen edges and the centre lines when you drop them near one, and come in four sizes.
  Settings → Timer.
  ([#53](https://github.com/2nieGarcia/keel/issues/53))
- Dashboard cards fit their size instead of scrolling: lists show the rows that fit and a "+N more"
  button opens the whole card in a pop-out (the calendar's due list too), the calendar shrinks to a week, and the consistency grid
  shrinks its cells. The session rhythm text no longer stretches, and scrollbars are slimmer and only
  show while you scroll or hover. Tasks still scrolls. ([#55](https://github.com/2nieGarcia/keel/issues/55))
- Every "are you sure?" (stop a lock-in, delete a task, bucket, session or archived habit) is one panel
  next to the button you pressed. The buttons say what they do, and focus starts on Keep when the
  action can't be undone. ([#57](https://github.com/2nieGarcia/keel/issues/57))
- The pop-out timer is a clean face made to be filmed: big bold HH MM SS digits in your accent colour,
  a thin progress bar (or a ring when the window is square), and the controls only show while the mouse
  is over it. Space pauses. ([#58](https://github.com/2nieGarcia/keel/issues/58))
- An open task edits in place: its name becomes editable where it sits, the steps follow, and one line
  holds the date, delete and close. Opening a task no longer scrolls the tasks card back to the top.
- The lock-in clock sizes itself to its card, so the clock size slider is gone.

## 0.4.2 beta — November 2026

Global shortcuts, a quick-add bar, a Now window, lock-ins tied to a bucket, a smaller floating pill
and read-only calendar feeds. Your files stay compatible.

### New

- Global shortcuts that work in any app, each one a show/hide toggle: Ctrl+Alt+K the floating pill,
  Ctrl+Alt+P pause or resume, Ctrl+Alt+N quick add, Ctrl+Alt+J the Now window. Change or turn them off
  in Settings → Shortcuts. ([#40](https://github.com/2nieGarcia/keel/issues/40))
- Quick add: a bar at the bottom of the screen, keyboard only. Type `/` for commands (`/today`,
  `/tomorrow`, `/mon`…, `/<bucket>`); suggestions show as you type and Tab completes them.
  ([#41](https://github.com/2nieGarcia/keel/issues/41))
- Now window: a small notepad with the task you're on and what's left in its bucket. Arrow keys and
  Enter check tasks off, Ctrl+Z undoes, drag the header to move it. Star a bucket to make it a
  priority. ([#42](https://github.com/2nieGarcia/keel/issues/42))
- A lock-in can be tied to a bucket. Switch the bucket from the hero tile, the pop-out timer or the
  Now window (Tab) without restarting the clock. The pill and the drift card show it.
- The floating timer is now a small pill in its own window: time first, play/pause, drag it anywhere
  and it opens there next time. ([#39](https://github.com/2nieGarcia/keel/issues/39))
- Calendars: paste an iCal feed address (Google Calendar's secret address works) in Settings to see
  today's events. Read-only; the address is kept in Keel's settings, never in your vault.
  ([#12](https://github.com/2nieGarcia/keel/issues/12))
- Contributing guide, code of conduct, and issue and pull request templates.
  ([#14](https://github.com/2nieGarcia/keel/issues/14))

## 0.4.1 beta — November 2026

A redesigned drift card, a dashboard you can rearrange, separate Keep on top switches, and fixes for
the 0.4.0 regressions. Your files stay compatible.

### New

- Keep on top is now two saved switches in Settings: one for the Keel window and one for the pop-out
  timer. Both hold after a pause, a drift card or a restart. The checkbox next to the timer flips the
  Keel one. ([#47](https://github.com/2nieGarcia/keel/issues/47))
- The drift card shows the window you drifted to, what you are working on and the time left, with
  Back to work and Stop. ([#38](https://github.com/2nieGarcia/keel/issues/38))
- Settings has a Layout section: show, hide and reorder the dashboard rows, or reset them. With the
  lock-in row hidden, the header gets a Start lock-in button. A first step toward sizing each card
  ([#44](https://github.com/2nieGarcia/keel/issues/44)). ([#43](https://github.com/2nieGarcia/keel/issues/43))

### Fixed

- The empty "Tasks" bucket no longer shows once other buckets exist; it comes back when a task lands
  in it. ([#32](https://github.com/2nieGarcia/keel/issues/32))
- The big clock fits its card when the time has hours. ([#33](https://github.com/2nieGarcia/keel/issues/33))
- Open Keel when I sign in is remembered, and each launch rewrites the startup entry, so an upgrade
  can no longer drop it. ([#34](https://github.com/2nieGarcia/keel/issues/34))
- Drift on Linux (X11) recovers when Keel starts before the display, and reads titles from apps
  that only set the older window name. ([#35](https://github.com/2nieGarcia/keel/issues/35))
- Keep on top no longer gets lost after the window is hidden and shown. ([#36](https://github.com/2nieGarcia/keel/issues/36))
- Clicking calendar dates quickly no longer makes the grid flicker. ([#37](https://github.com/2nieGarcia/keel/issues/37))
- Double-clicking Pop out opens one timer window, not two, and the timer buttons no longer freeze
  the app while the vault is read. ([#48](https://github.com/2nieGarcia/keel/issues/48))

### Removed

- The legacy `Keel_x64-setup.exe` download. Keel 0.3.0's Download button pointed at it; get 0.4.1
  from the releases page instead.

## 0.4.0 beta — November 2026

A redesigned dark screen, a timer that counts up or down toward a daily goal, four ways to browse tasks with drag and drop, a year-long consistency grid and calendar, and appearance settings. Your files stay compatible: the format only gains optional fields.

### New

- Lock in can count up with no end instead of down from a set length, toward a daily goal of 1 to 16 hours.
  Settings gain a timer mode, a default length and the goal. ([#24](https://github.com/2nieGarcia/keel/issues/24))
- Logged lock-in sessions now record the local time they started, like `- 25m — 21:46 · Thesis`. Older
  lines without a time still read fine. ([#25](https://github.com/2nieGarcia/keel/issues/25))
- Reorder tasks and steps, move a task to a chosen place in another bucket, and set or clear a
  task's due date in place; only the lines involved change in the file.
  ([#27](https://github.com/2nieGarcia/keel/issues/27))
- Habit history for up to a year: the backend can now report, for every day, which habits were scheduled and which were done. ([#28](https://github.com/2nieGarcia/keel/issues/28))
- Lock in for any length from 1 to 600 minutes: type the minutes next to the 25, 50 and 90 minute
  buttons. ([#17](https://github.com/2nieGarcia/keel/issues/17))
- The lock-in picker on the Now card was replaced by a plain timer with an optional label.
  ([#19](https://github.com/2nieGarcia/keel/issues/19), [#30](https://github.com/2nieGarcia/keel/issues/30))
- Habits can have an optional time of day, such as 07:30. Today lists timed habits first, earliest
  first, and the habit form has a field for it. The file format gains an optional `time` key;
  older versions keep it untouched. ([#20](https://github.com/2nieGarcia/keel/issues/20))
- **Don't log** ends a timer without writing it to the day's file.
  ([#21](https://github.com/2nieGarcia/keel/issues/21))
- Edit or delete today's logged lock-in sessions from the Today's sessions tile. Past days stay
  read-only. ([#21](https://github.com/2nieGarcia/keel/issues/21))
- Delete a task (with its steps) or a single step from the app, and restore or delete an archived
  habit. A habit with ticks in the last 30 days can't be deleted: keep it archived so they still
  count. ([#22](https://github.com/2nieGarcia/keel/issues/22))
- Appearance settings replace the fixed themes: mode (System, Light or Dark), dark background
  (Charcoal, Black, Graphite or Navy), accent colour (any hex colour, or Mono), and motion
  (System, Full, Subtle or Off), plus toast style and duration, the floating timer and keeping it
  on top, and the first day of the week. An old theme choice becomes the matching mode.
  ([#26](https://github.com/2nieGarcia/keel/issues/26))
- A new screen: a grid of tiles for the timer, habits, a calendar, tasks, a chart of today's
  sessions, the session list and a consistency grid. Tasks come as a board, folders, columns or
  projects, grouped by bucket or by due date, with drag and drop, a small due-date calendar,
  Undo on ticks, moves, new dates and renames, and a timer that counts up or down with a "Throw
  away N minutes?" check before a session is dropped. Animations follow the motion setting.
  ([#30](https://github.com/2nieGarcia/keel/issues/30))

### Changed

- Installers are now named for the system they are for: `Keel-Windows-Setup.exe`, `Keel-Linux-Ubuntu-Debian.deb`, `Keel-Linux-Fedora-openSUSE.rpm` and `Keel-Linux-Any.AppImage`. `Keel_x64-setup.exe` stays one more release so Keel 0.3.0's Download button keeps working.
- Step suggestions from the local model are on hold: the screen no longer offers them, and the
  Settings fields for the model and automatic steps are gone. The code stays in place for later.
  ([#29](https://github.com/2nieGarcia/keel/issues/29))

### Fixed

- The habit field "Who this makes you" is now "Who you're becoming", with a hint saying what it is
  for. On Today it shows on its own line under the habit instead of being joined to the minimum.
  ([#18](https://github.com/2nieGarcia/keel/issues/18))
- Form input fixes: editing a task no longer saves on Escape or twice, "Some days" with no day
  ticked is refused instead of saving every day, unknown weekday names are rejected, and double
  clicks no longer send a save twice. ([#18](https://github.com/2nieGarcia/keel/issues/18))

## 0.3.0 beta — November 2026

Buckets for tasks, themes, a first-run welcome, Check for updates, and Linux packages. Your files and their format stay compatible: a vault without buckets is unchanged.

### New

- Task buckets: group tasks into nested buckets such as School and School/Math. Each bucket is a
  Markdown file under `tasks/`, so a vault without them is unchanged. Create, rename and delete
  buckets, add a task straight into one, and move tasks between them from the Tasks card.
  ([#16](https://github.com/2nieGarcia/keel/issues/16))
- Linux packages: `.deb` (Ubuntu, Debian, Mint), `.rpm` (Fedora, openSUSE) and `.AppImage` (any
  distro), attached to each release next to the Windows installer under fixed names. The idle
  check works on GNOME and KDE Plasma. Drift detection works on X11 only: Wayland does not let
  apps read other apps' window titles, and Settings says so on a Wayland session.
  ([#13](https://github.com/2nieGarcia/keel/issues/13))
- Every push is tested on Ubuntu and Windows in GitHub Actions, and every release is built there.
- **Check for updates** in Settings: shows the installed version and, when you click it, asks
  GitHub for the latest release and says "You're up to date", "0.3.0 is available" with a
  **Download** button, or "Couldn't check for updates". It sends one request and only on click:
  nothing at startup or in the background, and nothing about you or your vault.
  ([#8](https://github.com/2nieGarcia/keel/issues/8))
- Theme selection in Settings: System (the default, light or dark following Windows), Keel light,
  Keel dark, Paper, Midnight, Forest, Ocean, Sunset, High contrast and Mono. Paper, Forest,
  Ocean, Sunset, High contrast and Mono also follow Windows light or dark. A theme applies at once
  to the main window, the pop-out timer and the drift card, and is kept in `settings.json`; an
  unknown name there falls back to System. ([#9](https://github.com/2nieGarcia/keel/issues/9))
- A step-by-step welcome on first run: what Keel is, picking the folder, opening at sign-in, and
  optional starter habits, landing on today's dashboard. Opening a folder that already has habits
  (Keel on another PC) skips the habit step. ([#10](https://github.com/2nieGarcia/keel/issues/10))

### Fixed

- An unknown "date a new task starts with" in a hand-edited `settings.json` no longer makes Keel
  forget all its settings, including the folder: it falls back to No date.

## 0.2.0 beta — November 2026

Everything on one screen, a pop-out timer, faster task entry, and a drift warning you can't miss.
Your files and their format are unchanged.

### New

- One-click due dates when adding a task: Today, Tomorrow, This week, No date, or Other… for any
  date. A setting picks the date a new task starts with (No date or Today).
  ([#6](https://github.com/2nieGarcia/keel/issues/6))
- One screen for everything: Habits, Now and Tasks, and the last 30 days sit side by side as
  cards on a wide window and stack on a narrow one. The Habits and Stats pages are gone; habits
  are created and edited inside their card. The window opens at 1280×680.
  ([#4](https://github.com/2nieGarcia/keel/issues/4))
- Pop-out lock-in timer: a frameless window with a big clock, pause, resume and stop, for a second
  monitor. It remembers its size and spot, and comes back onto the main screen if that monitor is
  unplugged. ([#5](https://github.com/2nieGarcia/keel/issues/5))

### Fixed

- The Settings section folded shut after every change. It now stays open.
- The lock-in timer kept running after "You drifted". It now pauses from the moment you switched
  to the distraction until you click Back to work or Resume, and that time is not logged. A new
  setting, "Pause the timer while drifted", is on by default.
  ([#2](https://github.com/2nieGarcia/keel/issues/2))
- Drifting only flashed the taskbar, which was easy to miss. A drift now opens a small card on top
  of the distracting app with **Back to work**, and shows a Windows notification. Keel's main
  window no longer jumps over your screen. ([#1](https://github.com/2nieGarcia/keel/issues/1))
- Task steps folded away after every click. They now always show under their task, and the
  "Done" and "Everything else" sections stay open or closed the way you left them.
  ([#3](https://github.com/2nieGarcia/keel/issues/3))

## 0.1.0 beta — November 2026

The first version you can install and use every day. Keel was rebuilt from a TypeScript
prototype into a Rust app for Windows. Your files stay plain Markdown, and the format is
unchanged, so a vault from the prototype opens as-is.

### New

- **Today screen** that opens at sign-in and leads with one priority ("Now"), then today's habits
  and open tasks. Closing it keeps Keel in the tray for an instant reopen.
- **Habits** you can create, rename and archive in the app, with Atomic Habits prompts and
  one-tap templates (Drink water, Read, Walk, Journal, Stretch, Meditate). Renaming keeps your
  history.
- **Lock in**: 25, 50 or 90 minute sessions in Focus Mode, with pause, a clock you can make as big
  as the window, and the minutes logged under `## Focus` in that day's file.
- **Gentle nudges** during a lock-in: a long pause, no input on the PC for a while, or a
  distracting window (Instagram and Facebook by default) left in front. Each one appears inside
  Keel. Nothing is ever blocked or recorded.
- **First steps for tasks**: an optional small language model on your own PC (Ollama) suggests 3–5
  tiny steps. You edit, remove or add your own before anything is saved.
- **Stats** for the last 30 days: completion rate per habit, a day-by-day grid, and focus time.
  Deliberately no streak counters.
- **Settings** for every threshold: idle check, pause limit, pull-back delay, distraction words,
  clock size, and the local model.
- **Installer** for your user only, with no admin rights needed.

### Safety

- Every save changes only the line it means to and re-reads the file first, so it never
  overwrites a change synced from another device.
- Files that look damaged by an interrupted sync are shown to you and never written. Sync
  conflict copies are listed and never deleted.
- Startup reads only the last 30 days, so years of notes still open in milliseconds.

### Fixed during the beta

- The pull-back prompt didn't appear over other apps: Keel now comes back on top.
- The focus clock could jump after pausing and resuming: it now follows the session's real time.
- A file cut short by an interrupted sync could gain a stray character when a task was added.
- Text with a line break could create an extra, already-ticked task.

### Known limits

See [Known limits in this beta](README.md#known-limits-in-this-beta).
