# Keel

An offline-first habit and task system backed by a folder of plain Markdown files.

No account. No subscription. No cloud backend. No telemetry. If you delete the app, you still have
a readable, hand-editable record of what you did every day.

> **Status: M0.** The file format and its reference parser exist and are tested. There is no user
> interface yet. This is deliberate — see [Why the format came first](#why-the-format-came-first).
>
> "Keel" is a working title.

---

## What it is

A thin, opinionated lens over a folder:

```
Vault/
├── habits/read.md          what you're trying to become
├── daily/2026-09-08.md     what actually happened
├── tasks.md                a flat list, nothing more
└── habits.config.md
```

A daily file is an ordinary Obsidian daily note:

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

Because that is just Markdown with checkboxes, you can tick a habit from Obsidian on your phone
today, with no mobile app and no sync server — put the folder in Syncthing, iCloud Drive, Dropbox
or a Git repo and it works.

## What it is not

Not a project manager, not a note-taking app, not a gamified tracker. It answers one question:

> What small things should I do today, and am I becoming the person I said I wanted to be?

There are no streak counters. A number that resets to zero is precisely the mechanism that turns
one missed day into quitting. You get a completion rate, a 30-day grid, and a single "never miss
twice" nudge that disappears the moment you're back.

## Why the format came first

The files outlive the code. The format is the one decision that is expensive to reverse, so it is
specified, fixtured and tested before a single pixel exists.

- **[spec/FORMAT.md](spec/FORMAT.md)** — the normative format. If the spec and the code disagree,
  the spec is right and the code is a bug.
- **[fixtures/vault](fixtures/vault)** — a hand-written vault the parser is tested against.
- **[packages/core](packages/core)** — the reference implementation.

## Data safety

The governing rule is that a bug which loses data is unacceptable, while a bug that breaks the UI
is merely annoying. Concretely:

- Edits are **line-level splices**, never a re-serialisation of a model. Unknown frontmatter,
  unknown headings, your own prose, indentation, `CRLF` endings and a missing trailing newline all
  survive untouched — verified by a property test over hundreds of generated documents.
- A file that cannot be parsed is surfaced read-only and **never written to**, so a half-synced
  file is never "repaired" by overwriting it.
- A checkbox matching no known habit is an **orphan**, reported and never deleted.
- Sync conflict copies are detected and surfaced, never removed automatically.

## Development

```bash
npm install
npm test
npm run typecheck
```

`@keel/core` is pure: it takes file text in and returns file text out, and touches no filesystem,
network or clock. That is enforced by a test, not by convention. Reading files, re-checking they
have not changed underneath us, and replacing them atomically belong to the filesystem layer.

## Licence

Code is [Apache-2.0](LICENSE). The format specification is released separately into the public
domain under **CC0**, so anyone can implement a reader or writer with no licensing obligation at
all — the real hedge against lock-in.

Influenced by the practical ideas in James Clear's *Atomic Habits*. Not affiliated with or endorsed
by the author or publisher.
