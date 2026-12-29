# Actions: one list for every assistant

An assistant should turn "gym done, 3 CTF problems, essay due Friday" into the right changes. Any
assistant can do it, because they all call the same actions, listed in
`apps/desktop/src-tauri/src/actions.rs`. **No assistant is required.** With none set up, Narai
works exactly as it does without the list. Nothing outside the tests calls it yet: #101 (MCP),
#102 (prompt box) and #103 (local model) will.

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
