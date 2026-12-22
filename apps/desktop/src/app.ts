// Shared state and the render loop. The Screen comes from Rust; everything else here is view state.
// Other modules import from this file; it imports the tiles, so keep module top levels free of calls
// into it (the cycle is fine as long as bindings are only used inside functions).
import { h, ic, type Child } from "./ui/dom.js";
import { fmtTop, parseIso } from "./ui/fmt.js";
import { afterRender, flipSnapshot, keepAnchor, keepSideways, layoutSegs, pickAnchor, requestSwap } from "./ui/motion.js";
import { closePop, isPopOpen, menu, oncePopClosed } from "./ui/pop.js";
import { fitCards, watchCards } from "./ui/fit.js";
import { configureToasts, restorePillToast, toast } from "./ui/toast.js";
import type { GridStack as GridStackApi, GridStackNode } from "gridstack";
import type { CardId, Prefs, Screen, TodayScreen } from "./types.js";
import { anchorFocus, goalTile, heroTile, paintClocks, sessionTile, startTimer, stopped } from "./tiles/hero.js";
import { habitsTile, openHabitDialog } from "./tiles/habits.js";
import { counterTile, openCounterDialog } from "./tiles/counter.js";
import { tasksTile } from "./tiles/tasks.js";
import { calendarTile } from "./tiles/calendar.js";
import { eventsTile } from "./tiles/eventsTile.js";
import { rhythmTile } from "./tiles/rhythm.js";
import { sessionsTile } from "./tiles/sessions.js";
import { consistencyTile } from "./tiles/consistency.js";
import { settingsDrawer } from "./settings.js";
import { missingView, setupView } from "./welcome.js";

export function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

// ---------- the current Screen ----------
export let screen: Screen | null = null;
/** The Today screen, or null while on the welcome or missing-folder screens. */
export const today = (): TodayScreen | null => (screen?.screen === "today" ? screen : null);
export const isWritable = (): boolean => {
  const s = today();
  return !!s && !s.read_only;
};

const freshListeners: ((s: TodayScreen) => void)[] = [];
/** Run `fn` after every fresh Today screen has painted (e.g. to fetch history without blocking). */
export const onFreshScreen = (fn: (s: TodayScreen) => void): void => {
  freshListeners.push(fn);
};

// ---------- UI-only state, remembered across launches in localStorage ----------
export interface UiState {
  taskView: "board" | "folders" | "columns" | "projects";
  taskGroup: "bucket" | "due";
  bucketFilter: string[];
  boardNest: "inside" | "columns";
  gridWeeks: 12 | 26 | 52;
  consView: string;
  sessSort: "latest" | "longest";
  folds: string[];
  at: string;
}
const UI_DEFAULTS: UiState = { taskView: "board", taskGroup: "bucket", bucketFilter: [], boardNest: "inside", gridWeeks: 52, consView: "all", sessSort: "latest", folds: [], at: "" };
export const ui: UiState = { ...UI_DEFAULTS };
try {
  Object.assign(ui, JSON.parse(localStorage.getItem("narai-ui") ?? "{}"));
} catch {
  // storage unavailable or corrupt: keep the defaults
}
export function saveUi(): void {
  try {
    localStorage.setItem("narai-ui", JSON.stringify(ui));
  } catch {
    // not persisted; the session still works
  }
}

/** Transient view state that is not worth remembering. */
export const view: {
  drawer: boolean;
  /** The open modal dialog's nodes, kept so a re-render never wipes what is being typed. */
  dialog: Node[] | null;
  /** Set when the folder column view should scroll to its end on the next paint. */
  millerEnd: boolean;
  /** Dashboard layout edit mode: cards can be moved, resized and hidden. */
  editLayout: boolean;
  /** The card shown whole in a pop-out (the "+N more" button), or null. */
  expand: CardId | null;
} = { drawer: false, dialog: null, millerEnd: false, editLayout: false, expand: null };

// ---------- commands ----------
/** Run a command that answers with a Screen. On failure: an error toast, then the latest state. */
export async function act(cmd: string, args?: Record<string, unknown>): Promise<boolean> {
  try {
    show(await invoke<Screen>(cmd, args));
    return true;
  } catch (error) {
    toast({ kind: "err", title: String(error) });
    try {
      show(await invoke<Screen>("screen"));
    } catch {
      if (screen) render();
    }
    return false;
  }
}

/** Keys of submits in flight, so a double click or double Enter sends once. */
const inFlight = new Set<string>();
export async function once(key: string, run: () => Promise<void>): Promise<void> {
  if (inFlight.has(key)) return;
  inFlight.add(key);
  try {
    await run();
  } finally {
    inFlight.delete(key);
  }
}

export const fetchScreen = (): Promise<void> => invoke<Screen>("screen").then((s) => (isPopOpen() ? oncePopClosed(refreshScreen) : show(s)), (e) => toast({ kind: "err", title: String(e) }));

/** A refresh nobody asked for (the minute timer, another window). It waits for an open question or picker. */
export function refreshScreen(): void {
  if (isPopOpen()) oncePopClosed(refreshScreen);
  else void fetchScreen();
}

export function show(s: Screen): void {
  const fresh = s !== screen;
  screen = s;
  if (s.screen === "today") {
    configureToasts(s.prefs.toasts, s.prefs.toast_seconds, false);
    if (fresh) anchorFocus(s);
  }
  render();
  // A fresh answer may change the numbers; fetch them after this paint, never before it.
  if (fresh && s.screen === "today") for (const fn of freshListeners) fn(s);
}

/** Render, crossfading `sel` instead of flying items around (a view, grouping, filter or sort switch). */
export function swapRender(sel: string): void {
  requestSwap(sel);
  render();
}

// ---------- the page ----------
function healthBanner(s: TodayScreen): HTMLElement | null {
  const lines: string[] = [];
  if (s.read_only) lines.push("This vault was written by a newer Narai. This version only reads it.");
  if (s.conflicts.length) lines.push(`Sync conflict copies to review: ${s.conflicts.join(", ")}`);
  if (s.unreadable.length) lines.push(`Damaged files Narai will not touch: ${s.unreadable.join(", ")}`);
  if (s.today.duplicate_names.length) lines.push(`Habit names used twice: ${s.today.duplicate_names.join(", ")}`);
  if (s.today.orphans.length) {
    const short = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
    lines.push(`Ticked lines that match no habit: ${s.today.orphans.map((o) => `${o.text} (${short.format(parseIso(o.date))})`).join(", ")}`);
  }
  if (!lines.length) return null;
  return h("aside", { class: "health", role: "status" },
    h("ul", {}, lines.map((l) => h("li", {}, l))),
    h("button", { class: "btn sm", onclick: () => void invoke("open_vault") }, "Open folder"));
}

const heroHidden = (s: TodayScreen): boolean => s.prefs.cards.some((c) => c.id === "hero" && !c.visible);

// ---------- the card grid (#44) ----------
/** Every dashboard card: its title, how to build it (null = nothing to show, e.g. events with no feeds) and its smallest size in grid cells. */
export const CARDS: Record<CardId, { title: string; tile: (s: TodayScreen) => HTMLElement | null; min: [number, number] }> = {
  hero: { title: "Lock-in", tile: heroTile, min: [4, 4] },
  session: { title: "Current session", tile: () => sessionTile(), min: [2, 2] },
  goal: { title: "Daily goal", tile: goalTile, min: [2, 2] },
  habits: { title: "Habits", tile: habitsTile, min: [3, 2] },
  calendar: { title: "Calendar", tile: calendarTile, min: [3, 4] },
  events: { title: "Today's events", tile: eventsTile, min: [3, 2] },
  tasks: { title: "Tasks", tile: tasksTile, min: [3, 4] },
  rhythm: { title: "Session rhythm", tile: rhythmTile, min: [3, 3] },
  sessions: { title: "Sessions", tile: sessionsTile, min: [3, 2] },
  consistency: { title: "Consistency", tile: consistencyTile, min: [4, 3] },
};

type Card = Prefs["cards"][number];

/** Put cards for new counters in full-width rows, up to four a row, under the first group of cards, moving the rest down. */
export function placeCounters(cards: Card[], slugs: string[]): Card[] {
  if (!slugs.length) return cards;
  const shown = cards.filter((c) => c.visible);
  // The first height no card crosses, so the row never cuts through one.
  const cut = shown.map((c) => c.y + c.h).sort((a, b) => a - b).find((y) => !shown.some((c) => c.y < y && c.y + c.h > y)) ?? 0;
  const rows = Math.ceil(slugs.length / 4) * 3;
  return [
    ...cards.map((c) => (c.y >= cut ? { ...c, y: c.y + rows } : c)),
    ...slugs.map((slug, i): Card => {
      const row = Math.floor(i / 4);
      const w = 12 / Math.min(4, slugs.length - row * 4);
      return { id: `counter:${slug}`, visible: true, x: (i % 4) * w, y: cut + row * 3, w, h: 3 };
    }),
  ];
}

/** The saved cards, minus counters that no longer exist, plus a default card for every counter without one. */
export function cardsOf(s: TodayScreen): Card[] {
  const slugs = s.today.counters.map((c) => c.slug);
  const kept = s.prefs.cards.filter((c) => !c.id.startsWith("counter:") || slugs.includes(c.id.slice(8)));
  return placeCounters(kept, slugs.filter((slug) => !kept.some((k) => k.id === "counter:" + slug)));
}

// The Gridstack instance is rebuilt on every render, because render() replaces the whole DOM.
let grid: GridStackApi | null = null;
/** True from drag/resize start to stop: a render in between would drop the gesture. */
let dragging = false;

/** Save positions after a drag or resize. Only at full width: the one-column layout is not the user's. */
function saveCards(): void {
  const s = today();
  if (!grid || !s || grid.getColumn() !== 12) return;
  const nodes: GridStackNode[] = grid.engine.nodes;
  const cards = cardsOf(s).map((c) => {
    const n = nodes.find((x) => x.id === c.id);
    return n ? { ...c, x: n.x ?? c.x, y: n.y ?? c.y, w: n.w ?? c.w, h: n.h ?? c.h } : c;
  });
  void act("set_preference", { key: "cards", value: cards });
}

const setVisible = (s: TodayScreen, id: Prefs["cards"][number]["id"], visible: boolean): void =>
  void act("set_preference", { key: "cards", value: cardsOf(s).map((c) => (c.id === id ? { ...c, visible, ...(visible ? { y: 500 } : {}) } : c)) });

/** A dashboard card by id: one of CARDS, or a counter card. */
export function cardDef(s: TodayScreen, id: string): { title: string; tile: (s: TodayScreen) => HTMLElement | null; min: [number, number] } | null {
  if (!id.startsWith("counter:")) return CARDS[id as CardId] ?? null;
  const c = s.today.counters.find((x) => x.slug === id.slice(8));
  return c ? { title: c.name, tile: () => counterTile(s, c), min: [2, 2] } : null;
}

function boardView(s: TodayScreen): HTMLElement {
  const items: HTMLElement[] = [];
  for (const c of cardsOf(s)) {
    const def = cardDef(s, c.id);
    const tile = c.visible && def ? def.tile(s) : null;
    if (!tile || !def) continue;
    items.push(h("div", { class: "grid-stack-item", "gs-id": c.id, "gs-x": String(c.x), "gs-y": String(c.y), "gs-w": String(c.w), "gs-h": String(c.h), "gs-min-w": String(def.min[0]), "gs-min-h": String(def.min[1]) },
      h("div", { class: "grid-stack-item-content" },
        view.editLayout && h("div", { class: "card-chrome" },
          h("button", { class: "btn icon card-grip", "aria-label": `Move ${def.title}`, title: "Drag to move" }, "⋮⋮"),
          h("button", { class: "btn icon", "aria-label": `Hide ${def.title}`, title: "Hide this card", onclick: () => setVisible(s, c.id, false) }, ic("eye-off"))),
        tile)));
  }
  return h("div", { class: "grid-stack", id: "board" }, items);
}

function mountGrid(): void {
  const el = document.getElementById("board");
  if (!el) return;
  // init picks up the gs-* attributes of the children already in the DOM.
  grid = GridStack.init({
    column: 12, cellHeight: 80, margin: 8, mode: "top", staticGrid: !view.editLayout, animate: view.editLayout,
    handle: ".card-grip", resizable: { handles: "e,se,s,sw,w" }, columnOpts: { breakpoints: [{ w: 760, c: 1 }] },
  }, el);
  grid?.on("dragstart resizestart", () => { dragging = true; });
  grid?.on("dragstop resizestop", () => {
    dragging = false;
    saveCards();
  });
}

// Esc closes Settings wherever the focus is. An open question or a box being typed in takes Esc first.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !view.drawer || view.dialog || isPopOpen()) return;
  view.drawer = false;
  render();
});

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !view.editLayout || view.drawer || view.dialog || document.querySelector(".dialog")) return;
  view.editLayout = false;
  render();
});

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !view.expand || view.dialog || view.drawer) return;
  view.expand = null;
  render();
});

/** The whole card in a dialog, rebuilt on every render so it stays live. No fit pass runs inside it. */
function cardPop(s: TodayScreen): Node[] | null {
  const def = view.expand ? CARDS[view.expand] : null;
  const tile = def?.tile(s);
  if (!def || !tile) {
    view.expand = null;
    return null;
  }
  const close = (): void => {
    view.expand = null;
    render();
  };
  return [
    h("div", { class: "scrim", onclick: close }),
    h("div", { class: "dialog card-pop", role: "dialog", "aria-modal": "true", "aria-label": def.title },
      h("button", { class: "btn icon card-pop-x", "aria-label": "Close", onclick: close }, ic("x")),
      tile),
  ];
}

function layoutTray(s: TodayScreen): HTMLElement {
  const hidden = cardsOf(s).filter((c) => !c.visible);
  return h("div", { class: "card-tray" },
    h("span", { class: "faint" }, "Hidden cards:"),
    hidden.length
      ? hidden.map((c) => h("button", { class: "btn sm", onclick: () => setVisible(s, c.id, true) }, `+ ${cardDef(s, c.id)?.title ?? c.id}`))
      : h("span", { class: "faint" }, "None hidden"),
    h("button", { class: "btn sm", onclick: () => openCounterDialog(null) }, "+ New counter"));
}

/** "+ New": the things that can be added, in one place that is always on screen. */
function newMenu(): HTMLElement {
  const btn = h("button", { class: "btn", "aria-label": "New", "aria-haspopup": "menu", onclick: () => menu(btn, "New", [
    { label: "Task", icon: "check", run: () => {
      const box = document.querySelector<HTMLInputElement>("input[aria-label='New task']");
      if (!box) return void invoke("quickadd_open"); // the tasks card is hidden
      box.scrollIntoView({ block: "center" });
      box.focus();
    } },
    { label: "Habit", icon: "reset", run: () => openHabitDialog(null) },
    { label: "Counter", icon: "plus", run: () => openCounterDialog(null) },
  ]) }, ic("plus", 14), h("span", { class: "wide-only" }, "New"));
  return btn;
}

function page(s: TodayScreen): HTMLElement {
  return h("main", { class: view.editLayout ? "page editing" : "page", inert: view.drawer || !!view.dialog || !!view.expand },
    h("header", { class: "top" },
      h("div", { class: "brand" },
        h("span", { class: "wordmark" }, "NARAI"),
        h("span", { class: "date" }, fmtTop.format(parseIso(s.today.date))),
        h("span", { class: "mini mono", id: "mini-clock", "aria-hidden": "true" })),
      h("div", { class: "top-acts" },
        heroHidden(s) && h("button", { class: "btn", disabled: s.read_only && !s.focus, onclick: () => {
          if (!s.focus) startTimer();
          else void act(stopped(s.focus) ? "focus_resume" : "focus_pause");
        } }, !s.focus ? "Start lock-in" : stopped(s.focus) ? "Resume" : "Pause"),
        view.editLayout
          ? h("button", { class: "btn accent", onclick: () => { view.editLayout = false; render(); } }, "Done")
          : [
              !s.read_only && newMenu(),
              h("button", { class: "btn", title: "Move, resize and hide cards", "aria-label": "Edit layout", onclick: () => {
                const atTop = scrollY < 90;
                view.editLayout = true;
                render();
                if (atTop) scrollTo(0, 0); // show the first cards under the tray, not behind it
              } }, ic("grip", 14), h("span", { class: "wide-only" }, "Edit layout")),
            ],
        h("button", { class: "btn", "aria-label": "Open settings", onclick: () => { view.drawer = true; render(); } }, ic("gear"), h("span", { class: "wide-only" }, "Settings")))),
    healthBanner(s),
    view.editLayout && layoutTray(s),
    boardView(s));
}

/** Cards that scroll on their own (tasks): a re-render keeps where they were, so opening a task doesn't jump. */
const INNER_SCROLLERS = "#board .col-tasks .bcol, #board .col-tasks .xview, .bcol .dnd-list";

/** How to find the focused control again after the page is rebuilt. */
type FocusMark = { label: string | null; group: string | null; text: string; also: string | null };
function markFocus(): FocusMark | null {
  const el = document.activeElement;
  if (!(el instanceof HTMLElement) || el === document.body) return null;
  return {
    label: el.getAttribute("aria-label"),
    group: el.parentElement?.closest("[aria-label]")?.getAttribute("aria-label") ?? null,
    text: el.textContent?.trim() ?? "",
    also: el.dataset.focus ?? null,
  };
}
function restoreFocus(m: FocusMark | null): void {
  if (!m) return;
  const q = (sel: string): HTMLElement[] => [...document.querySelectorAll<HTMLElement>(sel)];
  const to = m.label
    ? q(`[aria-label="${CSS.escape(m.label)}"]`)[0]
    : q("#app button").find((b) => m.text !== "" && b.textContent?.trim() === m.text && (b.parentElement?.closest("[aria-label]")?.getAttribute("aria-label") ?? null) === m.group)
      // Start turns into Pause: the same place, another name.
      ?? (m.also ? q(`[data-focus="${m.also}"]`)[0] : undefined);
  to?.focus({ preventScroll: true });
}
/** What had the focus when Settings or a dialog opened, to go back to when it closes. */
let opener: FocusMark | null = null;

export function render(): void {
  if (dragging) return; // the dragstop save re-renders right after
  const s = screen;
  if (!s) return;
  closePop();
  const root = document.getElementById("app");
  if (!root) return;
  const snap = flipSnapshot();
  const anchor = pickAnchor();
  const restoreSideways = keepSideways();
  const y = scrollY;
  const focus = markFocus();
  const drawerScroll = document.querySelector(".drawer-body")?.scrollTop ?? 0;
  const innerScroll = [...document.querySelectorAll<HTMLElement>(INNER_SCROLLERS)].map((n) => n.scrollTop);
  const wasOpen = !!document.querySelector(".drawer, .dialog");

  const kids: Child[] =
    s.screen === "setup" ? [setupView(s.suggested)]
    : s.screen === "missing" ? [missingView(s.vault, s.reason)]
    : [
        page(s),
        h("div", { id: "live", class: "sr", "aria-live": "polite" }),
        h("div", { class: "root-drop", "data-bucket-drop": "" }, ic("folder", 15), "Drop here to move it to the top level"),
        view.drawer && settingsDrawer(s),
        cardPop(s), // before view.dialog, so a dialog opened from inside the pop-out stacks above it
        view.dialog,
      ];
  grid?.destroy(false);
  grid = null;
  root.replaceChildren(...(kids.flat(Infinity as 1) as (Node | string | false | null | undefined)[]).filter((k): k is Node | string => !!k));
  // Born stuck when scrolled: set before the first layout below, or the header fades in its background (#60).
  document.querySelector(".top")?.classList.toggle("stuck", y > 8);
  mountGrid(); // before anything below measures positions
  fitCards();
  watchCards();
  restorePillToast();

  // A settings change re-renders the drawer: keep its scroll and don't replay the slide-in.
  const body = document.querySelector(".drawer-body");
  if (body) body.scrollTop = drawerScroll;
  if (wasOpen) document.querySelectorAll<HTMLElement>(".drawer, .dialog, .scrim").forEach((n) => (n.style.animation = "none"));
  scrollTo(0, y);
  document.querySelectorAll<HTMLElement>(INNER_SCROLLERS).forEach((n, i) => { n.scrollTop = innerScroll[i] ?? 0; });
  restoreSideways({ millerEnd: view.millerEnd });
  view.millerEnd = false;
  // Fill the clocks first: an empty clock is shorter, and anchoring before it grows would drift.
  paintClocks();
  layoutSegs();
  keepAnchor(anchor);
  const overlay = [...document.querySelectorAll<HTMLElement>(".drawer, .dialog")].pop(); // before afterRender adds a fading copy of a closed one
  afterRender(snap);
  if (overlay && !wasOpen) {
    opener = focus;
    overlay.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
  } else if (!overlay && wasOpen) restoreFocus(opener);
  else restoreFocus(focus);
}

/** Tell screen readers something that has no other visible change. */
export function announce(msg: string): void {
  setTimeout(() => {
    const l = document.getElementById("live");
    if (l) l.textContent = msg;
  }, 60);
}

/** Two soft notes, made on the spot, so no sound file ships with the app. */
export function chime(): void {
  try {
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
  } catch {
    // no audio device: the toast still shows
  }
}
