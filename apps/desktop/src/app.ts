// Shared state and the render loop. The Screen comes from Rust; everything else here is view state.
// Other modules import from this file; it imports the tiles, so keep module top levels free of calls
// into it (the cycle is fine as long as bindings are only used inside functions).
import { h, ic, type Child } from "./ui/dom.js";
import { fmtTop, parseIso } from "./ui/fmt.js";
import { afterRender, flipSnapshot, keepAnchor, keepSideways, layoutSegs, pickAnchor, requestSwap } from "./ui/motion.js";
import { closePop } from "./ui/pop.js";
import { configureToasts, restorePillToast, toast } from "./ui/toast.js";
import type { Prefs, Screen, TodayScreen } from "./types.js";
import { anchorFocus, floatingPill, heroTile, paintClocks, sideTiles, startTimer, stopped } from "./tiles/hero.js";
import { habitsTile } from "./tiles/habits.js";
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
const UI_DEFAULTS: UiState = { taskView: "board", taskGroup: "bucket", bucketFilter: [], boardNest: "inside", gridWeeks: 26, consView: "all", sessSort: "latest", folds: [], at: "" };
export const ui: UiState = { ...UI_DEFAULTS };
try {
  Object.assign(ui, JSON.parse(localStorage.getItem("keel-ui") ?? "{}"));
} catch {
  // storage unavailable or corrupt: keep the defaults
}
export function saveUi(): void {
  try {
    localStorage.setItem("keel-ui", JSON.stringify(ui));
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
} = { drawer: false, dialog: null, millerEnd: false };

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

export const fetchScreen = (): Promise<void> => invoke<Screen>("screen").then(show, (e) => toast({ kind: "err", title: String(e) }));

export function setClockSize(size: number): void {
  document.documentElement.style.setProperty("--clock-size", String(size / 100));
}

export function show(s: Screen): void {
  const fresh = s !== screen;
  screen = s;
  if (s.screen === "today") {
    configureToasts(s.prefs.toasts, s.prefs.toast_seconds, s.prefs.floating_timer);
    setClockSize(s.prefs.clock_size);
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
  if (s.read_only) lines.push("This vault was written by a newer Keel. This version only reads it.");
  if (s.conflicts.length) lines.push(`Sync conflict copies to review: ${s.conflicts.join(", ")}`);
  if (s.unreadable.length) lines.push(`Damaged files Keel will not touch: ${s.unreadable.join(", ")}`);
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

const heroHidden = (s: TodayScreen): boolean => s.prefs.layout.some((r) => r.row === "hero" && !r.visible);

const ROW_TILES: Record<Prefs["layout"][number]["row"], (s: TodayScreen) => Child[]> = {
  hero: (s) => [heroTile(s), sideTiles(s)],
  work: (s) => [habitsTile(s), calendarTile(s), eventsTile(s), tasksTile(s)],
  rhythm: (s) => [rhythmTile(s), sessionsTile(s)],
  consistency: (s) => [consistencyTile(s)],
};

function page(s: TodayScreen): HTMLElement {
  return h("main", { class: "page" },
    h("header", { class: "top" },
      h("div", { class: "brand" },
        h("span", { class: "wordmark" }, "KEEL"),
        h("span", { class: "date" }, fmtTop.format(parseIso(s.today.date))),
        h("span", { class: "mini mono", id: "mini-clock", "aria-hidden": "true" })),
      h("div", { style: "display:flex;gap:8px" },
        heroHidden(s) && h("button", { class: "btn", disabled: s.read_only && !s.focus, onclick: () => {
          if (!s.focus) startTimer();
          else void act(stopped(s.focus) ? "focus_resume" : "focus_pause");
        } }, !s.focus ? "Start lock-in" : stopped(s.focus) ? "Resume" : "Pause"),
        h("button", { class: "btn", onclick: () => { view.drawer = true; render(); } }, ic("gear"), "Settings"))),
    healthBanner(s),
    // Board mode: the tasks tile needs the full width, so it sits below habits and the calendar.
    h("div", { class: "grid boardmode" },
      s.prefs.layout.filter((r) => r.visible).map((r) => ROW_TILES[r.row](s))));
}

export function render(): void {
  const s = screen;
  if (!s) return;
  closePop();
  const root = document.getElementById("app");
  if (!root) return;
  const snap = flipSnapshot();
  const anchor = pickAnchor();
  const restoreSideways = keepSideways();
  const y = scrollY;
  const focusId = document.activeElement?.getAttribute("aria-label");
  const drawerScroll = document.querySelector(".drawer-body")?.scrollTop ?? 0;
  const wasOpen = !!document.querySelector(".drawer, .dialog");

  const kids: Child[] =
    s.screen === "setup" ? [setupView(s.suggested)]
    : s.screen === "missing" ? [missingView(s.vault, s.reason)]
    : [
        page(s),
        h("div", { id: "live", class: "sr", "aria-live": "polite" }),
        h("div", { class: "root-drop", "data-bucket-drop": "" }, ic("folder", 15), "Drop here to move it to the top level"),
        s.prefs.floating_timer && floatingPill(s),
        view.drawer && settingsDrawer(s),
        view.dialog,
      ];
  root.replaceChildren(...(kids.flat(Infinity as 1) as (Node | string | false | null | undefined)[]).filter((k): k is Node | string => !!k));
  restorePillToast();

  // A settings change re-renders the drawer: keep its scroll and don't replay the slide-in.
  const body = document.querySelector(".drawer-body");
  if (body) body.scrollTop = drawerScroll;
  if (wasOpen) document.querySelectorAll<HTMLElement>(".drawer, .dialog, .scrim").forEach((n) => (n.style.animation = "none"));
  scrollTo(0, y);
  restoreSideways({ millerEnd: view.millerEnd });
  view.millerEnd = false;
  // Fill the clocks first: an empty clock is shorter, and anchoring before it grows would drift.
  paintClocks();
  layoutSegs();
  keepAnchor(anchor);
  afterRender(snap);
  if (focusId) document.querySelector<HTMLElement>(`[aria-label="${CSS.escape(focusId)}"]`)?.focus({ preventScroll: true });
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
