# Extensions

**Status: proposal. None of this is built.** There is no extension loader in Narai today, and the
names and formats below can still change. Discussion:
[#11](https://github.com/2nieGarcia/narai/issues/11).

## What works today, without extensions

The vault is plain Markdown in a documented, CC0 format ([spec/FORMAT.md](../spec/FORMAT.md)). Any
script can read and write habits, tasks, counters and focus sessions, and Narai shows the change on
its next refresh (when you return to the window, or within a minute while it is open).

If your idea is "add tasks from somewhere" or "make a report from my notes", write a script. It
needs no permission from Narai and keeps working if Narai goes away. To stay safe next to a running
Narai and a sync client, do what Narai does: change only your own line, re-read the file just
before writing, write to a temporary file in the same folder, and rename it into place.

Extensions are for what a script can't do: put something on the dashboard, or add a command to the
app.

## Decisions

### 1. Sandbox: a locked-down iframe, not WebAssembly

Each extension runs in its own `<iframe sandbox="allow-scripts">` inside the dashboard, without
`allow-same-origin`, so it has an opaque origin: it cannot read Narai's page, storage or other
extensions. Its only way out is `postMessage` to Narai, which checks every call.

- The dashboard is web UI, so a card needs HTML anyway. WebAssembly would isolate the logic and
  still need an iframe for the card: two systems for one job.
- A WebAssembly runtime would add megabytes to a 4 MB app.
- What it costs: isolation depends on the webview (WebView2, WebKitGTK) staying patched, and an
  extension with no visible card has nowhere to run. Both are acceptable for a first version.

**Must be proven before anything ships:** Tauri's own bridge (`window.__TAURI__`, IPC) is not
reachable from inside the iframe, on Windows and on Linux. If it is reachable, the sandbox is
worthless and this decision has to be made again.

### 2. Source: local folders only

You install an extension by picking its folder. Narai copies it to its own app-data folder, next to
`settings.json`, never into the vault: a vault syncs, and synced code would install itself on every
device.

There is no registry. A registry is a server to run and a promise that someone reviewed what is on
it, and neither exists. A list of links in this repository can come first.

### 3. Surfaces: a dashboard card, and commands

- **Card:** one per extension, in the same grid as the built-in cards, so moving, resizing and
  hiding work as they do now.
- **Command:** an action with a name, which the user can bind to a shortcut in Settings.

Not in the first version: Settings sections, extra windows, tray entries, changes to built-in
cards, and themes.

### 4. Network: none in the first version

"Nothing about you leaves your PC" is the promise people install Narai for. An extension that can
read notes and reach the internet can break it, so version 1 has no network permission, and the
iframe's content security policy blocks requests.

If it is added later, it goes through Narai, only to hosts named in the manifest, over HTTPS, and
the install screen names those hosts. An extension that asks for both vault access and the network
gets a stronger warning, because that pair is what a data thief needs.

### 5. Writes go through Narai

Extensions never touch files. They ask for an action ("add this task") and Narai does it through
`keel_fs::edit`, so one-line edits, read-verify-write, quarantine and "past days are read-only" hold
for extensions too.

## The manifest

A folder with `narai-extension.json` at its root:

```json
{
  "id": "word-count",
  "name": "Word count",
  "version": "1.0.0",
  "author": "Your name",
  "description": "How many words you wrote in today's note.",
  "api": 1,
  "entry": "index.html",
  "permissions": ["today:read", "notes:read"],
  "card": { "title": "Words today", "w": 3, "h": 2 },
  "commands": [{ "id": "refresh", "title": "Count again" }]
}
```

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Lowercase letters, digits and `-`. Unique among installed extensions. |
| `name`, `version`, `author` | yes | Shown before installing and in Settings. |
| `description` | no | One sentence. |
| `api` | yes | The API version it was written for. Narai refuses a version it does not know. |
| `entry` | yes | An HTML file inside the folder. Paths that leave the folder are refused. |
| `permissions` | yes | From the list below; `[]` is fine. An unknown permission refuses the install. |
| `card` | no | Title and starting size in grid units. |
| `commands` | no | Actions the user can bind to a shortcut. |

## Permissions

Shown in plain words before installing. An update that asks for more asks again.

| Permission | What the user reads |
| --- | --- |
| `today:read` | See today's habits, tasks, counters and focus time |
| `history:read` | See your past days |
| `notes:read` | Read everything you wrote in your daily notes |
| `habits:write` | Tick and untick today's habits |
| `tasks:write` | Add and tick tasks |
| `counters:write` | Change today's counts |

Deleting, renaming, editing past days, and reading window titles are not offered at all.

## API, version 1

Calls are `postMessage` requests with an id, and Narai answers with the same id. A small script
shipped with Narai wraps them:

| Call | Needs | Gives |
| --- | --- | --- |
| `narai.today()` | `today:read` | Today's view, the shape the dashboard uses |
| `narai.history(days)` | `history:read` | Habits and focus minutes per day, up to 371 days |
| `narai.note(date)` | `notes:read` | The text of one daily note, or `null` |
| `narai.setHabit(name, done)` | `habits:write` | Nothing; fails if the habit is not due today |
| `narai.addTask({ text, bucket, due })` | `tasks:write` | Nothing |
| `narai.setTask(task, done)` | `tasks:write` | Nothing; fails if the task moved or is ambiguous |
| `narai.bumpCounter(slug, amount)` | `counters:write` | The new count |
| `narai.onChange(fn)` | nothing | Runs `fn` after a refresh. Carries no data. |
| `narai.onCommand(id, fn)` | nothing | Runs `fn` when the user triggers the command |
| `narai.theme()` | nothing | Mode and accent colour, so a card can match |

A call without its permission fails with an error that names the permission.

Every function here has to keep working for as long as `api: 1` is accepted, so the list stays short
on purpose. Adding a call is easy. Removing one breaks people.

### Example

The card for the manifest above:

```html
<p id="n">…</p>
<script src="narai-api.js"></script>
<script>
  async function count() {
    const { date } = await narai.today();
    const text = (await narai.note(date)) ?? "";
    const words = text.split(/\s+/).filter(Boolean).length;
    document.getElementById("n").textContent = `${words} words`;
  }
  narai.onChange(count);
  narai.onCommand("refresh", count);
  count();
</script>
```

## Why the calendar is in core

Calendar feeds ([#12](https://github.com/2nieGarcia/narai/issues/12)) were the candidate for the
first extension. They ship in Narai itself, because they need exactly what version 1 withholds:
network access, and a secret feed address. The parser is also pure Rust in `keel-core` with its own
tests, which an extension could not reuse.

## Risks

- `notes:read` exposes everything in a private journal. With no network permission an extension
  can show it but not send it, which is the main reason for decision 4.
- People click through permission screens. Few permissions, in plain words, is the best defence
  available; it is not a complete one.
- Extensions are other people's code. Narai can limit what they reach, not promise they are good.

## Before this can be built

1. Agree on the five decisions above in #11.
2. Prove the iframe cannot reach Tauri's bridge, on Windows and on Linux.
3. Build the word-count example against a prototype. If the API feels wrong there, change it before
   anyone depends on it.
