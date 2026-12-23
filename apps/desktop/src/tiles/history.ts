// Habit history for the week boxes, the calendar and the year. Fetched after each fresh screen
// (never before a paint), cached here, and the parts that show it are swapped in place when it arrives.
import { invoke, onFreshScreen, today } from "../app.js";
import { weeksWanted } from "../shelf.js";
import { h, type Child } from "../ui/dom.js";
import { addDays, iso, parseIso } from "../ui/fmt.js";
import { setSky } from "../ui/glass.js";
import type { HistoryDay, TodayScreen } from "../types.js";

let days: Map<string, HistoryDay> | null = null;
let fetchedWeeks = 0;
let seq = 0;
/** The sentence from a failed fetch, shown inside the tiles. */
export let historyError: string | null = null;
export const historyReady = (): boolean => days !== null;

/** One day's scheduled habits. Today comes from the screen, so it is right before history answers. */
export function dayHabits(s: TodayScreen, k: string): { slug: string; done: boolean }[] | null {
  if (k === s.today.date) return s.today.habits.map((x) => ({ slug: x.slug, done: x.done }));
  const d = days?.get(k);
  return d ? d.habits.filter((x) => x.scheduled).map((x) => ({ slug: x.slug, done: x.done })) : null;
}

/** Names of every habit, archived ones too, so habits not scheduled today show by name, not by file name. */
export let habitNames = new Map<string, string>();

/** Every slug seen in the history window. */
export const historySlugs = (): string[] => [...new Set([...(days?.values() ?? [])].flatMap((d) => d.habits.map((x) => x.slug)))];

const builders = new WeakMap<Element, () => HTMLElement>();
/** Mark an element as showing history: `build` makes it again when the numbers arrive. */
export function redrawn<T extends HTMLElement>(el: T, build: () => T): T {
  el.dataset.history = "";
  builders.set(el, build);
  return el;
}
/** A small element whose contents come from history. */
export const live = (tag: "span" | "div", kids: () => Child[]): HTMLElement => {
  const build = (): HTMLElement => redrawn(h(tag, {}, kids()), build);
  return build();
};

/** 52 weeks of kept habits as three ridges for the Range painting: this year, smoothed, and smoothed more. */
function ridges(s: TodayScreen): Uint8Array {
  const now = parseIso(s.today.date);
  const week = Array.from({ length: 52 }, (_, w) => {
    let done = 0;
    let of = 0;
    for (let d = 0; d < 7; d++) {
      const day = dayHabits(s, iso(addDays(now, -(51 - w) * 7 - d))) ?? [];
      of += day.length;
      done += day.filter((x) => x.done).length;
    }
    return of ? done / of : 0;
  });
  const smooth = (v: number[], r: number): number[] => v.map((_, i) => {
    const near = v.slice(Math.max(0, i - r), i + r + 1);
    return near.reduce((a, x) => a + x, 0) / near.length;
  });
  const [far, mid] = [smooth(week, 5), smooth(week, 2)];
  return new Uint8Array(week.flatMap((v, i) => [far[i] ?? 0, mid[i] ?? 0, v, 1].map((x) => Math.round(x * 255))));
}

export async function loadHistory(): Promise<void> {
  const weeks = weeksWanted();
  const mine = ++seq;
  try {
    const [list, all] = await Promise.all([
      invoke<HistoryDay[]>("habit_history", { weeks }),
      invoke<{ slug: string; name: string }[]>("habits").catch(() => []),
    ]);
    habitNames = new Map(all.map((x) => [x.slug, x.name]));
    if (mine !== seq) return;
    days = new Map(list.map((d) => [d.date, d]));
    fetchedWeeks = weeks;
    historyError = null;
  } catch (e) {
    if (mine !== seq) return;
    historyError = String(e);
  }
  const s = today();
  if (!s) return;
  if (weeks >= 52) setSky({ year: ridges(s) });
  document.querySelectorAll<HTMLElement>("[data-history]").forEach((el) => {
    const build = builders.get(el);
    if (!build || !el.isConnected) return;
    const at = el.contains(document.activeElement) ? document.activeElement : null;
    const next = build();
    el.replaceWith(next);
    const same = (n: Element): string => n.getAttribute("aria-label") ?? n.textContent ?? "";
    if (at) [...next.querySelectorAll<HTMLElement>(at.tagName)].find((n) => same(n) === same(at))?.focus({ preventScroll: true });
  });
}

/** After the user picks a longer window, or the painting drawn from the year. */
export function ensureHistory(): void {
  if (weeksWanted() > fetchedWeeks) void loadHistory();
}

/** Call once from main.ts (not at module load: app.ts may not have run yet). */
export const initHistory = (): void => {
  onFreshScreen(() => void loadHistory());
  document.addEventListener("look", ensureHistory);
};
