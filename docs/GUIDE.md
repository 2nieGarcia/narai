# Using Narai

Every part of the app in detail. For what Narai is and how to install it, see the [README](../README.md).

## First start

A short welcome takes four steps, with **Back** on every step.

- **Your folder.** Narai suggests `OneDrive\Narai` when OneDrive is set up. Any folder works, including one
  inside an Obsidian vault. If you already use Narai on another PC, pick the same synced folder.
- **Starter habits.** In a new folder you can tick a few, or none.
- **Open Narai when I sign in.** Narai then opens a few seconds after you sign in, because Windows delays
  sign-in apps.

Closing the window keeps Narai in the tray, so your shortcuts keep working. To quit, use the tray icon or
Settings, where you can also make the close button quit.

Installing Narai over Keel removes Keel and keeps your settings and your folder.

## The main screen

Everything is on one screen: a large clock on a painting, and under it one glass sheet with today's
habits, your task board and your counters. Drag the sheet's handle to give the clock or the sheet
more room, or click it to raise the sheet over the clock for a moment. The calendar, your time and
the year are buttons in the header; open one, or **Pin** it beside the clock.

**Layout** in the header (also in Settings) sets the rest: the clock left, centred or right, habits
on either side in one or two columns, what is pinned, a button or off, and four arrangements to
start from. **+** adds a task, a habit or a counter. On a narrow window everything stacks.

- **Habits.** The habits due today, each with a box per day of this week. From ten habits on, the
  finished ones fold away. Press **Habits** to see the whole month, a habit's name to change it, and
  **Edit** to reorder or archive. Drag a habit to put it where you want it.
  Create them from Atomic Habits prompts: who you're becoming, the two-minute version, and when
  you will do it. Give a habit an optional time of day (for example 07:30) and Today lists the
  timed ones first, earliest first. It is only a hint for order and display, not a reminder.
  Rename one and its history still counts; archive one and nothing is deleted. Restore an archived
  habit, or delete its file for good. A habit with ticks in the last 30 days can't be deleted:
  keep it archived so they still count.
  A habit can also have a target: a count, such as 3 problems, or minutes of focus on a list. Its
  row shows how far you are, with buttons to count up or down, and a count can follow one of your
  counters instead. The habit ticks itself when you reach the target, and **Undo** takes the tick back.
- **Tasks.** Four views of the same tasks, picked from the **View** menu in the card header:
  **Board** (a card per task, a coloured column per list), **Folders** (a column per level, like a file
  browser), **Columns** and **Projects** (a tree of lists beside the tasks). Group by list or
  by due date. Sort tasks into **lists** (School, School/Math); each is a file under `tasks/`.
  Write `#quick` or any other `#word` in a task's name to tag it. Click a tag under a task to show only
  the tasks that have it, and click it again to show the rest.
  Drag a task onto another list or group to move it, drag to reorder tasks and steps, and drag a
  list onto another to nest it. To put lists in your own order, drag one to the edge of another or
  press Alt+Up or Alt+Down; the order is kept on this PC. Set a due date from a small calendar with quick picks (Today,
  Tomorrow, Weekend, Next week). Open a task to rename it, add steps, change its date or list, or
  delete it; a delete asks first. Ticks, moves, new dates, renames and task deletes offer **Undo** in
  the notification, and Ctrl+Z does the same while it shows.
  In Settings, lists inside lists on the board either sit inside their parent's column (the default) or
  get columns of their own.
- **Linked folders.** A project folder can be a list: its tasks live in a `narai.md` file inside it.
  Choose **Link a folder…** under **+ New** or in Settings. Narai reads and writes only that file, and
  creates it only when you say so. Changes made to it elsewhere show up within a few seconds. A linked
  folder holds no other lists inside it, and **Unlink** leaves the file where it is. The list of linked
  folders is kept on this PC. **If the folder is a public repository and you commit `narai.md`, anyone
  can read those tasks.**
- **Timer.** Count up with no end (the dashboard and the floating clock both show your total for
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
- **Pull me back.** During a timer, Narai checks the title of the window in front against a few words
  you set in Settings (`instagram, facebook` by default). On a match it flashes its taskbar
  icon. After 20 seconds a small card appears on top of Instagram, on the screen your mouse is
  on, saying "You got distracted by Instagram. Back to work?", along with a Windows notification. Narai's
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
  session climbs to its length and drops, and a running one grows live. Below it, the sessions, newest
  or longest first. Edit a session's minutes or label, or delete it (only today's: past days are
  read-only). Sessions logged without a start time are listed but left off the chart.
- **Consistency.** A GitHub-style grid for the last year, 26 weeks or 12 weeks. It shows all
  habits (each day shaded by the share of scheduled habits done) or one habit (done, missed or not
  scheduled). Under it: the percentage of scheduled days done, the number of ticks, and a rate bar
  per habit; click one to show just that habit. There are no streaks, on purpose.
- **Small windows.** Each has a global shortcut you can change in Settings: the floating clock
  (Ctrl+Alt+K), quick add (Ctrl+Alt+N) and the **Now window** (Ctrl+Alt+J), which lists the open tasks
  in your current list (all of them with no list), soonest due first, then today's habits. In quick add and in the Tasks card's add boxes, `/fri`,
  `/tomorrow` or `/2026-12-31` sets a day and `/School` picks a list; `/list Name` in quick add makes a new one. A `/word` it doesn't know is
  questioned before it is saved as text.
- **Notifications.** Short messages for what just happened, bottom right by default; Settings can
  move them to the top, and set how long they stay (errors
  stay until closed).
- **Settings.** Everything is yours to change, and changes apply to every Narai window at once.
  Appearance: mode (System, the default, follows Windows light or dark; or Light or Dark), the
  painting (Snow night, Handscroll, Mist, or Range, whose ridges are your year of habits), the accent
  colour (the painting's own, any hex colour, or Mono), text
  size (80 to 150%; Ctrl with plus, minus or 0 changes it from the keyboard) and motion (System, Full, Subtle or Off; Off turns the animations away entirely).
  Small windows: one of six styles for the pop-out timer, the floating clock, the Now window, quick add, the distraction
  card and the count pop-up, a background for each (a painting, snow, glass, night sky, northern lights,
  ink, paper or plain), and their size and place. The glass backgrounds show your painting on Linux, or when Windows transparency effects are off.
  Timer: count up or down, default length, daily goal and keeping Narai on top.
  Staying focused: the idle check (default 5 minutes, 0 = off), the pause limit (5 minutes), the
  pull-back delay (20 seconds, 0 = at once), whether the timer pauses while you are distracted (on) and the
  distraction words. Tasks and calendar: the date a new task starts with (No date or Today), the
  first day of the week, how lists inside lists show on the board, and **Day starts at**: work past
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
- **Calendar feeds.** Narai fetches only the iCal URLs you add in Settings, over HTTPS. They are
  read-only and never stored in your vault.
- **Google Calendar.** In Settings, Calendars, click **Connect Google Calendar**, sign in in your
  browser and tick both boxes. Today's events show with those of your feeds; switch each calendar on
  or off there. Narai can only read. The sign-in is kept in the Windows Credential Manager and
  today's events in a small file in Narai's cache folder, never in your vault. **Disconnect** removes
  both and tells Google to end the sign-in. Windows only; on Linux use a calendar feed. A copy of
  Narai built without a Google client does not show the button.

There are no streak counters. A number that resets to zero is the mechanism that turns one missed
day into quitting. Instead, a single "don't miss twice" line appears after a missed day and
disappears the moment you're back.

## Prompt box

Type "gym done, read 30 minutes, essay due Friday" and Narai shows the changes it understood. It is
off until you turn it on.

1. Open Settings, **Assistants**, and choose who reads it under **Prompt box**:
   - **Claude Code** or **OpenCode**, if installed and signed in on this PC. Narai starts it with every
     tool off and never sees your sign-in. OpenCode uses its default model: your own OpenCode settings
     are not read.
   - **Anthropic API key** (Windows): paste a key. It is kept in the Windows Credential Manager. Your
     Anthropic account is billed for each use.
2. Press **Ctrl+Alt+A** in any app (change it in Settings, **Shortcuts**), or pick **Prompt box** in
   the tray menu.
3. Type, press Enter, read the changes, press Enter again to apply. Nothing is written before that.
   **Undo** takes them all back. It cannot take back starting, pausing or stopping the timer,
   and it leaves alone any file that changed since.

If a part is unclear, the box asks. A sentence that adds a task and then changes it ("add essay and
tick it") can't be done in one go. It cannot delete anything.

**Cancel** stops the request. With an API key it closes the connection, but what was already written
may still be billed.

Your sentence and today's tasks, habits and counters go to the one you chose, using your account
there.

### Speaking instead of typing (Windows)

1. Open Settings, **Assistants**, and click **Download** under **Speak to the prompt box** (69 MB).
2. Hold **Ctrl+Alt+S** (change it in Settings, **Shortcuts**), talk, and let go. A red mark shows
   while the microphone is on; it is on only while you hold the keys, for a minute at most.
3. The words appear in the prompt box. Correct them, then press Enter as usual. Nothing is sent
   before that.

Speech is turned into words on your PC, in English, and the sound is never saved or sent. **Escape**
throws it away. **Remove**, in the same place in Settings, deletes the download.

If nothing is heard, allow desktop apps to use the microphone in Windows Settings, **Privacy**,
**Microphone**. If Narai says Windows is missing a part, install the
[Microsoft Visual C++ Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe) (x64).

## Assistants

An assistant on this PC, such as Claude Code or OpenCode, can read today's tasks, habits and
counters, change them, and run your timer. "Gym done, essay due Friday" becomes those two changes. It cannot
delete anything. What it reads goes to the company behind it.

1. Open Settings, **Assistants**, and turn on **Let assistants change Narai**.
2. Copy what Narai shows for your assistant:
   - **Claude Code:** run the `claude mcp add` command once in a terminal.
   - **OpenCode:** add the block to `opencode.json` (in `~/.config/opencode/` for every project). The
     block is for OpenCode 2. OpenCode 1 takes the `narai` entry directly under `mcp`, without
     `servers`.
3. Keep Narai running, and ask. A message appears in Narai for each change.

It works only with programs on the same PC and opens no network port; a chat website cannot use it.
If you move or reinstall Narai somewhere else, copy the command again. Turning the switch off stops
it at once.

## What works on Linux

Linux stays at version 0.7.1 for now. Newer features are Windows only until its builds come back, and
**Check for updates** may still name a newer version.

It depends on the desktop:

- **Idle check:** works on GNOME and KDE Plasma (it asks the desktop over D-Bus). On other
  desktops it may never fire.
- **Pull me back (distractions):** works on X11 only. **Wayland does not let apps read other apps'
  window titles**, so on a Wayland session Narai cannot see that you switched to a distraction and
  says so in Settings. Choose an "on Xorg" session at the login screen if you want it.
- **Distraction card and pop-out timer:** some Wayland compositors ignore "always on top" and window
  positions, so the card may open behind other windows and the pop-out may not reopen where you
  left it.
- The tray icon needs `libayatana-appindicator`, which the .deb and .rpm pull in. GNOME hides tray
  icons unless the AppIndicator extension is on (Ubuntu ships it on).
