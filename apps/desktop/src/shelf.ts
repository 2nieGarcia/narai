// The main screen's arrangement: a clock on the painting, one glass sheet under it for what grows
// (habits, tasks, counters), and small panels (calendar, time, year) that are a header button until
// they are pinned beside the clock. The choices are saved as the `shelf` preference.
import { act, render, today, ui, view, type Panel } from "./app.js";
import { h, ic, type Child } from "./ui/dom.js";
import { setSky, wake } from "./ui/glass.js";
import { layoutSegs, motion } from "./ui/motion.js";
import { isPopOpen } from "./ui/pop.js";
import { toast } from "./ui/toast.js";
import type { PanelId, Shelf, TodayScreen } from "./types.js";
import { calendarTile, weekStrip } from "./tiles/calendar.js";
import { consistencyTile, miniYear, monthRate } from "./tiles/consistency.js";
import { counterBoard, counterTile, openCounterDialog } from "./tiles/counter.js";
import { eventsTile } from "./tiles/eventsTile.js";
import { goalTile, timerOptions } from "./tiles/hero.js";
import { habitsMonth } from "./tiles/habits.js";
import { live } from "./tiles/history.js";
import { rhythmTile, weekBars, weekMinutes } from "./tiles/rhythm.js";
import { sessionsTile } from "./tiles/sessions.js";
import { fmtTop, parseIso } from "./ui/fmt.js";

export const PANELS: Record<PanelId, string> = { calendar: "Calendar", time: "Time", year: "Year", counters: "Counters" };
/** The panels that never grow; only these can sit beside the clock. */
const SMALL = ["calendar", "time", "year"] as const;
const DEFAULT: Shelf = { clock: "left", sheet: 70, side: "left", wide: false, fold: true, calendar: "chip", time: "chip", year: "chip", counters: "pin" };
const PRESETS: { id: string; name: string; shelf: Shelf }[] = [
  { id: "shelf", name: "Shelf", shelf: DEFAULT },
  { id: "centre", name: "Centre", shelf: { ...DEFAULT, clock: "center", sheet: 65 } },
  { id: "corner", name: "Corner", shelf: { ...DEFAULT, calendar: "pin", time: "pin" } },
  { id: "rise", name: "Rise", shelf: { ...DEFAULT, clock: "center", sheet: 46 } },
];
const LOW = 42;
const HIGH = 88;
const clamp = (v: number, a: number, z: number): number => Math.max(a, Math.min(z, v));

// ---------- how the height is shared ----------
export interface Fit {
  /** Sheet height and digit size, in rem. */
  sheet: number;
  digits: number;
  /** slim: one row under a tall sheet. side: controls beside the clock. stack: controls under it. */
  mode: "slim" | "side" | "stack";
  /** How many of the pinned panels fit beside the clock; the rest are header buttons for now. */
  pins: number;
}
/** The narrowest the row under the clock (what, bucket, Start, length) stays usable, in rem. */
const CONTROLS = 34;
/** Share a window of w by h rem between the clock and a sheet of `percent` height. */
export function fit(shelf: Shelf, percent: number, w: number, h: number): Fit {
  const stage = h - 4.4; // header, gap and bottom margin
  const free = stage * (1 - percent / 100) - 0.9;
  const widths = SMALL.filter((k) => shelf[k] === "pin").map((k) => (k === "calendar" ? 15.7 : 13.7));
  const sum = (a: number[]): number => a.reduce((x, y) => x + y, 0);
  /** Width left for the clock with the first n pins. A centred clock keeps both sides equal. */
  const room = (n: number): number => {
    const w0 = widths.slice(0, n);
    return shelf.clock === "center" ? w - 2.8 - 2 * Math.max(sum(w0.filter((_, i) => i % 2 === 0)), sum(w0.filter((_, i) => i % 2))) : w - 3.6 - sum(w0);
  };
  let pins = widths.length;
  while (pins > 0 && room(pins) < CONTROLS) pins--;
  const sheet = (stage * percent) / 100;
  if (free < 7.4) return { sheet, pins: 0, mode: "slim", digits: clamp(Math.min(3.5, free - 0.5), 2.4, 12) };
  if (shelf.clock !== "center" && !pins) return { sheet, pins, mode: "side", digits: clamp(Math.min(free - 2.3, (w - 45) / 4.1, 8.4), 2.4, 12) };
  return { sheet, pins, mode: "stack", digits: clamp(Math.min(free - 5.3, (room(pins) - 2) / 4.1, 12), 2.4, 12) };
}

/** The sheet is raised over the clock for now; the saved height stays what it was. */
let up = false;
/** The height under the pointer or the slider, not saved yet. */
let trying: number | null = null;
const root = document.documentElement;
const rem = (): number => parseFloat(getComputedStyle(root).fontSize);
const height = (s: TodayScreen): number => trying ?? (up ? HIGH : s.prefs.shelf.sheet);

/** Size the clock and the sheet to the window. Runs after a render, on resize and while dragging. */
export function applyFit(): void {
  const s = today();
  root.classList.toggle("wide", !!s && innerWidth >= 1560 && innerHeight > 760);
  root.classList.toggle("narrow", innerWidth < 1000);
  const hero = document.querySelector<HTMLElement>(".hero");
  if (!s || !hero) {
    setSky({ horizon: 0.24, calm: true });
    return;
  }
  const f = fit(s.prefs.shelf, height(s), innerWidth / rem(), innerHeight / rem());
  root.style.setProperty("--sheet", `${f.sheet}rem`);
  root.style.setProperty("--digits", `${f.digits}rem`);
  root.dataset.fit = f.mode;
  SMALL.filter((k) => s.prefs.shelf[k] === "pin").forEach((k, i) => {
    const shown = root.classList.contains("narrow") || i < f.pins;
    document.querySelector<HTMLElement>(`[data-pin="${k}"]`)?.toggleAttribute("hidden", !shown);
    document.querySelector<HTMLElement>(`[data-chip="${k}"]`)?.toggleAttribute("hidden", shown);
  });
  const handle = document.querySelector<HTMLElement>(".handle");
  handle?.setAttribute("aria-valuenow", String(Math.round(height(s))));
  setSky({ horizon: clamp(0.56 + (height(s) / 100 - 0.46) * 0.72, 0.5, 0.84), calm: false });
}
addEventListener("resize", () => {
  applyFit();
  layoutSegs();
  placePanel(); // a zoom can report its new size after the redraw
});

/** Raise the sheet over the clock, or put it back. */
export function raise(to = !up): void {
  if (up === to) return;
  up = to;
  applyFit(); // the CSS eases the sheet and the digits
}
export const isRaised = (): boolean => up;

// ---------- saving ----------
const save = (change: Partial<Shelf>): Promise<boolean> => {
  const s = today();
  return s ? act("set_preference", { key: "shelf", value: { ...s.prefs.shelf, ...change } }) : Promise.resolve(false);
};
const saveSheet = (percent: number): void => {
  // Close to a preset's height counts as that height.
  const near = [46, 65, 70, HIGH].find((x) => Math.abs(x - percent) < 2);
  up = false;
  trying = near ?? Math.round(percent);
  void save({ sheet: trying }).then(() => {
    trying = null;
    applyFit();
  });
};
function place(id: PanelId, where: Shelf[PanelId]): void {
  const s = today();
  if (!s) return;
  const before = s.prefs.shelf[id];
  view.panel = null;
  if (where === "pin") up = false;
  void save({ [id]: where }).then((ok) => {
    if (!ok) return;
    if (where === "off") toast({ kind: "info", title: `${PANELS[id]} hidden`, body: "Layout, in the header, turns it back on.", undo: () => void save({ [id]: before }) });
    else document.querySelector<HTMLElement>(where === "chip" ? `[data-chip="${id}"]` : `[data-pin="${id}"] button`)?.focus({ preventScroll: true });
  });
}

// ---------- the handle and the wheel ----------
function handle(s: TodayScreen): HTMLElement {
  const step = (d: number): void => saveSheet(clamp(height(s) + d, LOW, HIGH));
  let from: { y: number; percent: number } | null = null;
  let moved = false;
  const el = h("button", {
    class: "handle", type: "button", role: "slider", "aria-orientation": "vertical", "aria-label": "Height of the sheet", title: "Drag to set the height, click to raise or lower",
    "aria-valuemin": String(LOW), "aria-valuemax": String(HIGH), "aria-valuenow": String(Math.round(height(s))),
    onclick: () => { if (!moved) raise(); },
    onkeydown: (e: KeyboardEvent) => {
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      step(e.key === "ArrowUp" ? 4 : -4);
    },
    onpointerdown: (e: PointerEvent) => {
      moved = false;
      if (e.button) return;
      from = { y: e.clientY, percent: height(s) };
      // On the window, not the handle: a refresh in the middle of the drag replaces the handle.
      addEventListener("pointermove", drag);
      addEventListener("pointerup", drop);
      addEventListener("pointercancel", drop);
    },
  }, h("i"));
  const drag = (e: PointerEvent): void => {
    if (!from || (!moved && Math.abs(e.clientY - from.y) < 5)) return;
    moved = true;
    root.classList.add("sizing");
    trying = clamp(from.percent - ((e.clientY - from.y) / (innerHeight - 4.4 * rem())) * 100, LOW, HIGH);
    applyFit();
  };
  const drop = (): void => {
    removeEventListener("pointermove", drag);
    removeEventListener("pointerup", drop);
    removeEventListener("pointercancel", drop);
    from = null;
    root.classList.remove("sizing");
    if (moved && trying !== null) saveSheet(trying);
  };
  return el;
}

let wheelAt = 0;
document.addEventListener("wheel", (e) => {
  const t = e.target;
  if (!(t instanceof Element) || !t.closest(".page") || e.ctrlKey || Math.abs(e.deltaY) < 12 || root.classList.contains("narrow") || isPopOpen() || view.panel) return;
  // A strip that only scrolls sideways takes the wheel, unless something inside scrolls down first.
  for (let n: Element | null = t; n && !n.classList.contains("page"); n = n.parentElement) {
    const oy = getComputedStyle(n).overflowY;
    if ((oy === "auto" || oy === "scroll") && n.scrollHeight > n.clientHeight + 2) return;
    if (n.matches(".board, .strip-row, .miller") && n.scrollWidth > n.clientWidth + 2) {
      n.scrollBy({ left: e.deltaY });
      return;
    }
  }
  const s = today();
  if (!s || performance.now() < wheelAt || e.deltaY > 0 === up || (e.deltaY > 0 && s.prefs.shelf.sheet >= HIGH)) return;
  wheelAt = performance.now() + 700;
  raise();
}, { passive: true });

// A task opens to its steps and date: a low sheet rises to make room.
document.addEventListener("click", () => requestAnimationFrame(() => {
  const open = document.querySelector<HTMLElement>(".board .tcard.open");
  const box = open?.closest<HTMLElement>(".bcol");
  if (!open || !box || root.classList.contains("narrow")) return;
  if (box.clientHeight < 15 * rem()) raise(true);
}));

// ---------- header buttons and pinned panels ----------
const chipText: Record<PanelId, (s: TodayScreen) => Child> = {
  calendar: (s) => fmtTop.format(parseIso(s.today.date)),
  time: (s) => ["Time ", h("b", {}, `${Math.floor(weekMinutes(s) / 60)} h`)],
  year: (s) => live("span", () => ["Year ", h("b", {}, `${monthRate(s)}%`)]),
  counters: (s) => ["Counters ", h("b", {}, String(s.today.counters.length))],
};
/** A pinned panel also has a button, shown by applyFit only while there is no room for the panel. */
export function chips(s: TodayScreen): HTMLElement {
  const ids = (Object.keys(PANELS) as PanelId[]).filter((id) => s.prefs.shelf[id] === "chip" || (s.prefs.shelf[id] === "pin" && id !== "counters"));
  return h("nav", { class: "chips-top", "aria-label": "Panels" }, ids.map((id) => h("button", {
    type: "button", "data-chip": id, "aria-expanded": String(view.panel === id), title: `Open ${PANELS[id]}`,
    onclick: () => openPanel(id),
  }, chipText[id](s))));
}
export function openPanel(p: Panel): void {
  view.panel = view.panel === p ? null : p;
  render();
  if (view.panel) document.querySelector<HTMLElement>(".panel .panel-x")?.focus({ preventScroll: true });
}

function pinned(s: TodayScreen, id: (typeof SMALL)[number]): HTMLElement {
  const body = id === "calendar" ? weekStrip(s) : id === "time" ? weekBars(s) : live("div", () => [miniYear(s)]);
  const note = id === "time" ? `${Math.floor(weekMinutes(s) / 60)} h in 7 days` : id === "calendar" ? fmtTop.format(parseIso(s.today.date)) : live("span", () => [`${monthRate(s)}%`]);
  return h("section", { class: `pin pin-${id}`, "data-glass": "", "data-pin": id, "data-move": `pin-${id}`, "aria-label": PANELS[id] },
    h("header", {},
      h("button", { class: "pin-title", type: "button", title: `Open ${PANELS[id]}`, onclick: () => openPanel(id) }, PANELS[id]),
      h("small", {}, note),
      h("button", { class: "btn icon pin-min", type: "button", "aria-label": `Minimise ${PANELS[id]}`, title: "Back to a button", onclick: () => place(id, "chip") }, ic("minus", 14))),
    body);
}
/** The pinned panels left and right of the clock. */
export function pins(s: TodayScreen, side: "left" | "right"): HTMLElement {
  const all = SMALL.filter((k) => s.prefs.shelf[k] === "pin");
  const left = s.prefs.shelf.clock === "right" ? all : s.prefs.shelf.clock === "center" ? all.filter((_, i) => i % 2 === 0) : [];
  return h("div", { class: `pins pins-${side}` }, all.filter((k) => left.includes(k) === (side === "left")).map((k) => pinned(s, k)));
}

/** The glass sheet: habits and tasks side by side, counters in one row under them. */
export function sheet(s: TodayScreen, banner: Child, habits: HTMLElement, tasks: HTMLElement, counters: Child): HTMLElement {
  const v = s.prefs.shelf;
  return h("div", { class: "sheet", "data-glass": "", "data-move": "sheet" },
    handle(s), banner,
    h("div", { class: `sheet-main habits-${v.side} ${v.wide ? "two" : ""}` }, habits, tasks),
    counters);
}

// ---------- the open panel ----------
const titles = (s: TodayScreen, p: Panel): string =>
  p === "layout" ? "Layout" : p === "timer" ? "Timer" : p === "habits" ? "Habits this month"
  : p.startsWith("counter:") ? s.today.counters.find((c) => c.slug === p.slice(8))?.name ?? "" : PANELS[p as PanelId];

function panelBody(s: TodayScreen, p: Panel): Child {
  if (p === "layout") return layoutChoices(s);
  if (p === "timer") return timerOptions(s);
  if (p === "habits") return habitsMonth(s);
  if (p === "calendar") return [calendarTile(s), eventsTile(s)];
  if (p === "time") return [goalTile(s), weekBars(s), sessionsTile(s), rhythmTile(s)];
  if (p === "year") return consistencyTile(s);
  if (p === "counters") return counterBoard(s);
  const c = s.today.counters.find((x) => x.slug === p.slice(8));
  return c ? counterTile(s, c) : null;
}
export function closePanel(): void {
  const was = view.panel;
  if (!was) return;
  view.panel = null;
  render();
  document.querySelector<HTMLElement>(`[data-chip="${was}"], [data-opens="${was}"]`)?.focus({ preventScroll: true });
}
export function panelView(s: TodayScreen): HTMLElement | null {
  const p = view.panel;
  if (!p) return null;
  const title = titles(s, p);
  if (!title) {
    view.panel = null; // its counter is gone
    return null;
  }
  const kind = p.startsWith("counter:") ? "counter" : p;
  const saved = p in PANELS ? s.prefs.shelf[p as PanelId] : null;
  return h("section", { class: `panel panel-${kind}`, role: "dialog", "aria-label": title },
    h("header", {},
      h("h2", {}, title),
      saved && saved !== "pin" && h("button", { class: "btn ghost sm", type: "button", onclick: () => place(p as PanelId, "pin") }, "Pin"),
      saved && h("button", { class: "btn ghost sm", type: "button", onclick: () => place(p as PanelId, "off") }, "Hide"),
      p === "layout" && h("button", { class: "btn ghost sm", type: "button", onclick: reset }, "Reset"),
      h("button", { class: "btn icon panel-x", type: "button", "aria-label": `Close ${title}`, onclick: closePanel }, ic("x"))),
    h("div", { class: "panel-body", "data-keep": "panel" }, panelBody(s, p)));
}
/** The timer panel opens at its own button; the others hang from the header by CSS. */
export function placePanel(): void {
  const el = document.querySelector<HTMLElement>(".panel-timer, .panel-counter");
  const at = document.querySelector<HTMLElement>(`[data-opens="${view.panel}"]`)?.getBoundingClientRect();
  if (!el || !at) return;
  const under = at.bottom + 8;
  const top = under + el.offsetHeight < innerHeight - 8 ? under : Math.max(8, at.top - 8 - el.offsetHeight);
  el.style.top = `${top}px`;
  if (root.classList.contains("narrow")) return; // full width there
  el.style.left = `${clamp(at.left, 8, innerWidth - el.offsetWidth - 8)}px`;
  el.style.right = "auto";
}
document.addEventListener("pointerdown", (e) => {
  const t = e.target;
  if (!view.panel || view.dialog || !(t instanceof Element)) return;
  if (t.closest(".panel, .pop, .bt-pop, .toasts, .dialog, .scrim, [data-chip], [data-opens]")) return;
  // After this press has done its own work, or the redraw would take its target away.
  addEventListener("click", (c) => { if (view.panel && !view.dialog && !view.drawer && !(c.target as Element).closest(".panel")) closePanel(); }, { once: true });
}, true);

// ---------- choices ----------
function reset(): void {
  const s = today();
  if (!s) return;
  const before = s.prefs.shelf;
  up = false;
  void save(DEFAULT).then((ok) => ok && toast({ kind: "ok", title: "Layout reset", undo: () => void save(before) }));
}
/** The same choices in the Layout panel and in Settings. */
export function layoutChoices(s: TodayScreen): Child[] {
  const v = s.prefs.shelf;
  const same = (a: Shelf): boolean => (Object.keys(DEFAULT) as (keyof Shelf)[]).every((k) => a[k] === v[k]);
  const seg = <K extends keyof Shelf>(key: K, label: string, opts: [Shelf[K], string][]) =>
    h("div", { class: "choice" }, h("span", {}, label), h("div", { class: "seg", role: "group", "aria-label": label },
      opts.map(([value, text]) => h("button", { type: "button", "aria-pressed": String(v[key] === value), onclick: () => { up = false; void save({ [key]: value }); } }, text))));
  return [
    h("div", { class: "presets", role: "group", "aria-label": "Start from" }, PRESETS.map((p) =>
      h("button", { type: "button", class: `preset-${p.id}`, "aria-pressed": String(same(p.shelf)), onclick: () => { up = false; void save(p.shelf); } },
        h("i", { "aria-hidden": "true" }, h("b"), h("u"), h("s")), p.name))),
    seg("clock", "Clock", [["left", "Left"], ["center", "Centre"], ["right", "Right"]]),
    h("label", { class: "choice" }, h("span", {}, "Sheet height"), h("input", {
      type: "range", min: LOW, max: HIGH, value: String(v.sheet), "aria-label": "Sheet height",
      oninput: (e) => { up = false; trying = Number(e.target.value); root.classList.add("sizing"); applyFit(); },
      onchange: (e) => { root.classList.remove("sizing"); saveSheet(Number(e.target.value)); },
    })),
    seg("side", "Habits", [["left", "Left"], ["right", "Right"]]),
    seg("wide", "Habit columns", [[false, "One"], [true, "Two"]]),
    seg("fold", "Finished habits", [[true, "Fold away"], [false, "Stay in list"]]),
    h("p", { class: "choice-note" }, "They fold once you have ten or more."),
    (Object.keys(PANELS) as PanelId[]).map((id) => seg(id, PANELS[id], [["pin", "Pinned"], ["chip", "Button"], ["off", "Off"]])),
    !s.read_only && h("div", { class: "choice" }, h("span", {}, "Add a counter"), h("button", { class: "btn sm", type: "button", onclick: () => openCounterDialog(null) }, ic("plus", 14), "New counter")),
  ];
}

// ---------- gliding ----------
/** Where the clock, the sheet and the pinned panels are, to glide them from there after a redraw. */
export function shelfSnapshot(): Map<string, DOMRect> {
  return new Map([...document.querySelectorAll<HTMLElement>("[data-move]")].map((n) => [n.dataset.move ?? "", n.getBoundingClientRect()]));
}
export function glide(was: Map<string, DOMRect>): void {
  if (motion() === "off" || root.classList.contains("sizing")) return;
  const duration = motion() === "full" ? 620 : 260;
  document.querySelectorAll<HTMLElement>("[data-move]").forEach((n) => {
    const a = was.get(n.dataset.move ?? "");
    const b = n.getBoundingClientRect();
    if (!a?.width || !b.width) return;
    const dx = a.left - b.left;
    const dy = a.top - b.top;
    const sized = n.dataset.move === "sheet" && Math.abs(a.height - b.height) > 1;
    if (Math.abs(dx) + Math.abs(dy) < 1 && !sized) return;
    const from: Keyframe = { transform: `translate(${dx}px, ${dy}px)` };
    const to: Keyframe = { transform: "none" };
    if (sized) {
      from.height = `${a.height}px`;
      to.height = `${b.height}px`;
    }
    n.animate([from, to], { duration, easing: "cubic-bezier(.16,1,.3,1)" });
  });
  wake();
}
/** The year painting needs a year of history whatever the Year panel shows. */
export const weeksWanted = (): number => (root.dataset.painting === "range" ? 52 : Math.max(ui.gridWeeks, 15));
