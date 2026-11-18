// Habit history for the calendar and the consistency grid. Fetched after each fresh screen
// (never before a paint), cached here, and the two tiles are swapped in place when it arrives.
import { invoke, onFreshScreen, today, ui } from "../app.js";
import type { HistoryDay, TodayScreen } from "../types.js";
import { calendarTile } from "./calendar.js";
import { consistencyTile } from "./consistency.js";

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

/** Every slug seen in the history window. */
export const historySlugs = (): string[] => [...new Set([...(days?.values() ?? [])].flatMap((d) => d.habits.map((x) => x.slug)))];

export async function loadHistory(): Promise<void> {
  const weeks = Math.max(ui.gridWeeks, 6);
  const mine = ++seq;
  try {
    const list = await invoke<HistoryDay[]>("habit_history", { weeks });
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
  document.querySelector('section[aria-label="Calendar"]')?.replaceWith(calendarTile(s));
  document.querySelector('section[aria-label="Consistency"]')?.replaceWith(consistencyTile(s));
}

/** After the user picks a longer window than the one fetched. */
export function ensureHistory(): void {
  if (ui.gridWeeks > fetchedWeeks) void loadHistory();
}

/** Call once from main.ts (not at module load: app.ts may not have run yet). */
export const initHistory = (): void => onFreshScreen(() => void loadHistory());
