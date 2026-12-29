# Narai Vault Format

**Format version:** 1
**Status:** Draft — may change until the first tagged release, frozen thereafter.
**License:** This specification is released under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)
(public domain). Implement it, fork it, or build a competing app on it with no permission needed.
The *reference implementation* is Apache-2.0; this document is not.

> Written for Narai (called Keel up to 0.5.0). The format does not depend on the product name.

---

## 0. Why this document exists first

The files outlive the application. Anyone must be able to write a reader for this format from this
document alone, without reading the reference implementation. If this spec and the code ever
disagree, **the spec is correct and the code is a bug.**

---

## 1. Design rules

1. **Markdown is the source of truth.** No database is canonical. Any index or cache is derived and
   must be fully rebuildable by re-reading the vault.
2. **A human wrote it, a human can fix it.** Every file must be readable and editable in any plain
   text editor without knowing this spec.
3. **Tolerant reader, conservative writer.** Accept reasonable variations; emit exactly one.
4. **Preserve the unknown.** Content an implementation does not understand must survive a
   read-modify-write cycle byte-for-byte. This is a hard requirement, not best-effort.
5. **No machine noise.** No IDs, checksums, or serial numbers in body text. The cost of this choice
   is documented in section 7.
6. **Local calendar dates only.** No timestamps, no timezones, no clocks. See section 6.

---

## 2. Vault layout

```
Vault/
├── habits/
│   ├── read.md                 Habit definition. One file per habit.
│   └── exercise.md
├── daily/
│   └── 2026-09-08.md           Record of one day. Canonical completion record.
├── tasks.md                    Flat task list, open and done.
├── tasks/                      Optional buckets: one Markdown file per bucket, nested in folders.
├── counters/                   Optional counter definitions. One file per counter.
├── archive/                    Files moved here by explicit user action only.
└── habits.config.md            Vault-level settings. Optional.
```

Directory names are fixed in format version 1.

A vault is identified by the presence of a `habits/` directory. Nothing else is required; every
other path is created lazily on first use.

**Never stored in the vault:** window geometry, the last-opened view, the vault path itself, caches,
indexes, or any other device-specific state. Such state belongs in the operating system's
application-data directory. A vault must be identical on every device that syncs it, so there is
nothing for sync to fight over.

Files that are not recognised by this spec are **ignored and never modified**. A vault may sit
inside a larger Obsidian vault alongside unrelated notes.

---

## 3. Habit files — `habits/<slug>.md`

A habit definition. Written when the user creates or edits a habit; **never written by the act of
completing a habit.** This keeps habit files cold, which keeps them out of sync conflicts.

```markdown
---
type: habit
name: Read
identity: Someone who reads every day
frequency: daily
minimum: 2 pages
time: "07:30"
created: 2026-09-08
---

Cue: after I put my phone on the charger.
```

### Frontmatter fields

| Field | Required | Meaning |
|---|---|---|
| `type` | yes | Must be `habit`. A file in `habits/` without this is ignored. |
| `name` | yes | Display name, and the key used to match completions (section 7). |
| `frequency` | yes | `daily`, or omit in favour of `days`. |
| `days` | no | Weekday list, e.g. `[mon, wed, fri]`. Mutually exclusive with `frequency: daily`. |
| `aliases` | no | Former names. Used to match historical completions after a rename. |
| `identity` | no | Free text. The "who this makes me" statement. |
| `minimum` | no | Free text. The smallest version that still counts, e.g. `2 pages`. |
| `time` | no | Local wall-clock time of day, `HH:MM` 24-hour, quoted. A hint for ordering and display only: never an instant, never a reminder (sections 6 and 12). Readers ignore a value they can't parse. |
| `created` | no | `YYYY-MM-DD`. |
| `archived` | no | `true` hides the habit from today's list without deleting anything. |
| `target` | no | An amount to reach in a day: a positive number in the section 4 number form. Without a valid one the habit has no target, and `unit`, `counter` and `bucket` are ignored. |
| `unit` | no | Free text written after the number, e.g. `problems`. |
| `counter` | no | The name of a counter (section 3.1) the habit follows, matched as in section 7, aliases included. |
| `bucket` | no | A bucket path (section 5.1), `Tasks` for the root. The target is then minutes of focus sessions on that bucket and the ones inside it. Wins over `counter`. |

A habit with a `target` has progress for each day, always a normal line in that day's `Counters`
section (section 4):

- With a `bucket`: a line under the habit's `name` or an alias, in minutes: `- Read: 30 min`.
- Otherwise, the line of the counter named by `counter`; failing that (no `counter`, or one that
  matches no counter that is not archived), of a counter whose name matches the habit's `name` or
  one of its `aliases`.
  Habits following one counter share its count.
- A habit with `bucket` that shares a name or alias with a counter has no line and no progress:
  its minutes would land in that counter's count. Writers **must** refuse to create such a pair.
- Otherwise a line under the habit's `name` or an alias: `- Solve problems: 3 problems`.

Body text below the frontmatter is free-form and belongs to the user. An implementation **must
preserve it exactly** and must preserve any frontmatter key it does not recognise. The one
exception is the cue: an application may show and edit the first body line outside code fences that
starts with `Cue:` (any case), as the text after the colon; failing that, the first non-blank body
line, if it is followed by a blank line or the end of the file and does not start with whitespace,
`#`, `>`, `-`, `*`, `+`, a number followed by `.` or `)`, `|`, a code fence, `<` or `![`. Editing the
cue must change nothing else in the body beyond adding or removing that line and its blank lines.

The filename slug is not semantically meaningful; `name` is. Renaming a file does not rename a
habit.

### 3.1 Counter files — `counters/<slug>.md`

A counter counts a quantity through the day: glasses of water, items made, calories. Like a habit
file, a counter file is cold: written when the user creates or edits the counter, never by counting.
The counts themselves live in the daily file (section 4, Counters).

```markdown
---
type: counter
name: Calories
unit: kcal
step: 100
quick: [250, 500]
target: 2000
created: 2026-12-04
---
```

| Field | Required | Meaning |
|---|---|---|
| `type` | yes | Must be `counter`. A file in `counters/` without this is ignored. |
| `name` | yes | Display name, and the key used to match the daily `Counters` lines. |
| `aliases` | no | Former names, so counts written before a rename still match. |
| `unit` | no | Free text written after the number, e.g. `glasses`, `pcs`, `kcal`. |
| `step` | no | The amount one press adds or removes. A positive number in the section 4 number form. Default `1`. |
| `quick` | no | A list of extra amounts offered as one-press buttons, e.g. `[250, 500]`. |
| `target` | no | A daily goal, shown as progress. Absent means no goal and no limit. Reaching it changes nothing in the files. |
| `created` | no | `YYYY-MM-DD`. |
| `archived` | no | `true` hides the counter without deleting anything. |

A value that is not a positive number (`step`, `target`, an item of `quick`) is ignored as if absent.
Body text and unknown keys are preserved exactly, as for habit files.

---

## 4. Daily files — `daily/YYYY-MM-DD.md`

The record of one day, and the canonical record of habit completion.

```markdown
# 2026-09-08

## Habits
- [x] Read — 12 pages
- [ ] Exercise

## Tasks
- [x] Write project notes

## Notes
Slept badly, kept it to the minimum version.
```

- Sections are matched by heading text, case-insensitively, at any heading level: `Habits`,
  `Tasks`, `Notes`.
- A missing section means "no data for that section", not "empty".
- Sections may appear in any order, and any other heading or content may appear alongside them and
  **must be preserved untouched**.
- Text after an em dash, hyphen, or colon on a habit line is captured as a free-text **note** on
  that completion. It is preserved verbatim and is not parsed further in format version 1.

### Focus sessions

An optional `Focus` section logs lock-in sessions, one list item per session:

```markdown
## Focus
- 50m — Write chapter 3
- 25m
```

- Writers emit `- <minutes>m`, then ` — <start>` when the start is known, then ` · <label>` when there
  is a label (` — <label>` with no start). `<start>` is local `HH:MM`, 24-hour, zero-padded, taken
  when the session began, e.g. `- 25m — 21:46 · Thesis chapter 3`. `·` is U+00B7.
- Readers must accept `m`, `min`, `mins` and `minutes` in any case, with or without a space
  after the number, and the same note separators as habit lines. After the separator, a note
  that is exactly `H:MM` or `HH:MM` (00:00 to 23:59) is the start; a note beginning with such a time
  and ` · ` is the start and a label; any other note is just a label (`9:00 standup` stays a
  label). Lines with no start remain valid. Any other line in the section
  is preserved and not counted.
- The start is a display-only hint, never used for matching and never an instant (section 6). A session is written once, when it
  ends, to the file for the day it ended, so a past day is never written. The one exception is a session
  that could not be written then (the folder was away, or the app was killed): it is added later to the
  day it ended, unless that day already has a session with the same start and label.

### Counters

An optional `Counters` section holds the day's count for each counter (section 3.1), one list item
per counter:

```markdown
## Counters
- Water: 6 glasses
- Calories: 1450 kcal
- Made: 42
```

- A line is `- <name>: <number>`, optionally followed by a space and the unit. The name matches a
  counter's `name` or one of its `aliases`, case-insensitively, after trimming, exactly as habit
  completions match (section 7).
- `<number>` is one or more ASCII digits, optionally followed by `.` and one or more digits. No sign,
  no exponent, no thousands separator. Text after the number is display only: readers ignore it.
- Writers emit the counter's current `name`, the number with at most three decimals and no
  trailing zeros (`1.5`, not `1.50`; `2`, not `2.0`), then ` <unit>` when the counter has one.
- Writers **must** refuse a counter name that would itself read as a count line, such as
  `Water: 2 litres`.
- A line may also belong to a habit with a target (section 3). Writers **must** likewise refuse, for a
  habit whose progress is a line of its own, a name that would itself read as a count line.
- A count is never below zero. A count of zero is written as `0`; the line stays.
- When two lines match the same counter, the first one counts; the others are preserved and ignored.
  Any other line in the section, including a count for a counter that no longer exists, is
  preserved and ignored.
- Counts belong to the day they were made in. Like every daily section, only today's file is
  written; a new day starts with no line, which reads as zero.

### Habits that tick themselves

When a write to a day's file raises a habit's progress (section 3) from below its `target` to the
target or more, an application may add `- [x] <name>` to the `Habits` section in that same write,
provided the habit is not archived, is scheduled on that date and has **no line at all** for it in
that section.

A line that is already there, ticked or not, was put there or unticked by someone: it **must not** be
changed by this rule, including by a second application sharing the vault. Progress dropping below
the target never unticks. An application adds a session's minutes in the write that logs the
session, to the day the session belongs to; editing or deleting a logged session later does not
change them.

### Files are created lazily

A daily file is created on the first write for that day. **The absence of a file means "no data",
which is not the same as "missed".** A miss is inferred from a habit's schedule plus the absence of
a completion. Implementations must not pre-create empty daily files.

### Days are immutable once past

Implementations should treat a daily file for a past date as read-only by default. This is what
keeps the blast radius of a sync conflict to a single day — almost always today, the one day a user
can reconstruct from memory.

---

## 5. Tasks — `tasks.md`

One flat list. Open and completed tasks live in the **same file**.

```markdown
# Tasks

- [ ] Review finances (due 2026-09-12)
- [x] Write project notes
```

**Completion flips `[ ]` to `[x]` in place.** A conforming implementation must never move a task
line to another file, another section, or another position as a side effect of completing it. A
move that syncs halfway becomes a duplicate or a deletion; an in-place flip cannot.

### Steps

Checkboxes indented under a task are its **steps**: small actions that make it easy to start.

```markdown
- [ ] Write the essay
    - [x] Open the document
    - [ ] Write one sentence
```

- A step belongs to the nearest task above it, until a line that is neither indented nor blank
  ends the task.
- Writers indent new steps like the task's existing steps, or with four spaces if it has none,
  and add them after the task's last step.
- Ticking a task does not tick its steps, and ticking every step does not tick the task.

### Due dates

Readers **must** accept all three of these forms:

| Form | Example |
|---|---|
| Plain | `(due 2026-09-12)` |
| Obsidian Tasks | a calendar emoji followed by `2026-09-12` |
| Dataview inline | `[due:: 2026-09-12]` |

Writers **must** emit exactly one, selected by `task_date_format` in `habits.config.md`
(`plain` by default, or `emoji` for Obsidian Tasks interoperability).

### Tags

A tag is `#` followed by one or more letters, combining marks, digits, `_`, `-` or `/`, at the
start of the task's text or after whitespace, with at least one character that is not a digit, so
`fix #81` is plain text. This is the way Obsidian writes tags.

- Tags are part of the task's text. Readers may show them apart from it. They compare without
  regard to case; the first spelling in a task is the one shown.
- A writer that changes a task's date, completion or place keeps its tags where they are.
- Tags on steps are plain text.

### 5.1 Buckets

Buckets group tasks, like projects. They are optional: a vault with no `tasks/` folder is exactly
a version-1 vault.

- `tasks.md` is the root bucket. Its bucket path is the empty string.
- Every other bucket is a Markdown file under `tasks/`. The bucket `School` is `tasks/School.md`
  and `School/Math` is `tasks/School/Math.md`. Bucket paths use `/` as separator.
- A folder under `tasks/` is a bucket even with no file of the same name. Every ancestor of a
  bucket is a bucket: `tasks/School/Math.md` alone yields `School` and `School/Math`.
- A new bucket file starts as `# <last segment>`.
- Each bucket file uses the task grammar of this section, steps included.
- Readers **must** ignore files under `tasks/` that do not end in `.md`. Sync conflict copies
  under `tasks/` are surfaced and never parsed (section 10).

### 5.2 Linked files

A file with bucket syntax may live outside the vault, for example beside the code of a project.
Which files these are is an application's own setting and no part of this format: a vault reads the
same without them.

---

## 6. Dates

All dates are **local calendar dates** in `YYYY-MM-DD` form. There are no timestamps and no
timezones anywhere in this format.

"Did I do it today?" is a question about the local calendar, not about an instant. Storing local
dates means two devices in different timezones, or with skewed clocks, cannot disagree about which
day a completion belongs to. This eliminates an entire category of sync bug by construction rather
than by careful handling.

A day usually starts at midnight. An application may let its user choose a later hour, so that work
at 01:30 still counts for the date before. That only decides which date is "today" when something
is written: it is a setting of that application, is never stored in the vault, and does not change
the format. A reader needs no knowledge of it. A focus session's start may then be earlier on the
clock than the starts written above it.

Weekday names are the lowercase three-letter English abbreviations `mon tue wed thu fri sat sun`,
regardless of the user's display locale.

A focus session's start (section 4) is a local time-of-day hint like a habit's `time`: it has no date
and no timezone, and is never an instant.
---

## 7. Matching completions to habits

A habit line such as `- [x] Read` is matched to a habit definition by comparing its text to each
habit's `name`, then to each habit's `aliases`. Comparison is case-insensitive and trims
surrounding whitespace.

Matching is attempted twice, in this order:

1. against the entry's **full text**, and only if that fails,
2. against the text with a trailing note stripped off (section 4).

Trying the full text first is what allows a habit whose own name contains a dash or a colon —
`Sit - Stand` — to resolve correctly instead of being read as a habit called `Sit` with the note
`Stand`.

**Names and aliases must be unique across all non-archived habits in a vault.**

### The tradeoff, stated plainly

An opaque identifier on every line would be more robust than name matching. It would also make
every file uglier, and readability is the higher priority for this format. The cost is paid
explicitly instead:

- Renaming a habit should add the old name to `aliases`, so history keeps matching.
- A habit line matching no known habit is an **orphan completion**. An implementation must surface
  orphans to the user and **must never delete, rewrite, or silently reinterpret them.** An orphan
  is data whose meaning was lost, not garbage.

---

## 8. Checkbox grammar

A checkbox line is:

```
<indent><marker> [<status>] <text>
```

- `<marker>` is `-`, `*`, `+`, or `N.` — readers accept all, writers preserve whatever was there.
- `<status>` is a single character. `x` or `X` means done. A space means not done. **Any other
  character** (Obsidian uses `/`, `-`, `>` and others for custom statuses) means not done, and the
  character **must be preserved** when the line is otherwise modified.
- Only checkboxes at indent level zero are habit or task entries. Nested checkboxes are preserved;
  in tasks.md they are that task's steps (section 5), elsewhere they are ignored.
- `<indent>` and the spacing around the brackets are whitespace in the Unicode `White_Space`
  sense. `N` is one or more ASCII digits `0`–`9`, as are the digits of every date in this format.
  "A single character" means one Unicode scalar value.

---

## 9. Preservation guarantees

A conforming writer, applying any single change, must preserve every one of the following exactly:

- Every byte outside the specific line being changed.
- The file's line-ending style (`LF` or `CRLF`), including files with mixed endings.
- The presence or absence of a trailing newline.
- A leading byte-order mark, if present.
- Unrecognised frontmatter keys, and the original formatting of frontmatter.
- Unrecognised headings, sections, and body prose.
- Indentation, list markers, and custom checkbox status characters.

This is verified by a property test asserting that parse → edit → serialise changes only the
intended line. It is the single most important test in the reference implementation.

### Unparseable files

A file that cannot be parsed (truncated by an interrupted sync, or corrupted) must be surfaced to
the user as read-only and **must never be written to**. Partial content is never "repaired" by
overwriting it.

---

## 10. Sync conflict artifacts

Filesystem sync tools create conflict copies. Implementations must recognise them, surface them,
and **never delete them automatically**:

| Tool | Pattern |
|---|---|
| Syncthing | `<name>.sync-conflict-<date>-<time>-<device>.md` |
| Dropbox | `<name> (conflicted copy <user> <date>).md` |
| OneDrive | `<name>-<DEVICE>.md` |
| Nextcloud | `<name> (conflicted copy <date>).md` |

A OneDrive copy looks like a name a user could choose. In `daily/` any `<DEVICE>` is a copy, and
everywhere a default Windows computer name is, such as `tasks-DESKTOP-4F7K2QX.md`. Any other
`<DEVICE>` (1 to 15 letters, digits and hyphens, not digits alone) is a copy only when `<name>.md` is
beside it and the content agrees:

- a habit or counter file: both have the same `name`;
- a task file: both start with the same `# ` heading, and more than half of the copy's tasks are also
  in `<name>.md`. A bucket's file starts with its own name (section 5.1), so a `Work-Home` bucket is
  not a copy of `Work`, whatever tasks they share.

Conflict copies are never parsed as vault content.

---

## 11. Versioning

`habits.config.md` may declare `format_version: 1`. Absence means version 1.

Changes within a major version must be **additive only** — new optional frontmatter keys, new
optional sections. A reader for version 1 must keep working on a vault written by a later version 1
writer. Anything that would break an older reader requires a major version bump and a documented
migration.

---

## 12. Deliberately absent from version 1

Recurring tasks, priorities, reminders, routines, and journal entries. (Quantities were on
this list until counters, sections 3.1 and 4, added them as an optional, additive section, and tags
until section 5 added them as part of a task's text.) Each is a plausible addition; none is needed to
answer "what should I do today, and am I becoming who I said I wanted to be?"
