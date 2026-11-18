// Keel's screen. All logic lives in Rust; this file renders what the `screen` command returns and
// sends the user's intent back. Every command answers with a fresh screen.
import "./theme.js";

type IsoDate = string;

interface HabitToday {
  slug: string;
  name: string;
  identity: string | null;
  minimum: string | null;
  time: string | null;
  done: boolean;
  nudge: boolean;
}

interface Task {
  text: string;
  raw_text: string;
  done: boolean;
  due: IsoDate | null;
  bucket: string;
  line_index: number;
  steps: { text: string; done: boolean; line_index: number }[];
}

interface Prefs {
  distractions: string;
  idle_minutes: number;
  pause_minutes: number;
  drift_seconds: number;
  pause_on_drift: boolean;
  clock_size: number;
  timer_mode: "up" | "down";
  default_length: number;
  daily_goal_hours: number;
  auto_steps: boolean;
  model: string;
  ollama_url: string;
  default_due: "none" | "today";
  theme: string;
}

/** The themes style.css defines, as Rust's `THEMES` lists them. */
const THEMES: [string, string][] = [
  ["system", "System (follows Windows light or dark)"],
  ["keel-light", "Keel light"],
  ["keel-dark", "Keel dark"],
  ["paper", "Paper"],
  ["midnight", "Midnight (dark)"],
  ["forest", "Forest"],
  ["ocean", "Ocean"],
  ["sunset", "Sunset"],
  ["high-contrast", "High contrast"],
  ["mono", "Mono"],
];

interface TodayView {
  date: IsoDate;
  habits: HabitToday[];
  tasks: Task[];
  orphans: { date: IsoDate; text: string }[];
  buckets: string[];
  focus_minutes: number;
  focus_log: { minutes: number; label: string | null; line_index: number }[];
  duplicate_names: string[];
}

type Screen =
  | { screen: "setup"; suggested: string }
  | { screen: "missing"; vault: string; reason: string }
  | {
      screen: "today";
      vault: string;
      today: TodayView;
      conflicts: string[];
      unreadable: string[];
      read_only: boolean;
      autostart: boolean;
      focus: Focus | null;
      prefs: Omit<Prefs, "distractions"> & { distractions: string[] };
      drift_available: boolean;
    };

type Nudge = { kind: "idle"; minutes: number } | { kind: "paused" } | { kind: "drift"; app: string };

interface Focus {
  label: string | null;
  planned_minutes: number | null;
  elapsed_ms: number;
  remaining_ms: number;
  paused: boolean;
  /** Stopped by Keel while a distraction is in front, not by the user. */
  drift_paused: boolean;
  nudge: Nudge | null;
  drifts: number;
}

interface HabitItem {
  slug: string;
  name: string;
  identity: string | null;
  minimum: string | null;
  time: string | null;
  days: string[] | null;
  archived: boolean;
}

const WEEKDAYS: [string, string][] = [
  ["mon", "Mon"], ["tue", "Tue"], ["wed", "Wed"], ["thu", "Thu"], ["fri", "Fri"], ["sat", "Sat"], ["sun", "Sun"],
];

const app = document.getElementById("app")!;
let current: Screen | null = null;
let notice = "";
/** What the Habits panel shows: today's habits, the full list, or a habit form. */
let habitPanel: "today" | "list" | "form" = "today";
/** The open habit form, kept across re-renders so a tick elsewhere never wipes what was typed. */
let formNode: HTMLElement | null = null;
/** Slug of the archived habit whose delete confirmation is showing. */
let deletingHabit: string | null = null;
let formFrom: "today" | "list" = "today";
/** The last stats answer, or why it failed; `null` until the first one arrives. */
let statsData: Stats | string | null = null;
let habitList: HabitItem[] = [];

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

/** Run a command that returns a screen; on failure show why, then the latest state. */
async function act(cmd: string, args?: Record<string, unknown>): Promise<void> {
  try {
    notice = "";
    show(await invoke<Screen>(cmd, args));
  } catch (error) {
    notice = String(error);
    try {
      show(await invoke<Screen>("screen"));
    } catch {
      if (current) show(current);
      else app.replaceChildren(el("p", { class: "notice", role: "alert" }, notice));
    }
  }
}

/** Keys of submits in flight, so a double click or double Enter sends once. */
const inFlight = new Set<string>();
async function once(key: string, run: () => Promise<void>): Promise<void> {
  if (inFlight.has(key)) return;
  inFlight.add(key);
  try {
    await run();
  } finally {
    inFlight.delete(key);
  }
}

type Child = Node | string | null | false | undefined;

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Partial<HTMLElementTagNameMap[K]> & { class?: string } = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  const { class: className, ...rest } = props;
  if (className) node.className = className;
  Object.assign(node, rest);
  for (const child of children) if (child) node.append(child);
  return node;
}

function parseDate(iso: IsoDate): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y!, m! - 1, d!);
}

const longDay = new Intl.DateTimeFormat(undefined, { weekday: "long" });
const longDate = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "long", year: "numeric" });
const shortDate = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });

function dueLabel(due: IsoDate, today: IsoDate): { text: string; tone: string } {
  if (due < today) return { text: `Overdue · ${shortDate.format(parseDate(due))}`, tone: "overdue" };
  if (due === today) return { text: "Today", tone: "today" };
  return { text: shortDate.format(parseDate(due)), tone: "later" };
}

function show(screen: Screen): void {
  // Anchor the countdown to when Rust answered, never to a re-render of an older answer.
  if (screen !== current && screen.screen === "today" && screen.focus) endsAt = Date.now() + screen.focus.remaining_ms;
  if (screen.screen === "today") setClockSize(screen.prefs.clock_size);
  // A fresh answer from Rust may change the numbers; fetch them after this paint, never before it.
  if (screen !== current && screen.screen === "today") loadStats();
  current = screen;
  const body =
    screen.screen === "setup" ? setupView(screen.suggested)
    : screen.screen === "missing" ? missingView(screen.vault, screen.reason)
    : todayView(screen);
  app.replaceChildren(...(notice ? [el("p", { class: "notice", role: "alert" }, notice)] : []), body);
}

type WelcomeStep = "intro" | "folder" | "signin" | "habits";
const WELCOME_STEPS: WelcomeStep[] = ["intro", "folder", "signin", "habits"];

/** The first-run walk-through. Kept outside the view so a re-render never sends it back to step one. */
let welcome: {
  step: WelcomeStep;
  folder: string;
  autostart: boolean;
  picked: Set<string>;
  /** The Today screen `use_vault` answered with, shown once the habit step is done. */
  landed: Screen | null;
} | null = null;

function goWelcome(step: WelcomeStep): void {
  welcome!.step = step;
  notice = "";
  show(current!);
  app.querySelector<HTMLElement>(".setup h1")?.focus();
}

function setupView(suggested: string): HTMLElement {
  welcome ??= { step: "intro", folder: suggested, autostart: true, picked: new Set(), landed: null };
  const w = welcome;
  const back = (to: WelcomeStep) => el("button", { onclick: () => goWelcome(to) }, "Back");
  const step = (title: string, ...body: Child[]) =>
    el(
      "main",
      { class: "setup" },
      el(
        "section",
        { class: "card" },
        el("p", { class: "meta" }, `Step ${WELCOME_STEPS.indexOf(w.step) + 1} of ${WELCOME_STEPS.length}`),
        el("h1", { tabIndex: -1 }, title),
        ...body,
      ),
    );

  if (w.step === "intro") {
    return step(
      "Welcome to Keel",
      el("p", { class: "lead" }, "Habits, tasks and lock-in focus time, on one screen."),
      el(
        "ul",
        { class: "points" },
        el("li", {}, "Everything is kept as plain Markdown files in a folder you own."),
        el("li", {}, "No account to make."),
        el("li", {}, "Nothing about you or your files is sent anywhere."),
      ),
      el("div", { class: "row" }, el("button", { class: "primary", onclick: () => goWelcome("folder") }, "Get started")),
    );
  }

  if (w.step === "folder") {
    const path = el("code", { class: "path" }, w.folder);
    return step(
      "Pick a folder",
      el("p", {}, "Keel keeps your files here. Pick one that syncs, like OneDrive, and your other PCs see the same habits and tasks, with no server in between."),
      el("div", { class: "field" }, el("span", { class: "label" }, "Folder"), path),
      el("div", { class: "row" }, el("button", {
        onclick: async () => {
          const picked = await invoke<string | null>("pick_folder");
          if (picked) path.textContent = w.folder = picked;
        },
      }, "Choose another folder…")),
      el("p", { class: "muted" }, "Already use Keel on another PC? Pick the same synced folder and your habits come with it."),
      el("div", { class: "row" }, back("intro"), el("button", { class: "primary", onclick: () => goWelcome("signin") }, "Next")),
    );
  }

  if (w.step === "signin") {
    const box = el("input", { type: "checkbox", id: "autostart", checked: w.autostart, onchange: () => (w.autostart = box.checked) });
    return step(
      "Open at sign-in",
      el("p", {}, "Keel can open when you sign in to Windows, so today's habits and tasks are the first thing you see. Closing the window keeps it in the tray."),
      el("label", { class: "check" }, box, " Open Keel when I sign in"),
      el("div", { class: "row" }, back("folder"), el("button", { class: "primary", onclick: openVault }, "Use this folder")),
    );
  }

  const add = el("button", { class: "primary", disabled: w.picked.size === 0, onclick: () => addHabits(false) }, "Add and open Today");
  const pick = (t: (typeof TEMPLATES)[number]) =>
    el(
      "li",
      { class: "item" },
      el(
        "label",
        {},
        el("input", {
          type: "checkbox",
          checked: w.picked.has(t.name),
          onchange: (e: Event) => {
            if ((e.target as HTMLInputElement).checked) w.picked.add(t.name);
            else w.picked.delete(t.name);
            add.disabled = w.picked.size === 0;
          },
        }),
        el("span", { class: "text" }, el("span", { class: "name" }, t.name), el("span", { class: "meta" }, `${t.minimum} · ${t.cue}`)),
      ),
    );
  return step(
    "First habits",
    el("p", {}, "Optional. Tick one or two to start with; each begins as the smallest version that still counts. You can change them any time."),
    el("ul", { class: "list" }, ...TEMPLATES.map(pick)),
    el(
      "div",
      { class: "row" },
      back("signin"),
      add,
      el("button", { onclick: () => addHabits(true) }, "Skip"),
    ),
  );
}

/** Make the chosen folder the vault; one that already has habits is a vault from another PC, so it opens as it is. */
async function openVault(): Promise<void> {
  const w = welcome!;
  try {
    const landed = await invoke<Screen>("use_vault", { path: w.folder, autostart: w.autostart });
    const fresh = landed.screen === "today" && !landed.read_only && (await invoke<HabitItem[]>("habits")).length === 0;
    if (!fresh) {
      welcome = null;
      return show(landed);
    }
    w.landed = landed;
    goWelcome("habits");
  } catch (error) {
    notice = String(error);
    show(current!);
  }
}

/** Create the ticked templates as normal habit files, then land on Today. */
async function addHabits(skip: boolean): Promise<void> {
  const w = welcome!;
  let screen = w.landed!;
  app.querySelectorAll("button").forEach((b) => (b.disabled = true)); // a second click would try to create them twice
  try {
    for (const t of skip ? [] : TEMPLATES.filter((t) => w.picked.has(t.name))) {
      screen = await invoke<Screen>("save_habit", { slug: null, name: t.name, identity: t.identity, minimum: t.minimum, cue: t.cue, days: null, time: null });
    }
  } catch (error) {
    notice = String(error);
  }
  welcome = null;
  show(screen);
}

function missingView(vault: string, reason: string): HTMLElement {
  return el(
    "main",
    { class: "setup" },
    el("h1", {}, "Can't find your Keel folder"),
    el("p", {}, "If it lives in OneDrive or another synced folder, sync may still be starting. Nothing has been changed."),
    el("code", { class: "path" }, vault),
    el("p", { class: "muted" }, reason),
    el(
      "div",
      { class: "row" },
      el("button", { class: "primary", onclick: () => act("screen") }, "Try again"),
      el("button", { onclick: () => chooseFolder(true) }, "Choose another folder…"),
    ),
  );
}

async function chooseFolder(autostart: boolean): Promise<void> {
  const picked = await invoke<string | null>("pick_folder");
  if (picked) await act("use_vault", { path: picked, autostart });
}

function todayView(s: Extract<Screen, { screen: "today" }>): HTMLElement {
  const { today } = s;
  const day = parseDate(today.date);
  const open = today.tasks.filter((t) => !t.done);
  const done = today.tasks.filter((t) => t.done);
  const writable = !s.read_only;

  const header = el(
    "header",
    {},
    el("div", {}, el("h1", {}, longDay.format(day)), el("p", { class: "muted" }, longDate.format(day))),
  );
  const habits =
    habitPanel === "form" ? el("section", { class: "panel", ariaLabel: "Habits" }, formNode)
    : habitPanel === "list" ? habitsView(writable)
    : el(
        "section",
        { class: "panel", ariaLabel: "Habits" },
        el(
          "div",
          { class: "panel-head" },
          el("h2", {}, "Habits"),
          el("div", { class: "row tight" },
            writable && el("button", { onclick: () => openForm(null) }, "New"),
            el("button", { onclick: () => openHabits() }, "All habits"),
          ),
        ),
        today.habits.length === 0
          ? el(
              "p",
              { class: "muted empty" },
              "Nothing scheduled today. ",
              writable && el("button", { class: "link", onclick: () => openForm(null) }, "Add a habit"),
            )
          : el("ul", { class: "list" }, ...today.habits.map((h) => habitRow(h, today.date, writable))),
      );
  const tasks =
    el(
      "section",
      { ariaLabel: "Tasks" },
      el("div", { class: "panel-head" }, el("h2", {}, "Tasks"), writable && newBucketButton()),
      writable && addTaskForm(),
      open.length === 0
        ? el("p", { class: "muted empty" }, "Nothing open.")
        : open.some((t) => t.bucket === "") && el("ul", { class: "list" }, ...open.filter((t) => t.bucket === "").map((t) => taskRow(t, today.date, writable))),
      ...today.buckets.filter((b) => !b.includes("/")).map((b) => bucketNode(b, open, today, writable)),
      done.length > 0 &&
        el(
          "details",
          { class: "done", ...keepOpen("done") },
          el("summary", {}, `Done (${done.length})`),
          el("ul", { class: "list" }, ...done.map((t) => taskRow(t, today.date, writable))),
        ),
    );
  // Wide: Habits | Now + Tasks | Stats. Narrow: the same three, stacked in that order.
  const panels = (now: HTMLElement | null) =>
    el("div", { class: "panels" }, habits, el("div", { class: "panel" }, now, tasks), statsView(statsData));

  // Popped out: the big clock lives in its own window, so nothing here is folded away.
  if (s.focus && poppedOut) {
    return el("main", { class: "board" }, header, healthBanner(s), panels(focusStrip(s.focus, writable)), settings(s));
  }
  // Focus Mode: only the active task and its clock; everything else waits, folded away.
  if (s.focus) {
    return el(
      "main",
      { class: "board focus-mode" },
      focusPanel(s.focus, writable),
      el("details", { class: "rest", ...keepOpen("rest") }, el("summary", {}, "Everything else"), panels(null)),
    );
  }
  openFolds.delete("rest"); // each lock-in starts folded again
  return el("main", { class: "board" }, header, healthBanner(s), panels(nowCard(s)), settings(s));
}

/** Every render builds new <details>, closed; these props keep each one as the user left it. */
const openFolds = new Set<string>();
function keepOpen(key: string): Partial<HTMLDetailsElement> {
  return {
    open: openFolds.has(key),
    ontoggle: (e: Event) => {
      if ((e.target as HTMLDetailsElement).open) openFolds.add(key);
      else openFolds.delete(key);
    },
  };
}

/** The bucket picked in the add form; a module variable so it survives re-renders. */
let addBucket = "";

const bucketLabel = (path: string) => path.replaceAll("/", " › ");

/** "New bucket" button that turns into an inline name field. */
function newBucketButton(): HTMLElement {
  const button = el("button", { onclick: () => {
    const input = el("input", { type: "text", placeholder: "School/Math", ariaLabel: "New bucket name" });
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") void once("create_bucket", () => act("create_bucket", { path: input.value }));
      if (e.key === "Escape") show(current!);
    });
    button.replaceWith(input);
    input.focus();
  } }, "New bucket");
  return button;
}

/** One bucket: its open tasks, then the buckets inside it. Rename and Delete sit in the summary. */
function bucketNode(path: string, open: Task[], today: TodayView, writable: boolean): HTMLElement {
  const name = path.slice(path.lastIndexOf("/") + 1);
  const parent = path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "";
  const count = open.filter((t) => t.bucket === path || t.bucket.startsWith(`${path}/`)).length;
  const own = open.filter((t) => t.bucket === path);
  const kids = today.buckets.filter((b) => b.startsWith(`${path}/`) && !b.slice(path.length + 1).includes("/"));
  const label = el("span", { class: "bucket-name" }, `${name} (${count})`);
  const tools = el("span", { class: "bucket-tools" });
  const stop = (fn: () => void) => (e: Event) => { e.preventDefault(); e.stopPropagation(); fn(); };
  if (writable) {
    const rename = () => {
      const input = el("input", { type: "text", value: path, ariaLabel: `Rename ${name}` });
      input.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); });
      input.addEventListener("keydown", (e) => {
        e.stopPropagation(); // keep Space from toggling the <details>
        if (e.key === "Enter") void once(`rename_bucket:${path}`, () => act("rename_bucket", { from: path, to: input.value }));
        if (e.key === "Escape") show(current!);
      });
      label.replaceWith(input);
      tools.hidden = true;
      input.focus();
    };
    const remove = () => {
      const sure = el("span", { class: "bucket-confirm", role: "alert" },
        `Delete ${name}? Its tasks move up to ${parent ? parent.slice(parent.lastIndexOf("/") + 1) : "Tasks"}. `,
        el("button", { onclick: stop(() => act("delete_bucket", { path })) }, "Delete"),
        el("button", { onclick: stop(() => show(current!)) }, "Keep"),
      );
      tools.replaceWith(sure);
    };
    tools.append(
      el("button", { class: "link", onclick: stop(rename) }, "Rename"),
      el("button", { class: "link", onclick: stop(remove) }, "Delete"),
    );
  }
  return el(
    "details",
    { class: "bucket", ...keepOpen(`bucket:${path}`) },
    el("summary", {}, label, tools),
    own.length > 0 && el("ul", { class: "list" }, ...own.map((t) => taskRow(t, today.date, writable))),
    ...kids.map((b) => bucketNode(b, open, today, writable)),
  );
}

function healthBanner(s: Extract<Screen, { screen: "today" }>): HTMLElement | null {
  const lines: string[] = [];
  if (s.read_only) lines.push("This vault was written by a newer Keel. This version only reads it.");
  if (s.conflicts.length) lines.push(`Sync conflict copies to review: ${s.conflicts.join(", ")}`);
  if (s.unreadable.length) lines.push(`Damaged files Keel will not touch: ${s.unreadable.join(", ")}`);
  if (s.today.duplicate_names.length) lines.push(`Habit names used twice: ${s.today.duplicate_names.join(", ")}`);
  if (s.today.orphans.length) {
    const names = s.today.orphans.map((o) => `${o.text} (${shortDate.format(parseDate(o.date))})`);
    lines.push(`Ticked lines that match no habit: ${names.join(", ")}`);
  }
  if (lines.length === 0) return null;
  return el(
    "aside",
    { class: "health", role: "status" },
    el("ul", {}, ...lines.map((l) => el("li", {}, l))),
    el("button", { class: "link", onclick: () => invoke("open_vault") }, "Open folder"),
  );
}

function habitRow(h: HabitToday, date: IsoDate, writable: boolean): HTMLElement {
  const box = el("input", {
    type: "checkbox",
    checked: h.done,
    disabled: !writable,
    onchange: () => act("set_habit", { date, name: h.name, done: box.checked }),
  });
  const meta = h.minimum ? `Minimum: ${h.minimum}` : "";
  return el(
    "li",
    { class: h.done ? "item done" : "item" },
    el(
      "label",
      {},
      box,
      el(
        "span",
        { class: "text" },
        h.time && el("span", { class: "time" }, h.time),
        el("span", { class: "name" }, h.name),
        meta && el("span", { class: "meta" }, meta),
        h.identity && el("span", { class: "meta identity" }, h.identity),
        h.nudge && el("span", { class: "nudge" }, "Missed last time. Don't miss twice: the minimum counts."),
      ),
    ),
  );
}

/** Step-less tasks the user opened to add steps to, and steps the model suggested that the user
 *  has not accepted yet. Keyed by task text, which survives a re-render. */
const openSteps = new Set<string>();
const drafts = new Map<string, { loading: boolean; steps: string[]; error: string | null }>();

/** Ask the local model for first steps. Non-blocking: the screen stays usable while it thinks. */
function suggestSteps(t: Pick<Task, "raw_text" | "text">): void {
  openSteps.add(t.raw_text);
  drafts.set(t.raw_text, { loading: true, steps: [], error: null });
  show(current!);
  invoke<string[]>("suggest_steps", { task: t.text })
    .then((steps) => drafts.set(t.raw_text, { loading: false, steps, error: null }))
    .catch((e) => drafts.set(t.raw_text, { loading: false, steps: [], error: String(e) }))
    .finally(() => show(current!));
}

function taskRow(t: Task, today: IsoDate, writable: boolean): HTMLElement {
  const target = { line: t.line_index, rawText: t.raw_text, bucket: t.bucket };
  const box = el("input", {
    type: "checkbox",
    checked: t.done,
    disabled: !writable,
    onchange: () => act("set_task", { ...target, done: box.checked }),
  });
  const due = t.due ? dueLabel(t.due, today) : null;
  const done = t.steps.filter((s) => s.done).length;
  // Steps always show inline; only a task with none yet needs a button to start adding them.
  const adding = openSteps.has(t.raw_text);
  const showSteps = t.steps.length > 0 || adding || drafts.has(t.raw_text);
  const toggle = () => {
    if (adding) openSteps.delete(t.raw_text);
    else openSteps.add(t.raw_text);
    show(current!);
  };
  const line = el(
    "div",
    { class: "task-line" },
    el(
      "label",
      {},
      box,
      el(
        "span",
        { class: "text" },
        el("span", { class: "name" }, t.text),
        due && el("span", { class: `due ${due.tone}` }, due.text),
        t.done && t.bucket && el("span", { class: "meta" }, bucketLabel(t.bucket)),
      ),
    ),
    t.steps.length > 0
      ? el("span", { class: "steps-count" }, `${done}/${t.steps.length} steps`)
      : writable && el("button", { class: "steps-toggle", ariaExpanded: String(showSteps), onclick: toggle }, "Steps"),
    writable && moveSelect(t, target),
    writable && el("button", { class: "icon", ariaLabel: `Edit "${t.text}"`, title: "Edit", onclick: () => edit() }, "✎"),
    writable && el("button", { class: "icon", ariaLabel: `Delete "${t.text}"`, title: "Delete", onclick: () => confirmDelete() }, "×"),
  );
  const row = el("li", { class: t.done ? "item task done" : "item task" }, line, showSteps && stepsBlock(t, writable));
  function edit(): void {
    const input = el("input", { type: "text", value: t.raw_text, ariaLabel: "Task text", class: "grow" });
    let finished = false;
    const finish = (save: boolean) => {
      if (finished) return;
      finished = true;
      if (save && input.value.trim() && input.value !== t.raw_text) void act("rename_task", { ...target, text: input.value });
      else show(current!);
    };
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") finish(true);
      if (e.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
    line.replaceChildren(input);
    input.focus();
  }
  function confirmDelete(): void {
    line.replaceChildren(
      el("span", { class: "bucket-confirm", role: "alert" },
        `Delete this task${t.steps.length ? " and its steps" : ""}? `,
        el("button", { onclick: () => act("delete_task", target) }, "Delete"),
        el("button", { onclick: () => show(current!) }, "Keep"),
      ),
    );
  }
  return row;
}

/** "Move to…" menu: Tasks plus every other bucket. Absent when the vault has no buckets. */
function moveSelect(t: Task, target: { line: number; rawText: string; bucket: string }): HTMLElement | null {
  const buckets = current?.screen === "today" ? current.today.buckets : [];
  if (buckets.length === 0) return null;
  const dests: [string, string][] = [["", "Tasks"], ...buckets.map((b): [string, string] => [b, bucketLabel(b)])];
  const select = el(
    "select",
    { class: "move", ariaLabel: `Move "${t.text}"`, onchange: () => act("move_task", { ...target, to: select.value || null }) },
    el("option", { value: "__", textContent: "Move to…", selected: true, disabled: true }),
    ...dests.filter(([b]) => b !== t.bucket).map(([b, l]) => el("option", { value: b, textContent: l })),
  );
  return select;
}

/** A task's steps, inline: tick the real ones, and review suggested ones before they are saved.
 *  Suggestions are editable and removable, and you can always add your own. */
function stepsBlock(t: Task, writable: boolean): HTMLElement {
  const target = { line: t.line_index, rawText: t.raw_text, bucket: t.bucket };
  const draft = drafts.get(t.raw_text);
  const saved = t.steps.map((s) => {
    const box = el("input", {
      type: "checkbox",
      checked: s.done,
      disabled: !writable,
      onchange: () => act("set_step", { ...target, step: s.text, done: box.checked }),
    });
    return el(
      "li",
      { class: s.done ? "step done" : "step" },
      el("label", {}, box, " ", s.text),
      writable && el("button", { class: "icon", ariaLabel: `Delete step "${s.text}"`, title: "Delete step", onclick: () => act("delete_step", { ...target, step: s.text }) }, "×"),
    );
  });
  const suggestions = (draft?.steps ?? []).map((text, i) =>
    el(
      "li",
      { class: "step draft" },
      el("input", {
        type: "text",
        value: text,
        ariaLabel: `Suggested step ${i + 1}`,
        class: "grow",
        oninput: (e: Event) => { draft!.steps[i] = (e.target as HTMLInputElement).value; },
      }),
      el("button", { class: "icon", ariaLabel: "Remove this step", onclick: () => { draft!.steps.splice(i, 1); show(current!); } }, "×"),
    ),
  );
  const own = el("input", { type: "text", placeholder: "Add a step yourself", ariaLabel: "Add a step yourself", class: "grow" });
  const save = async (steps: string[]) => {
    drafts.delete(t.raw_text);
    await act("add_steps", { ...target, steps });
  };
  return el(
    "div",
    { class: "steps" },
    saved.length > 0 && el("ul", { class: "step-list" }, ...saved),
    draft?.loading && el("p", { class: "meta", role: "status" }, "Thinking of first steps…"),
    draft?.error && el("p", { class: "meta warn", role: "alert" }, draft.error),
    suggestions.length > 0 &&
      el(
        "div",
        { class: "draft-box" },
        el("p", { class: "meta" }, "Suggested. Edit or remove any, then keep them:"),
        el("ul", { class: "step-list" }, ...suggestions),
        el(
          "div",
          { class: "row" },
          el("button", { class: "primary", onclick: () => save(draft!.steps) }, "Keep these steps"),
          el("button", { onclick: () => { drafts.delete(t.raw_text); show(current!); } }, "Discard"),
        ),
      ),
    writable &&
      el(
        "form",
        {
          class: "add",
          onsubmit: (e: SubmitEvent) => {
            e.preventDefault();
            if (own.value.trim()) act("add_steps", { ...target, steps: [own.value] });
          },
        },
        own,
        el("button", { type: "submit" }, "Add"),
        !draft?.loading && el("button", { type: "button", onclick: () => suggestSteps(t) }, "Suggest steps"),
      ),
  );
}

/** The calendar day `days` after `iso`. Pure date math, never the browser clock. */
function addDays(iso: IsoDate, days: number): IsoDate {
  const d = new Date(`${iso}T00:00Z`);
  d.setUTCDate(d.getUTCDate() + days);
  return d.toISOString().slice(0, 10);
}

/** One-click due dates from the vault's today. Weeks start Monday, so "This week" is its Sunday. */
function quickDates(today: IsoDate): [string, IsoDate | ""][] {
  const toSunday = (7 - new Date(`${today}T00:00Z`).getUTCDay()) % 7;
  return [["Today", today], ["Tomorrow", addDays(today, 1)], ["This week", addDays(today, toSunday)], ["No date", ""]];
}

function addTaskForm(): HTMLElement {
  const s = current?.screen === "today" ? current : null;
  const today = s?.today.date ?? "";
  const text = el("input", { type: "text", placeholder: "Add a task", ariaLabel: "New task", class: "grow", required: true });
  const known = s?.today.buckets ?? [];
  if (!known.includes(addBucket)) addBucket = "";
  const bucketPick = el(
    "select",
    { ariaLabel: "Bucket", class: "bucket-pick", onchange: () => { addBucket = bucketPick.value; } },
    el("option", { value: "", textContent: "No bucket" }),
    ...known.map((b) => el("option", { value: b, textContent: bucketLabel(b) })),
  );
  bucketPick.value = addBucket;
  const due = el("input", { type: "date", ariaLabel: "Other due date" });
  const other = el("label", { class: "chip other" }, "Other… ", due);
  // The picked date lives in the date input, so it always shows the exact day that will be saved.
  const pick = (chip: HTMLButtonElement | null, date: string) => {
    due.value = date;
    for (const c of chips) c.ariaPressed = String(c === chip);
    other.classList.toggle("picked", !chip);
  };
  const chips = quickDates(today).map(([label, date]) =>
    el("button", {
      type: "button",
      class: "chip",
      title: date ? longDate.format(parseDate(date)) : "No due date",
      onclick: (e: MouseEvent) => {
        pick(e.currentTarget as HTMLButtonElement, date);
        text.focus(); // so Enter adds the task
      },
    }, label),
  );
  due.onchange = () => (due.value ? pick(null, due.value) : pick(chips[3]!, ""));
  // A fresh form is built after every add, so a picked chip counts for one task only.
  if (s?.prefs.default_due === "today") pick(chips[0]!, today);
  else pick(chips[3]!, "");
  return el(
    "form",
    {
      class: "add",
      onsubmit: (e: SubmitEvent) => {
        e.preventDefault();
        const entered = text.value.trim();
        if (!entered) return;
        void once("add_task", async () => {
          await act("add_task", { text: entered, due: due.value || null, bucket: bucketPick.value || null });
          // Suggest first steps for the new task right away; they wait for approval inline.
          const s = current?.screen === "today" ? current : null;
          const added = s?.today.tasks.filter((x) => !x.done && x.text === entered).at(-1);
          if (s?.prefs.auto_steps && added && added.steps.length === 0 && !notice) suggestSteps(added);
        });
      },
    },
    text,
    s && s.today.buckets.length > 0 && bucketPick,
    el("button", { type: "submit" }, "Add"),
    el("div", { class: "chips", role: "group", ariaLabel: "Due date" }, ...chips, other),
  );
}

function settings(s: Extract<Screen, { screen: "today" }>): HTMLElement {
  const p = s.prefs;
  const autostart = el("input", {
    type: "checkbox",
    checked: s.autostart,
    onchange: () => act("set_autostart", { enabled: autostart.checked }),
  });
  const set = (key: string, value: unknown) => act("set_preference", { key, value });
  const number = (key: keyof Prefs, label: string, max: number, hint: string) =>
    el(
      "label",
      { class: "field" },
      el("span", { class: "label" }, label),
      el("input", {
        type: "number",
        min: "0",
        max: String(max),
        value: String(p[key]),
        onchange: (e: Event) => set(key, Number((e.target as HTMLInputElement).value)),
      }),
      el("span", { class: "meta" }, hint),
    );
  const text = (key: keyof Prefs, label: string, hint: string) =>
    el(
      "label",
      { class: "field" },
      el("span", { class: "label" }, label),
      el("input", { type: "text", value: [p[key]].flat().join(", "), onchange: (e: Event) => set(key, (e.target as HTMLInputElement).value) }),
      el("span", { class: "meta" }, hint),
    );
  const autoSteps = el("input", { type: "checkbox", checked: p.auto_steps, onchange: () => set("auto_steps", autoSteps.checked) });
  const defaultDue = el(
    "select",
    { onchange: () => set("default_due", defaultDue.value) },
    el("option", { value: "none", selected: p.default_due === "none" }, "No date"),
    el("option", { value: "today", selected: p.default_due === "today" }, "Today"),
  );
  const pauseOnDrift = el("input", { type: "checkbox", checked: p.pause_on_drift, onchange: () => set("pause_on_drift", pauseOnDrift.checked) });
  const theme = el(
    "select",
    { onchange: () => set("theme", theme.value) },
    ...THEMES.map(([value, label]) => el("option", { value, selected: p.theme === value }, label)),
  );
  return el(
    "details",
    { class: "settings", ...keepOpen("settings") },
    el("summary", {}, "Settings"),
    el("div", { class: "field" }, el("span", { class: "label" }, "Folder"), el("code", { class: "path" }, s.vault)),
    el(
      "div",
      { class: "row" },
      el("button", { onclick: () => invoke("open_vault") }, "Open folder"),
      el("button", { onclick: () => chooseFolder(s.autostart) }, "Use another folder…"),
    ),
    el("label", { class: "check" }, autostart, " Open Keel when I sign in"),
    el(
      "label",
      { class: "field" },
      el("span", { class: "label" }, "Theme"),
      theme,
      el("span", { class: "meta" }, "Applies at once to every Keel window."),
    ),
    el("h2", {}, "Lock in"),
    el("label", { class: "field" }, el("span", { class: "label" }, "Clock size"), clockSlider(p.clock_size)),
    number("idle_minutes", "Ask \"still working?\" after this many idle minutes", 240, "Counts input anywhere on the PC. 0 turns it off."),
    number("pause_minutes", "Ask to resume after a pause of this many minutes", 120, "0 turns it off."),
    number("drift_seconds", "Pull me back after this many seconds in a distraction", 600, "0 pulls you back the moment it opens."),
    el("label", { class: "check" }, pauseOnDrift, " Pause the timer while drifted"),
    text(
      "distractions",
      "Distractions (words in a window title)",
      s.drift_available
        ? "Only these words are checked, only during a lock-in, and nothing is saved."
        : "Drift detection isn't available on Wayland: it doesn't let apps read other windows' titles.",
    ),
    el("h2", {}, "New tasks"),
    el(
      "label",
      { class: "field" },
      el("span", { class: "label" }, "Due date a new task starts with"),
      defaultDue,
      el("span", { class: "meta" }, "The date buttons under the task box change it for one task."),
    ),
    el("h2", {}, "Breaking tasks down"),
    el("label", { class: "check" }, autoSteps, " Suggest first steps when I add a task"),
    text("model", "Local model", "Runs on this PC through Ollama. Smaller answers faster."),
    text("ollama_url", "Ollama address", "Only addresses on this PC are allowed."),
    el("h2", {}, "Updates"),
    updatesView(),
  );
}

type Update = { status: "current" } | { status: "available"; version: string } | { status: "failed" };
let installed = "";
let update: Update | "checking" | null = null;
window.__TAURI__.app.getVersion().then((v) => { installed = v; redrawUpdates(); });

/** Asked only when the button is clicked; never at startup or in the background. */
function checkUpdates(): void {
  update = "checking";
  redrawUpdates();
  invoke<Update>("check_updates")
    .catch((): Update => ({ status: "failed" }))
    .then((answer) => { update = answer; redrawUpdates(); });
}

/** Redraw only this part of Settings, so nothing being typed elsewhere is lost. */
function redrawUpdates(): void {
  document.getElementById("updates")?.replaceWith(updatesView());
}

function updatesView(): HTMLElement {
  const answer =
    update === "checking" ? "Checking…"
    : update?.status === "current" ? "You're up to date."
    : update?.status === "available" ? `${update.version} is available.`
    : update?.status === "failed" ? "Couldn't check for updates."
    : "";
  const available = typeof update === "object" && update?.status === "available";
  return el(
    "div",
    { id: "updates" },
    el("p", { class: "meta", role: "status" }, installed && `You have Keel ${installed}. `, answer),
    el(
      "div",
      { class: "row" },
      el("button", { disabled: update === "checking", onclick: checkUpdates }, "Check for updates"),
      available && el("button", { onclick: () => invoke("download_update") }, "Download"),
    ),
    el("span", { class: "meta" }, "Only when you click: asks GitHub for the latest version number. Nothing about you or your vault is sent."),
  );
}

/** Larger clock, up to the biggest that fits the window. Saved when you let go. */
function clockSlider(size: number): HTMLInputElement {
  return el("input", {
    type: "range",
    min: "10",
    max: "100",
    value: String(size),
    ariaLabel: "Clock size",
    oninput: (e: Event) => setClockSize(Number((e.target as HTMLInputElement).value)),
    onchange: (e: Event) => act("set_preference", { key: "clock_size", value: Number((e.target as HTMLInputElement).value) }),
  });
}

function setClockSize(size: number): void {
  document.documentElement.style.setProperty("--clock-size", String(size / 100));
}

async function openHabits(): Promise<void> {
  try {
    habitList = await invoke<HabitItem[]>("habits");
    habitPanel = "list";
  } catch (error) {
    notice = String(error);
  }
  show(current!);
}

function openForm(habit: HabitItem | null): void {
  formFrom = habitPanel === "list" ? "list" : "today";
  formNode = habitForm(habit);
  habitPanel = "form";
  show(current!);
  app.querySelector<HTMLInputElement>("#habit-name")?.focus();
}

/** Back to whichever Habits view opened the form. */
async function closeForm(): Promise<void> {
  formNode = null;
  habitPanel = "today"; // stays here if the list fails to load
  if (formFrom === "list") return openHabits();
  show(current!);
}

function habitsView(writable: boolean): HTMLElement {
  const active = habitList.filter((h) => !h.archived);
  const archived = habitList.filter((h) => h.archived);
  const row = (h: HabitItem) =>
    el(
      "li",
      { class: "item" },
      el(
        "span",
        { class: "text grow" },
        el("span", { class: "name" }, h.name),
        el("span", { class: "meta" }, (h.days ? h.days.join(", ") : "Every day") + (h.time ? ` · ${h.time}` : "")),
      ),
      writable && !h.archived && el("button", { onclick: () => openForm(h) }, "Edit"),
      writable && h.archived && deletingHabit !== h.slug &&
        el("button", { onclick: async () => { await act("restore_habit", { slug: h.slug }); await openHabits(); } }, "Restore"),
      writable && h.archived && deletingHabit !== h.slug &&
        el("button", { onclick: () => { deletingHabit = h.slug; show(current!); } }, "Delete…"),
      writable && h.archived && deletingHabit === h.slug &&
        el("span", { class: "bucket-confirm", role: "alert" },
          `Delete the file habits/${h.slug}.md? This can't be undone. `,
          el("button", { onclick: async () => { await act("delete_habit", { slug: h.slug }); if (!notice) { deletingHabit = null; await openHabits(); } } }, "Delete"),
          el("button", { onclick: () => { deletingHabit = null; show(current!); } }, "Keep"),
        ),
    );
  return el(
    "section",
    { class: "panel", ariaLabel: "Habits" },
    el(
      "div",
      { class: "panel-head" },
      el("h2", {}, "All habits"),
      el("button", { onclick: () => { habitPanel = "today"; show(current!); } }, "Done"),
    ),
    el("p", { class: "muted" }, "Small things, done often, by the person you are becoming."),
    writable && el("div", { class: "row" }, el("button", { class: "primary", onclick: () => openForm(null) }, "New habit")),
    active.length === 0
      ? el("p", { class: "muted empty" }, "No habits yet.")
      : el("ul", { class: "list" }, ...active.map(row)),
    archived.length > 0 &&
      el("details", { class: "done" }, el("summary", {}, `Archived (${archived.length})`), el("ul", { class: "list" }, ...archived.map(row))),
  );
}

function habitForm(habit: HabitItem | null): HTMLElement {
  const input = (id: string, label: string, value: string | null, hint: string) =>
    el(
      "label",
      { class: "field" },
      el("span", { class: "label" }, label),
      el("input", { type: "text", id, value: value ?? "", placeholder: hint }),
    );
  const everyDay = !habit?.days;
  const dayBoxes = WEEKDAYS.map(([key, label]) =>
    el(
      "label",
      { class: "check" },
      el("input", { type: "checkbox", name: "day", value: key, checked: habit?.days?.includes(key) ?? false }),
      label,
    ),
  );
  const days = el("fieldset", { class: "days", hidden: everyDay }, el("legend", { class: "label" }, "On these days"), ...dayBoxes);
  const schedule = (value: string, text: string, checked: boolean) =>
    el(
      "label",
      { class: "check" },
      el("input", { type: "radio", name: "schedule", value, checked, onchange: () => (days.hidden = value === "daily") }),
      text,
    );
  const value = (id: string) => app.querySelector<HTMLInputElement>(`#${id}`)?.value ?? "";

  return el(
    "div",
    { class: "habit-form" },
    el("h2", {}, habit ? `Edit ${habit.name}` : "New habit"),
    el(
      "form",
      {
        onsubmit: async (e: SubmitEvent) => {
          e.preventDefault();
          const chosen = [...app.querySelectorAll<HTMLInputElement>("input[name=day]:checked")].map((b) => b.value);
          const daily = app.querySelector<HTMLInputElement>("input[name=schedule]:checked")?.value !== "days";
          if (!daily && chosen.length === 0) {
            notice = "Pick at least one day, or choose Every day.";
            show(current!);
            return;
          }
          await once("save_habit", async () => {
            await act("save_habit", {
              slug: habit?.slug ?? null,
              name: value("habit-name"),
              identity: value("habit-identity") || null,
              minimum: value("habit-minimum") || null,
              cue: habit ? null : value("habit-cue") || null,
              time: value("habit-time") || null,
              days: daily ? null : chosen,
            });
            if (!notice) await closeForm();
          });
        },
      },
      !habit && templates(),
      input("habit-name", "Habit", habit?.name ?? null, "Habit name (e.g., Drink water)"),
      !habit && input("habit-cue", "Cue (optional)", null, "After what? e.g., After waking up"),
      el(
        "label",
        { class: "field" },
        el("span", { class: "label" }, "Time of day (optional)"),
        el("input", { type: "time", id: "habit-time", value: habit?.time ?? "" }),
      ),
      input("habit-minimum", "Smallest version that still counts", habit?.minimum ?? null, "e.g., One glass"),
      el(
        "label",
        { class: "field" },
        el("span", { class: "label" }, "Who you're becoming (optional)"),
        el("input", { type: "text", id: "habit-identity", value: habit?.identity ?? "", placeholder: "e.g., Someone who looks after their body" }),
        el("span", { class: "meta" }, "The kind of person this habit proves you are. Shown under the habit on Today as a reminder of why."),
      ),
      el(
        "fieldset",
        { class: "days" },
        el("legend", { class: "label" }, "How often"),
        schedule("daily", "Every day", everyDay),
        schedule("days", "Some days", !everyDay),
      ),
      days,
      el(
        "div",
        { class: "row" },
        el("button", { type: "submit", class: "primary" }, "Save"),
        el("button", { type: "button", onclick: () => closeForm() }, "Cancel"),
        habit &&
          el("button", {
            type: "button",
            onclick: async () => {
              await act("archive_habit", { slug: habit.slug });
              if (!notice) await closeForm();
            },
          }, "Archive"),
      ),
    ),
  );
}

/** Re-read the files, unless that would throw away something the user is typing. */
function refresh(): void {
  // The welcome is not file-backed yet, and a refresh would leave it, e.g. after the folder picker closes.
  if (welcome) return;
  // The open form survives a re-render, but moving it would drop the cursor out of its fields.
  if (habitPanel === "form") return;
  const active = document.activeElement;
  if (active instanceof HTMLInputElement && active.type === "text" && active.value) return;
  invoke<Screen>("screen").then(show);
}

window.addEventListener("focus", refresh);
window.__TAURI__.event.listen<{ minutes: number; discarded: boolean; error: string | null }>("focus-finished", (e) => {
  const { minutes, discarded, error } = e.payload;
  if (minutes > 0 && !error) chime();
  notice = discarded ? "Stopped. Nothing was logged." : error ? `Lock-in not logged: ${error}` : minutes > 0 ? `Locked in for ${minutes}m. Logged.` : "Stopped before a full minute, so nothing was logged.";
  pinned = false;
  invoke<Screen>("screen").then(show);
});
window.__TAURI__.event.listen("focus-changed", () => invoke<Screen>("screen").then(show));
window.__TAURI__.event.listen("timer-closed", () => { poppedOut = false; invoke<Screen>("screen").then(show); });
window.__TAURI__.event.listen<string>("focus-error", (e) => { notice = e.payload; invoke<Screen>("screen").then(show); });
// shortcut: no file watcher; the view can be up to 60 s stale, writes stay correct regardless.
setInterval(() => document.visibilityState === "visible" && refresh(), 60_000);

invoke<Screen>("screen").then((screen) => {
  show(screen);
  requestAnimationFrame(() => invoke("ready"));
});

export {};

interface DayStatus { date: IsoDate; scheduled: boolean; completed: boolean }
interface Stats {
  habits: { slug: string; name: string; created: IsoDate | null; consistency: { days: DayStatus[]; scheduled: number; completed: number; rate: number } }[];
  focus_days: { date: IsoDate; minutes: number }[];
  week_minutes: number;
  sessions: number;
  open_tasks: number;
}

let statsAsked = 0;

/** Refill only the Stats panel when the numbers arrive, so nothing being typed elsewhere is lost. */
function loadStats(): void {
  const asked = ++statsAsked;
  invoke<Stats>("get_stats")
    .then((s) => s, (e) => String(e))
    .then((answer) => {
      if (asked !== statsAsked) return; // a newer answer is on its way
      statsData = answer;
      document.getElementById("stats")?.replaceWith(statsView(statsData));
    });
}

function hours(minutes: number): string {
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}

let editingFocus: number | null = null;
let deletingFocus: number | null = null;

/** Today's logged sessions, editable only while the day is today and the vault is writable. */
function sessionsList(): Child {
  const log = current?.screen === "today" ? current.today.focus_log : [];
  if (log.length === 0) return null;
  const writable = current?.screen === "today" && !current.read_only;
  const row = (f: (typeof log)[number]) => {
    const key = { line: f.line_index, minutes: f.minutes, label: f.label };
    if (editingFocus === f.line_index) {
      const mins = el("input", { type: "number", min: "1", max: "600", value: String(f.minutes), ariaLabel: "Minutes" });
      const label = el("input", { type: "text", value: f.label ?? "", ariaLabel: "Label" });
      const save = () => {
        const n = Number(mins.value);
        if (!Number.isInteger(n) || n < 1 || n > 600) {
          notice = "A session lasts a whole number of minutes, from 1 to 600.";
          show(current!);
          return;
        }
        editingFocus = null;
        act("edit_focus", { ...key, newMinutes: n, newLabel: label.value.trim() || null });
      };
      return el("li", { class: "item" }, mins, label,
        el("button", { class: "primary", onclick: save }, "Save"),
        el("button", { onclick: () => { editingFocus = null; show(current!); } }, "Cancel"));
    }
    if (deletingFocus === f.line_index) {
      return el("li", { class: "item" }, el("span", { class: "meta grow" }, "Delete this session?"),
        el("button", { onclick: () => { deletingFocus = null; act("delete_focus", key); } }, "Delete"),
        el("button", { class: "primary", onclick: () => { deletingFocus = null; show(current!); } }, "Keep"));
    }
    return el("li", { class: "item" },
      el("span", { class: "text grow" }, f.label ? `${f.minutes}m — ${f.label}` : `${f.minutes}m`),
      writable && el("button", { class: "link", onclick: () => { editingFocus = f.line_index; deletingFocus = null; show(current!); } }, "Edit"),
      writable && el("button", { class: "link", onclick: () => { deletingFocus = f.line_index; editingFocus = null; show(current!); } }, "Delete"));
  };
  return el("div", {}, el("h4", {}, "Today's sessions"), el("ul", { class: "list" }, ...log.map(row)));
}

/** The last 30 days. Rates over scheduled days only, and deliberately no streaks. */
function statsView(s: Stats | string | null): HTMLElement {
  const panel = (...children: Child[]) =>
    el("section", { class: "panel stats", id: "stats", ariaLabel: "Last 30 days" }, el("h2", {}, "Last 30 days"), ...children);
  if (s === null) return panel(el("p", { class: "muted empty" }, "Counting…"));
  if (typeof s === "string") return panel(el("p", { class: "meta warn", role: "alert" }, s));
  const today = s.focus_days[s.focus_days.length - 1]!;
  const peak = Math.max(1, ...s.focus_days.map((d) => d.minutes));
  const bars = el(
    "div",
    { class: "bars", role: "img", ariaLabel: `Lock-in minutes per day for 30 days, most ${peak} in a day` },
    ...s.focus_days.map((d) =>
      el("span", { class: "bar", title: `${shortDate.format(parseDate(d.date))}: ${d.minutes}m` },
        fill((d.minutes / peak) * 100)),
    ),
  );
  const habitRow = (h: Stats["habits"][number]) => {
    const { days, scheduled, completed, rate } = h.consistency;
    const cell = (d: DayStatus) => {
      const state = h.created && d.date < h.created ? "before" : d.completed ? "done" : d.scheduled ? "missed" : "off";
      const words = { before: "before it started", done: "done", missed: "not done", off: "not scheduled" }[state];
      return el("span", { class: `cell ${state}`, title: `${shortDate.format(parseDate(d.date))}: ${words}` });
    };
    return el(
      "li",
      { class: "habit-stat" },
      el("div", { class: "text" },
        el("span", { class: "name" }, h.name),
        el("span", { class: "meta" }, scheduled ? `${Math.round(rate * 100)}% · ${completed} of ${scheduled} scheduled days` : "Nothing scheduled yet")),
      el("div", { class: "grid", role: "img", ariaLabel: `${h.name}: done on ${completed} of ${scheduled} scheduled days` }, ...days.map(cell)),
    );
  };
  return panel(
    el("section", { ariaLabel: "Lock-in time" },
      el("h3", {}, "Lock in"),
      el("div", { class: "figures" },
        el("p", {}, el("strong", {}, hours(today.minutes)), " today"),
        el("p", {}, el("strong", {}, hours(s.week_minutes)), " this week"),
        el("p", {}, el("strong", {}, String(s.sessions)), " sessions")),
      bars,
      sessionsList()),
    el("section", { ariaLabel: "Habit consistency" },
      el("h3", {}, "Habits"),
      s.habits.length === 0 ? el("p", { class: "muted empty" }, "No habits yet.") : el("ul", { class: "list" }, ...s.habits.map(habitRow)),
      s.habits.length > 0 && el("p", { class: "muted legend" },
        el("span", { class: "cell done" }), " done ", el("span", { class: "cell missed" }), " not done ",
        el("span", { class: "cell off" }), " not scheduled")),
    el("section", { ariaLabel: "Open tasks" }, el("h3", {}, "Tasks"), el("p", {}, `${s.open_tasks} open`)),
  );
}

function fill(percent: number): HTMLElement {
  const span = el("span");
  span.style.height = `${percent}%`;
  return span;
}

type Today = Extract<Screen, { screen: "today" }>;

let pinned = false;
let confirmingStop = false;
let breakingDown = false;
/** The clock is in its own window (`timer_open`) until that window says it closed. */
let poppedOut = false;
/** When the running clock hits zero, in this page's clock; set on every render. */
let endsAt = 0;

/** The one thing to do now, so the day opens on a decision already made. A habit that needs
 *  "don't miss twice" comes first, then anything due, then the first open habit or task. */
function nowItem(t: TodayView): { name: string; detail: string; tick: () => void } | null {
  const habits = t.habits.filter((h) => !h.done);
  const habit = habits.find((h) => h.nudge) ?? null;
  const due = t.tasks.find((x) => !x.done && x.due && x.due <= t.date) ?? null;
  const asHabit = (h: HabitToday) => ({
    name: h.name,
    detail: h.minimum ? `Smallest version: ${h.minimum}` : "Habit",
    tick: () => act("set_habit", { date: t.date, name: h.name, done: true }),
  });
  const asTask = (x: Task) => ({
    name: x.text,
    detail: x.due ? dueLabel(x.due, t.date).text : "Task",
    tick: () => act("set_task", { line: x.line_index, rawText: x.raw_text, bucket: x.bucket, done: true }),
  });
  if (habit) return asHabit(habit);
  if (due) return asTask(due);
  if (habits[0]) return asHabit(habits[0]);
  const task = t.tasks.find((x) => !x.done);
  return task ? asTask(task) : null;
}

// Survives re-renders (the screen redraws every 60 s and on focus).
let customMinutes = "";
let lockTarget: string | null = null;
let lockOther = "";
let relabeling = false;

/** Choose what a lock-in is about: an open task, an open habit, or free text. The choice lives in
 *  module variables so the minute re-render keeps it. */
function targetPicker(t: TodayView, chosen: string, onPick: (label: string) => void): HTMLElement {
  const tasks = t.tasks.filter((x) => !x.done).map((x) => x.text);
  const habits = t.habits.filter((h) => !h.done).map((h) => h.name);
  const target = lockTarget !== null && (lockTarget === "__other" || tasks.includes(lockTarget) || habits.includes(lockTarget)) ? lockTarget : tasks.includes(chosen) || habits.includes(chosen) ? chosen : "__other";
  if (target === "__other" && lockTarget === null) lockOther = chosen;
  const text = el("input", { type: "text", placeholder: "What will you lock in on?", ariaLabel: "Lock-in label", class: "grow", value: lockOther, hidden: target !== "__other" });
  const opt = (v: string) => el("option", { value: v, selected: v === target }, v);
  const select = el(
    "select",
    { ariaLabel: "Lock in on" },
    el("optgroup", { label: "Tasks" }, ...tasks.map(opt)),
    el("optgroup", { label: "Habits" }, ...habits.map(opt)),
    el("option", { value: "__other", selected: target === "__other" }, "Something else…"),
  ) as HTMLSelectElement;
  const report = () => onPick(select.value === "__other" ? text.value : select.value);
  select.onchange = () => {
    lockTarget = select.value;
    text.hidden = select.value !== "__other";
    report();
  };
  text.oninput = () => {
    lockOther = text.value;
    report();
  };
  report();
  return el("div", { class: "add" }, select, text);
}

function lockInButtons(label: () => string | null): HTMLElement {
  const custom = () => {
    const m = Number(customMinutes);
    if (customMinutes.trim() === "" || !Number.isInteger(m) || m < 1 || m > 600) {
      notice = "A lock-in lasts a whole number of minutes, from 1 to 600.";
      show(current!);
      return;
    }
    act("focus_start", { minutes: m, label: label() });
  };
  const input = el("input", {
    type: "number",
    min: "1",
    max: "600",
    step: "1",
    placeholder: "Minutes",
    ariaLabel: "Lock-in length in minutes",
    class: "minutes",
    value: customMinutes,
    oninput: () => {
      customMinutes = input.value;
    },
    onkeydown: (e: KeyboardEvent) => {
      if (e.key === "Enter") custom();
    },
  });
  return el(
    "div",
    { class: "row" },
    ...[25, 50, 90].map((m) => el("button", { onclick: () => act("focus_start", { minutes: m, label: label() }) }, `Lock in ${m}m`)),
    input,
    el("button", { onclick: custom }, "Lock in"),
  );
}

function nowCard(s: Today): HTMLElement {
  const item = nowItem(s.today);
  const writable = !s.read_only;
  const minutes = el("p", { class: "meta" }, `${s.today.focus_minutes}m locked in today`);
  if (!item) {
    const label = el("input", { type: "text", placeholder: "What will you lock in on?", ariaLabel: "Lock-in label", class: "grow" });
    return el(
      "section",
      { class: "now", ariaLabel: "Now" },
      el("h2", {}, "Now"),
      el("p", { class: "now-name" }, "All clear."),
      writable && el("div", { class: "add" }, label),
      writable && lockInButtons(() => label.value.trim() || null),
      minutes,
    );
  }
  let picked = item.name;
  const picker = targetPicker(s.today, item.name, (l) => (picked = l));
  return el(
    "section",
    { class: "now", ariaLabel: "Now" },
    el("h2", {}, "Now"),
    el("p", { class: "now-name" }, item.name),
    el("p", { class: "meta" }, item.detail),
    writable && el("div", { class: "row" }, el("button", { class: "primary", onclick: item.tick }, "Done")),
    writable && el("p", { class: "meta" }, "Lock in on"),
    writable && picker,
    writable && lockInButtons(() => picked.trim() || null),
    minutes,
  );
}

function clock(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

function relabelBox(f: Focus): HTMLElement {
  let label = f.label ?? "";
  const done = () => {
    relabeling = false;
    lockTarget = null;
  };
  return el(
    "div",
    {},
    targetPicker(current!.screen === "today" ? current!.today : ({ tasks: [], habits: [] } as unknown as TodayView), label, (l) => (label = l)),
    el(
      "div",
      { class: "row" },
      el("button", { class: "primary", onclick: () => { done(); act("focus_relabel", { label: label.trim() || null }); } }, "Save"),
      el("button", { onclick: () => { done(); show(current!); } }, "Cancel"),
    ),
  );
}

function focusPanel(f: Focus, writable: boolean): HTMLElement {
  const stopped = f.paused || f.drift_paused;
  const time = el("p", { class: "clock", id: "clock", role: "timer" }, clock(stopped ? f.remaining_ms : endsAt - Date.now()));
  const pin = el("input", {
    type: "checkbox",
    checked: pinned,
    onchange: () => {
      pinned = pin.checked;
      invoke("focus_pin", { pinned });
    },
  });
  const rerender = (stop: boolean) => {
    confirmingStop = stop;
    show(current!);
  };
  const controls = confirmingStop
    ? el(
        "div",
        { class: "row" },
        el("p", { class: "meta grow" }, "Stop now? Log the minutes you did, or throw this session away."),
        el("button", { class: "primary", onclick: () => rerender(false) }, "Keep going"),
        el("button", { onclick: () => { confirmingStop = false; act("focus_stop"); } }, "Stop and log"),
        el("button", { onclick: () => { confirmingStop = false; act("focus_discard"); } }, "Stop, don't log"),
      )
    : el(
        "div",
        { class: "row" },
        stopped
          ? el("button", { class: "primary", onclick: () => act("focus_resume") }, "Resume")
          : el("button", { onclick: () => act("focus_pause") }, "Pause"),
        el("button", { onclick: () => rerender(true) }, "Stop"),
        el("button", { title: "Open the clock in its own window", onclick: popOut }, "Pop out"),
        el("label", { class: "check" }, pin, " Keep on top"),
        el("label", { class: "check size" }, "Size ", clockSlider(Math.round(parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--clock-size") || "0.4") * 100))),
      );
  return el(
    "section",
    { class: "focus-panel", ariaLabel: "Focus mode" },
    relabeling && writable
      ? relabelBox(f)
      : el(
          "div",
          { class: "row" },
          el("p", { class: "focus-label" }, f.label ?? "Locked in"),
          writable && el("button", { class: "link", onclick: () => { lockTarget = null; relabeling = true; show(current!); } }, "Change"),
        ),
    time,
    el(
      "p",
      { class: "meta" },
      f.paused
        ? "Paused. Pauses do not count toward your time."
        : f.drift_paused
          ? "Paused while you drifted. Time on a distraction does not count."
          : f.planned_minutes === null ? "Lock-in" : `${f.planned_minutes} minute lock-in`,
    ),
    nudgeBox(f, writable),
    // The pause prompt carries its own Resume and Finish; one set of buttons is enough.
    f.nudge?.kind === "paused" ? null : controls,
    f.drifts > 0 && el("p", { class: "meta" }, `Drifted ${f.drifts} ${f.drifts === 1 ? "time" : "times"} this session.`),
  );
}

function popOut(): void {
  invoke("timer_open")
    .then(() => { poppedOut = true; })
    .catch((e) => { notice = String(e); })
    .finally(() => show(current!));
}

/** While the clock is popped out: a small line here, so the rest of the day stays in reach. */
function focusStrip(f: Focus, writable: boolean): HTMLElement {
  return el(
    "section",
    { class: "now focus-strip", ariaLabel: "Locked in" },
    el("h2", {}, "Locked in"),
    el("p", { class: "now-name" }, f.label ?? "Locked in"),
    el("p", { class: "clock", id: "clock", role: "timer" }, clock(f.paused ? f.remaining_ms : endsAt - Date.now())),
    f.paused && el("p", { class: "meta" }, "Paused. Pauses do not count toward your time."),
    nudgeBox(f, writable),
    el(
      "div",
      { class: "row" },
      f.paused
        ? el("button", { class: "primary", onclick: () => act("focus_resume") }, "Resume")
        : el("button", { onclick: () => act("focus_pause") }, "Pause"),
      el("button", { onclick: () => invoke("timer_close") }, "Bring the clock back"),
    ),
  );
}

/** Gentle, inline, one at a time. Each offers the easy way back. */
function nudgeBox(f: Focus, writable: boolean): HTMLElement | null {
  const n = f.nudge;
  if (!n) return null;
  const task = f.label ?? "this";
  if (n.kind === "paused") {
    return el(
      "aside",
      { class: "nudge-box", role: "status" },
      el("p", {}, "That pause ran long. Pick it back up, or finish and keep what you did?"),
      el(
        "div",
        { class: "row" },
        el("button", { class: "primary", onclick: () => act("focus_resume") }, "Resume"),
        el("button", { onclick: () => act("focus_stop") }, "Finish"),
      ),
    );
  }
  if (n.kind === "drift") {
    return el(
      "aside",
      { class: "nudge-box", role: "status" },
      el("p", {}, `You drifted to ${n.app}. Back to ${task}?`),
      el("div", { class: "row" }, el("button", { class: "primary", onclick: () => act("focus_dismiss") }, "Back to work")),
    );
  }
  const step = el("input", { type: "text", placeholder: "Smallest next step", ariaLabel: "Smallest next step", class: "grow" });
  const breakDown = el(
    "form",
    {
      class: "add",
      onsubmit: async (e: SubmitEvent) => {
        e.preventDefault();
        breakingDown = false;
        if (step.value.trim()) await act("add_task", { text: step.value, due: null });
        await act("focus_dismiss");
      },
    },
    step,
    el("button", { type: "submit" }, "Add"),
  );
  return el(
    "aside",
    { class: "nudge-box", role: "status" },
    el("p", {}, `Still working on ${task}? Nothing has been touched for ${n.minutes} minutes. Need to break it down smaller?`),
    breakingDown && writable
      ? breakDown
      : el(
          "div",
          { class: "row" },
          el("button", { class: "primary", onclick: () => act("focus_dismiss") }, "Still on it"),
          writable &&
            el("button", {
              onclick: () => {
                breakingDown = true;
                show(current!);
                app.querySelector<HTMLInputElement>("input[aria-label='Smallest next step']")?.focus();
              },
            }, "Break it down"),
        ),
  );
}

// Only the clock text changes each tick: no re-render, so pausing and resuming never stutter.
setInterval(() => {
  const time = document.getElementById("clock");
  const s = current?.screen === "today" ? current : null;
  if (time && s?.focus && !s.focus.paused && !s.focus.drift_paused) time.textContent = clock(endsAt - Date.now());
}, 250);

const TEMPLATES: { name: string; cue: string; minimum: string; identity: string }[] = [
  { name: "Drink water", cue: "After waking up", minimum: "One glass", identity: "Someone who looks after their body" },
  { name: "Read", cue: "After dinner", minimum: "One page", identity: "Someone who reads every day" },
  { name: "Walk", cue: "After lunch", minimum: "To the end of the street", identity: "Someone who moves every day" },
  { name: "Journal", cue: "Before bed", minimum: "One sentence", identity: "Someone who reflects" },
  { name: "Stretch", cue: "After I sit down to work", minimum: "Thirty seconds", identity: "Someone who looks after their back" },
  { name: "Meditate", cue: "After brushing my teeth", minimum: "One minute", identity: "Someone who stays calm" },
];

/** One tap fills the form, so there is never a blank page to stare at. */
function templates(): HTMLElement {
  const fillForm = (t: (typeof TEMPLATES)[number]) => {
    const set = (id: string, v: string) => {
      const input = app.querySelector<HTMLInputElement>(`#${id}`);
      if (input) input.value = v;
    };
    set("habit-name", t.name);
    set("habit-cue", t.cue);
    set("habit-minimum", t.minimum);
    set("habit-identity", t.identity);
  };
  return el(
    "div",
    { class: "field" },
    el("span", { class: "label" }, "Start from"),
    el("div", { class: "chips" }, ...TEMPLATES.map((t) => el("button", { type: "button", class: "chip", onclick: () => fillForm(t) }, t.name))),
  );
}

/** Two soft notes, made on the spot, so no sound file ships with the app. */
function chime(): void {
  const audio = new AudioContext();
  [660, 880].forEach((freq, i) => {
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    const at = audio.currentTime + i * 0.25;
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(0.2, at + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.6);
    osc.connect(gain).connect(audio.destination);
    osc.start(at);
    osc.stop(at + 0.65);
  });
}
