# Keel UI audit

Audited on 0.3.0 (`a1f15d5`), by reading `apps/desktop/src/main.ts` and `apps/desktop/ui/style.css` and
checking the rendered app at 1440×900 and at phone width. Severity: **High** gets in the way of a
task or loses information, **Medium** slows it down or confuses, **Low** is polish.

Prototypes for the fixes are in [`prototypes/`](prototypes/index.html).

## 1. Layout and hierarchy ("too plain", "poor layout")

| # | Finding | Where | Severity |
|---|---|---|---|
| L1 | **The Now card disappears on wide screens.** `.now` paints `var(--surface)` inside a column card that also paints `var(--surface)`, so the one "do this next" decision has no edge and no weight. It also sits inside the Tasks column, so the most important element on screen is nested in the middle of a card. | style.css:250, 319-326; main.ts:402 | High |
| L2 | **Three equal columns, each forced to full height.** `min-height: calc(100vh - 11rem)` stretches Habits and Stats into tall empty boxes as big as the task list. Every panel has the same weight, so nothing reads as primary. | style.css:310, 324 | High |
| L3 | **Inverted type hierarchy.** Panel titles (`h2`) are 0.78rem, uppercase and muted: the smallest, palest text on screen, smaller than the task names under them. | style.css:116-123 | Medium |
| L4 | **Settings is a `<details>` at the very bottom** of a page whose columns are at least one viewport tall, so reaching it means scrolling past empty card space. There is no header entry point. | main.ts:418, 766; style.css:202 | Medium |
| L5 | **Focus mode hides the whole app behind one fold** ("Everything else") drawn at 55% opacity, which looks disabled rather than tucked away. | main.ts:414; style.css:264 | Low |
| L6 | **Heatmap cells about 6px wide.** 30 columns inside a one-third-width card. Unreadable without hovering each cell. | style.css:241 | Medium |
| L7 | **Ad hoc spacing.** Around 15 distinct rem values (0.1, 0.15, 0.2, 0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.6, 0.75 …) with no scale, so rhythm is uneven between panels. | style.css throughout | Low |
| L8 | **One accent for everything.** `--accent` is the primary button, the "Today" due label, the nudge text, links, chart bars and done cells. When everything is accented, nothing is. | style.css:150, 161, 175, 177, 239, 243 | Medium |
| L9 | **Busy task rows.** Every row carries a Steps button, a full "Move to…" select and an ✎ glyph, all visible at once, on every task. The text column shrinks and the list looks like a form. | main.ts:591-596 | Medium |
| L10 | **Glyph icons.** ✎ and × are text characters in the system font, so their size and weight don't match each other or the text. | main.ts:595, 650 | Low |
| L11 | **The health banner is a wall of file names** with no severity and one "Open folder" link for all of them. | main.ts:497-514 | Low |

## 2. Notifications ("bad toast system")

There is one channel: a module-level `notice` string, rendered as `<p class="notice" role="alert">`
before the board on the next full re-render (main.ts:108, 174).

| # | Finding | Severity |
|---|---|---|
| N1 | **Off screen when it matters.** It renders at the top of the page; the user is usually lower down (a task deep in a bucket, a step), so the message appears where they aren't looking. | High |
| N2 | **Layout shift.** Inserting it pushes the whole board down by its height, under the cursor. | Medium |
| N3 | **Success looks like failure.** "Locked in for 25m. Logged." uses the same red left border (`--warn`) as real errors. | Medium |
| N4 | **Disappears on the next unrelated click.** `act()` clears `notice` before every command, so ticking any box wipes an error the user hasn't read yet. It can't be dismissed on purpose either. | Medium |
| N5 | **Re-announced on every re-render.** The element is rebuilt with `role="alert"` on each `show()`, including the 60-second refresh and every window focus, so screen readers repeat it. | Medium |
| N6 | **No undo anywhere.** Move, rename, tick and (soon, #22) delete are all instant with no way back but editing the file. | High |
| N7 | **Raw errors.** Rust messages are shown verbatim via `String(error)`; some are written for people, but IO errors reach the screen as OS text. | Low |

**Proposed system** (built in `prototypes/kit.js`, `toast()`):
- One stack, bottom right. On narrow windows it spans the bottom.
- **Success and info** leave after 5 s, with a drain bar; hover or keyboard focus pauses it. Anything that changed data offers **Undo**.
- **Errors** stay until closed, use `role="alert"`, and can carry one action (for example "Open folder").
- At most 4 toasts at once; the oldest goes.
- Toasts are announced once, when created. They are never rebuilt on re-render.
- **Validation is not a toast.** It stays inline next to the field (`aria-invalid` plus a message), as in the lock-in minutes field.

## 3. Dropdowns ("bad dropdowns")

Native `<select>` is used in five places: bucket pick, Move to…, default due, theme, and (from #19) the lock-in target.

| # | Finding | Where | Severity |
|---|---|---|---|
| D1 | **Three different looks.** `.move`/`.bucket-pick` have a 0.25rem radius and a 9rem cap; settings selects have 8px. The Move select has no padding rule at all. | style.css:278, 340 | Low |
| D2 | **The open list is drawn by the OS** (WebView2 / Chromium), not by Keel. It ignores the theme tokens, so a Sunset or Midnight theme pops a plain white list. | all selects | Medium |
| D3 | **Buckets lose their tree.** Nesting is faked as `School › Math` strings, so a deep bucket is a long, truncated string in a 9rem box. | main.ts:436, 615 | Medium |
| D4 | **Move fires on change, with no undo.** On Windows an arrow key on a focused, closed "Move to…" select changes its value, so one stray key moves the task, and it vanishes into a collapsed bucket. | main.ts:618 | High |
| D5 | **The root bucket has two names**: "No bucket" in the add form and "Tasks" in Move to…. | main.ts:716, 615 | Low |
| D6 | **A disabled placeholder option** ("Move to…") as the select's value means keyboard users land on an option they can't pick. | main.ts:619 | Low |
| D7 | **Ten themes with no preview** of what each looks like. | main.ts:804 | Low |

**Proposed control** (`listbox()` in `prototypes/kit.js`): a button with `role="combobox"` that opens a
themed popup `role="listbox"`.
- Type-to-filter for long lists, groups (Tasks / Habits / Other), a real indented bucket tree, and swatches for themes.
- Arrows, Home/End, Enter, Esc and typeahead work. It flips upward near the bottom of the window and closes on outside click or resize.
- Move becomes an icon that opens this list, and it confirms through an Undo toast instead of acting silently.

## 4. Flows

| # | Finding | Severity | Tracked |
|---|---|---|---|
| F1 | Inline task edit has no visible Save/Cancel; Enter, blur and Escape are invisible rules, and blur saves even after Escape. | High | #18 |
| F2 | Lock-in is fixed to 25/50/90 and to the suggested item. | High | #17, #19 |
| F3 | Stopping always logs; logged sessions can't be corrected. | Medium | #21 |
| F4 | No delete for tasks, steps or habits; only buckets have a confirm pattern. | High | #22 |
| F5 | Opening the habit form replaces Today's habit list in the same column, so you lose sight of the day while editing. | Low | (this issue) |
| F6 | Habit "When" is write-once into the file body and never shown again. | Medium | #20 |

## 5. Direction

All three prototypes share one token set and one component kit. The choice between them is layout only:

- **A Ledger**: a document. Lowest risk to port, because it keeps today's single-screen model.
- **B Bento**: tiles of different weight. It fixes L1 and L2 most visibly.
- **C Rail**: a sidebar with one view at a time, and lock-in docked at the bottom. It is the biggest change: it splits the single screen into views, and Today becomes an agenda by habit time (#20).

Recommendation: **A or B for the layout, and the shared kit (tokens, toasts, listbox, inline confirm,
launcher) regardless.** The kit fixes every High finding on its own. C reverses the "one screen for
habits, tasks and stats" decision from #4, so it should only win if that decision is being revisited.

Tokens (prototypes/base.css):
- Warm monochrome: canvas `#F7F6F3`, surface `#FFF`, text `#2F3437`, muted `#787774`, hairline `#EAEAEA`, near-black `#111` for primary actions.
- Four muted pastels kept for meaning only: red overdue/error, blue today/info, yellow nudge, green success.
- Matching dark set.
- 4px spacing scale. Radius 6/8/12.
- System fonts only, since the app is offline: Segoe UI Variable for UI, Sitka for the date and the identity line, Cascadia Mono for times and minutes.

Porting note: the existing 10 themes map onto the new tokens by adding `--surface-2`, `--hover`,
`--line-strong`, `--ink` and the four pastel pairs to each theme block in style.css.
