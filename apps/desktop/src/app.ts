// Shared state and the render loop. The Screen comes from Rust; everything else here is view state.
// Other modules import from this file; it imports the tiles, so keep module top levels free of calls
// into it (the cycle is fine as long as bindings are only used inside functions).
import { keepTyping } from "./ui/typing.js";
import { h, ic, type Child } from "./ui/dom.js";
import { fmtDue, hm, parseIso } from "./ui/fmt.js";
import { afterRender, flipSnapshot, keepSideways, layoutSegs, requestSwap } from "./ui/motion.js";
import { isDragging } from "./ui/drag.js";
import { closePop, isPopOpen, menu, oncePopClosed } from "./ui/pop.js";
import { configureToasts, restorePillToast, toast } from "./ui/toast.js";
import type { PanelId, Screen, TodayScreen } from "./types.js";
import { anchorFocus, hero, paintClocks } from "./tiles/hero.js";
import { habitsTile, openHabitDialog, refreshList } from "./tiles/habits.js";
import { counterStrip, openCounterDialog } from "./tiles/counter.js";
import { tasksTile } from "./tiles/tasks.js";
import { linkFolder } from "./tiles/tasks-parts.js";
import { settingsPane, TEXT_SIZES } from "./settings.js";
import { applyFit, chips, closePanel, glide, isRaised, openPanel, panelView, placePanel, raise, sheet, shelfSnapshot } from "./shelf.js";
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
  tagFilter: string[];
  boardNest: "inside" | "columns";
  gridWeeks: 12 | 26 | 52;
  consView: string;
  sessSort: "latest" | "longest";
  folds: string[];
  at: string;
}
const UI_DEFAULTS: UiState = { taskView: "board", taskGroup: "bucket", bucketFilter: [], tagFilter: [], boardNest: "inside", gridWeeks: 52, consView: "all", sessSort: "latest", folds: [], at: "" };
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

/** What can be open over the page, one at a time. */
export type Panel = PanelId | "layout" | "timer" | "habits" | `counter:${string}`;

/** Transient view state that is not worth remembering. */
export const view: {
  drawer: boolean;
  /** The open modal dialog's nodes, kept so a re-render never wipes what is being typed. */
  dialog: Node[] | null;
  /** Set when the folder column view should scroll to its end on the next paint. */
  millerEnd: boolean;
  panel: Panel | null;
} = { drawer: false, dialog: null, millerEnd: false, panel: null };

// ---------- commands ----------
/** Run a command that answers with a Screen. On failure: an error toast, then the latest state. */
export async function act(cmd: string, args?: Record<string, unknown>, unasked = false): Promise<boolean> {
  try {
    show(await invoke<Screen>(cmd, args), unasked);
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

/** True while something is open or being dragged; the refresh then comes right after it. */
function held(): boolean {
  if (isPopOpen()) oncePopClosed(refreshScreen);
  else if (isDragging()) document.addEventListener("dragdone", refreshScreen, { once: true });
  else return false;
  return true;
}
export const fetchScreen = (): Promise<void> => invoke<Screen>("screen").then(async (s) => { await refreshList(); return s; }).then((s) => { if (!held()) show(s, true); }, (e) => toast({ kind: "err", title: String(e) }));

/** A refresh nobody asked for (the minute timer, another window). It waits for an open question or picker. */
export function refreshScreen(): void {
  if (!held()) void fetchScreen();
}

/** `unasked`: the redraw is not the answer to something the user did here. */
export function show(s: Screen, unasked = false): void {
  const fresh = s !== screen;
  screen = s;
  if (s.screen === "today") {
    configureToasts(s.prefs.toasts, s.prefs.toast_seconds, false);
    if (fresh) anchorFocus(s);
  }
  render(unasked);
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
    lines.push(`Ticked lines that match no habit: ${s.today.orphans.slice(0, 4).map((o) => `${o.text} (${short.format(parseIso(o.date))})`).join(", ")}${s.today.orphans.length > 4 ? `, and ${s.today.orphans.length - 4} more` : ""}`);
  }
  if (!lines.length) return null;
  return h("aside", { class: "health", role: "status" },
    h("ul", {}, lines.map((l) => h("li", {}, l))),
    h("button", { class: "btn sm", onclick: () => void invoke("open_vault") }, "Open folder"));
}

/** Sessions a crash cut off, each with its question (#81). */
function cutOffBanner(s: TodayScreen): HTMLElement[] {
  return s.prefs.interrupted_sessions.map((c) => {
    const answer = (log: boolean) => (): void => void once("cut-off", async () => {
      if ((await act("focus_interrupted", { session: c, log })) && log) toast({ kind: "ok", title: `Logged ${hm(c.minutes)}`, body: c.label ?? "" });
    });
    const when = [c.date !== s.today.date && `on ${fmtDue.format(parseIso(c.date))}`, c.start && `from ${c.start}`].filter(Boolean).join(" ");
    return h("aside", { class: "health", role: "group", "aria-label": "Unfinished session" },
      h("p", {}, `Narai closed before this session was logged: ${hm(c.minutes)}${c.label ? ` on “${c.label}”` : ""}${when ? `, ${when}` : ""}.`),
      h("span", { class: "health-acts" },
        h("button", { class: "btn sm", onclick: answer(false) }, "Throw away"),
        h("button", { class: "btn sm accent", onclick: answer(true) }, `Log ${hm(c.minutes)}`)));
  });
}

// Esc closes Settings wherever the focus is. An open question or a box being typed in takes Esc first.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !view.drawer || view.dialog || isPopOpen()) return;
  view.drawer = false;
  render();
});

// Then Esc closes the open panel, and last lowers a raised sheet.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || view.drawer || view.dialog || isPopOpen() || e.defaultPrevented) return;
  if (view.panel) closePanel();
  else if (isRaised() && !(e.target instanceof Element && e.target.closest("input, textarea"))) raise(false);
});

// Ctrl with plus, minus or 0 sizes this window. Caught on the way down, so typing boxes and popovers cannot swallow it.
let wantedSize: number | null = null; // asked for but not yet answered: the next press steps from here
let sizing = 0;
document.addEventListener("keydown", (e) => {
  if (!e.ctrlKey || e.altKey || e.metaKey) return; // AltGr is Ctrl+Alt
  if (e.target instanceof HTMLElement && "shortcut" in e.target.dataset) return; // a box that is binding keys
  const step = e.key === "+" || e.key === "=" || e.code === "NumpadAdd" ? 1
    : e.key === "-" || e.key === "_" || e.code === "NumpadSubtract" ? -1
    : e.key === "0" || e.code === "Numpad0" ? 0
    : null;
  if (step === null) return;
  e.preventDefault();
  const s = today();
  if (!s) return;
  const from = wantedSize ?? s.prefs.text_size;
  const at = (TEXT_SIZES as readonly number[]).indexOf(from);
  const value = step === 0 ? 100 : TEXT_SIZES[Math.max(0, Math.min(TEXT_SIZES.length - 1, at + step))]!;
  if (value === from) return;
  wantedSize = value;
  sizing++;
  void act("set_preference", { key: "text_size", value }, true).then((ok) => {
    if (!--sizing) wantedSize = null;
    if (ok) announce(`Text size ${value}%`);
  });
}, true);

/** "+ New": the things that can be added, in one place that is always on screen. */
function newMenu(): HTMLElement {
  const btn = h("button", { class: "btn icon", type: "button", "aria-label": "New", title: "New task, habit or counter", "aria-haspopup": "menu", onclick: () => menu(btn, "New", [
    { label: "Task", icon: "check", run: () => {
      const box = document.querySelector<HTMLInputElement>("input[aria-label='New task']");
      if (!box) return;
      box.scrollIntoView({ block: "center" });
      box.focus();
    } },
    { label: "Habit", icon: "reset", run: () => openHabitDialog(null) },
    { label: "Counter", icon: "plus", run: () => openCounterDialog(null) },
    { label: "Link a folder…", icon: "link", run: () => void linkFolder("button[aria-label='New']") },
  ]) }, ic("plus"));
  return btn;
}

function page(s: TodayScreen): HTMLElement {
  return h("main", { class: "page", "data-keep": "page", inert: view.drawer || !!view.dialog },
    h("header", { class: "top" },
      h("span", { class: "wordmark" }, "Narai"),
      h("span", { class: "grow" }),
      chips(s),
      !s.read_only && newMenu(),
      h("button", { class: "btn icon", type: "button", "data-chip": "layout", "aria-expanded": String(view.panel === "layout"), "aria-label": "Layout", title: "Layout", onclick: () => openPanel("layout") }, ic("layout")),
      h("button", { class: "btn icon", type: "button", "aria-label": "Settings", title: "Settings", onclick: () => { view.panel = null; view.drawer = true; render(); } }, ic("gear"))),
    hero(s),
    sheet(s, [cutOffBanner(s), healthBanner(s)], habitsTile(s), tasksTile(s), counterStrip(s)),
    panelView(s));
}

/** Parts that scroll on their own keep their place through a redraw, found again by `data-keep` or by order. */
const SCROLLERS = "[data-keep], .bcol, .bcol .dnd-list, .xview, .mcol, .ptree";
const scrollKeys = (): [string, HTMLElement][] => [...document.querySelectorAll<HTMLElement>(SCROLLERS)].map((n, i) => [n.dataset.keep ?? n.dataset.flip ?? `${n.className} ${i}`, n]);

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
  const hit = m.label
    ? q(`[aria-label="${CSS.escape(m.label)}"]`)[0]
    : q("#app button").find((b) => m.text !== "" && b.textContent?.trim() === m.text && (b.parentElement?.closest("[aria-label]")?.getAttribute("aria-label") ?? null) === m.group)
      // Start turns into Pause: the same place, another name.
      ?? (m.also ? q(`[data-focus="${m.also}"]`)[0] : undefined);
  // A button that just disabled itself cannot take the focus: its neighbour with the same mark does.
  const to = hit?.matches(":disabled") ? q(`[data-focus="${m.also}"]:not(:disabled)`)[0] : hit;
  to?.focus({ preventScroll: true });
}
/** What had the focus when Settings or a dialog opened, to go back to when it closes. */
let opener: FocusMark | null = null;

export function render(unasked = false): void {
  const s = screen;
  if (!s) return;
  closePop();
  const root = document.getElementById("app");
  if (!root) return;
  const typing = unasked ? keepTyping() : null;
  const snap = flipSnapshot();
  const was = shelfSnapshot();
  const panelWas = document.querySelector(".panel")?.className;
  const restoreSideways = keepSideways();
  const focus = markFocus();
  const scrolled = new Map(scrollKeys().map(([k, n]) => [k, [n.scrollLeft, n.scrollTop] as const]));
  const wasOpen = !!document.querySelector(".prefs, .dialog");

  const kids: Child[] =
    s.screen === "setup" ? [setupView(s.suggested)]
    : s.screen === "missing" ? [missingView(s.vault, s.reason)]
    : [
        page(s),
        h("div", { id: "live", class: "sr", "aria-live": "polite" }),
        h("div", { class: "root-drop", "data-bucket-drop": "" }, ic("folder", 15), "Drop here to move it to the top level"),
        view.drawer && settingsPane(s),
        view.dialog,
      ];
  root.replaceChildren(...(kids.flat(Infinity as 1) as (Node | string | false | null | undefined)[]).filter((k): k is Node | string => !!k));
  applyFit();
  restorePillToast();

  // A settings change redraws the pane: don't replay its entrance.
  if (wasOpen) document.querySelectorAll<HTMLElement>(".prefs, .dialog, .scrim").forEach((n) => (n.style.animation = "none"));
  const panel = document.querySelector<HTMLElement>(".panel");
  if (panel && panel.className === panelWas) panel.style.animation = "none"; // the same panel, redrawn
  scrollKeys().forEach(([k, n]) => {
    const at = scrolled.get(k);
    if (at) [n.scrollLeft, n.scrollTop] = at;
  });
  restoreSideways({ millerEnd: view.millerEnd });
  view.millerEnd = false;
  paintClocks();
  layoutSegs();
  placePanel(); // now that it has its final size
  glide(was);
  const overlay = [...document.querySelectorAll<HTMLElement>(".prefs, .dialog")].pop(); // before afterRender adds a fading copy of a closed one
  afterRender(snap);
  if (overlay && !wasOpen) {
    opener = focus;
    overlay.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
  } else if (!overlay && wasOpen) restoreFocus(opener);
  else restoreFocus(focus);
  typing?.();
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
