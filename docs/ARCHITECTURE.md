# Architecture

The decisions here are the ones that are expensive to reverse. Everything else is an
implementation detail and should be changed freely.

## The shape

```
packages/core/     Pure TypeScript. Parse, model, compute, produce edited text. Zero I/O.
packages/fs/       (M1) The filesystem port: atomic write, watch, conflict scan.
apps/desktop/      (M1) Tauri 2 shell + UI. Thin.
```

`core` takes file text in and returns file text out. It never opens a file, never reaches the
network, and never reads a clock it was not handed. This is enforced by
`packages/core/test/purity.test.ts`, because it is easy to violate by accident and invisible in
review once violated.

Two things follow from that constraint, and they are the reason for it:

1. The entire format layer is testable exhaustively without a disk — which is what makes the
   property tests in `preservation.test.ts` possible at all.
2. The shell is replaceable. Moving from Tauri to Electron, or adding a phone client later, means
   reimplementing `fs`, not rewriting the product.

## Decisions worth defending

### Markdown is canonical; there is no database

Not even SQLite. Ten years of daily notes is roughly 3,650 files and about a megabyte; a full parse
is well under a second. An in-memory index rebuilt at startup is simpler, always correct, and
*structurally incapable* of drifting from the files. The "cache must be rebuildable" problem
disappears when there is no cache. Revisit only if profiling on a real vault says otherwise.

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

Rules 2, 3 and 5 belong to `packages/fs` and land in M1–M2. Rules 1, 5 and 6 are already in `core`.

Two devices editing the same day still produce a conflict copy. That is inherent to filesystem sync
and no client-side design removes it. The goal is that it is always recoverable and visible, never
silent.

### No streak counter

A product decision encoded as an architectural one, because it is cheap to honour now and very hard
to walk back once the UI has trained you to chase a number. `shouldNudge()` fires only when the
previous scheduled day was missed and today is not yet done, and it disappears on completion — so
it can never accumulate into a running tally of failure.

## Roadmap

- **M0 — Format first.** Spec, fixtures, parser, round-trip tests. No UI. ✅
- **M1 — Read-only Today.** Tauri shell, vault picker, file watcher. Cannot write, so cannot lose.
- **M2 — Writes.** Tick/untick with the full discipline above, verified against a *sync-backed*
  folder, not just a local one.
- **M3 — Habits and tasks CRUD.**
- **M4 — History.** 30-day grid, completion rate, never-miss-twice.
- **M5 — Hardening.** Conflict view and merge, quarantine UI, trash, snapshots, keyboard shortcuts.
- **M6 — Public release.**
- **Later — Phone.** Only after the format has survived months of real use. Android first; iOS is a
  genuinely harder problem and should be a separate decision, not an assumption.

## Still open

1. Whether the app offers to auto-commit when the vault is a Git repo (lean: offer, off by default).
2. Frequency beyond `daily` and a weekday list — "3× per week" is a different UI, probably M4+.
3. The product name.
