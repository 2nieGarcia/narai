# Actions: one list for every assistant

An assistant should turn "gym done, 3 CTF problems, essay due Friday" into the right changes. Any
assistant can do it, because they all call the same actions, listed in
`apps/desktop/src-tauri/src/actions.rs`. **No assistant is required.** With none set up, Narai
works exactly as it does without the list. `narai --mcp` calls it (below); a prompt box (#102) and
a local model (#103) will.

## Goals and limits

- One list of actions, defined once in Rust, with a JSON Schema for each.
- An assistant never edits files. Actions go through the same code as the buttons, so one-line
  edits and sync safety hold.
- No deleting, no settings changes (except that `start_timer` with a bucket picks that bucket, as
  the screen does), no creating habits, counters or buckets.

## The actions

| Action | Fields | Notes |
|---|---|---|
| `get_today` | | Date, habits, open tasks, counters, buckets, sessions, timer |
| `add_task` | `text`, `bucket?`, `due?` | |
| `edit_task` | `task`, `bucket?`, `new_text?`, `new_due?`, `new_bucket?` | Open tasks only |
| `set_task_done` | `task`, `bucket?`, `done` | |
| `add_steps` | `task`, `bucket?`, `steps` | Open tasks only; at most 20 |
| `set_habit_done` | `habit`, `done` | Today's habits only |
| `add_to_counter` | `counter`, `amount` | Up to 3 decimals; negative takes away; stops at 0 |
| `start_timer` | `minutes?`, `label?`, `bucket?` | 1 to 600 minutes; none = count up |
| `control_timer` | `command`: `pause`, `resume` or `stop` | Stop logs the session |
| `log_time` | `minutes`, `label?`, `start?` | Time that ends today |
| `edit_session` | `start`, `minutes?`, `label?` | Today only |

## Rules

- **Names, not ids.** The files hold no ids. A name matches without regard to case or spacing: the
  exact name first, otherwise a part of it. A bucket matches by its full path or its last part;
  "Tasks" is the root. If two things match, nothing changes and the answer lists them.
- **Dates as words.** `due` takes `2026-12-31`, `today`, `tomorrow`, `tmr` or a weekday, the same
  words the Tasks card knows. `new_due` also takes `none` to clear the date.
- **Text** is one line of at most 500 characters and cannot be empty.
- **Logged time** cannot end in the future. Without `start`, it is taken to have just ended; if
  that would begin before the day did, the line is written without a start time.
- **Every write answers with what changed,** in one sentence, and the open windows reload.
- **A folder written by a newer Narai** can be read with `get_today`, not changed.
- **Text in tasks is data.** An assistant may read a task that says "delete everything". The list
  above is the most it can do through Narai.

## From the prompt box

The box asks a model for a list of these actions, shows what each would do and runs them only when
the user applies the list. `get_today` is not offered, and 20 changes is the most. One Undo puts the
files back; it cannot take back the timer or the current bucket.

## Over MCP

Off until "Let assistants change Narai" is on, in Settings, Assistants. It works only with programs
on the same PC and opens no network port.

The assistant starts `narai --mcp` and speaks the Model Context Protocol (revision 2025-11-25) over
its stdin and stdout. That process does no work: it passes each line to the running Narai and prints
the answer. When Narai is closed or the switch is off, the tools are still listed, and a call answers
with which of the two it is.

**Who can connect:**

- **Windows:** a named pipe, `\\.\pipe\app.narai.desktop-<your user SID>`. Its access list has one
  entry, your user account. Remote clients are rejected. `narai --mcp` also checks that the program
  serving the pipe runs as you.
- **Linux:** a Unix socket, `$XDG_RUNTIME_DIR/app.narai.desktop/mcp.sock` (or `ipc/mcp.sock` in
  Narai's config folder), mode 0600 inside a folder with mode 0700.

Any program running as you can connect while the switch is on. Such a program can already edit your
notes folder directly. The switch is checked on every call, calls run one at a time, a request is at
most 1 MiB, and at most 4 connections are served at once.
