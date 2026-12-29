// The month: shaded by the share of that day's habits done, a dot where a task is due.
import { render } from "../app.js";
import { h, ic, type Child } from "../ui/dom.js";
import { addDays, fmtDue, fmtMonth, iso, parseIso } from "../ui/fmt.js";
import { withoutTags } from "../ui/tags.js";
import { requestCalSlide } from "../ui/motion.js";
import { calGrid, weekdayNames } from "../ui/pop.js";
import type { TodayScreen } from "../types.js";
import { dayHabits, historyError, redrawn } from "./history.js";
import { nextEvent } from "./eventsTile.js";

/** First of the shown month and the picked day; null = this month / today. */
let month: Date | null = null;
let pick: string | null = null;

export function calendarTile(s: TodayScreen): HTMLElement {
  const todayKey = s.today.date;
  const now = parseIso(todayKey);
  const m = month ?? new Date(now.getFullYear(), now.getMonth(), 1);
  const picked = pick ?? todayKey;
  const open = s.today.tasks.filter((t) => !t.done);
  const heat = (k: string): string => {
    if (k > todayKey) return "";
    const day = dayHabits(s, k);
    if (!day?.length) return "";
    const r = day.filter((x) => x.done).length / day.length;
    return r === 0 ? "" : `heat${Math.min(4, Math.ceil(r * 4))}`;
  };
  const go = (dir: number): void => {
    month = new Date(m.getFullYear(), m.getMonth() + dir, 1);
    requestCalSlide(dir);
    render();
  };
  const due = open.filter((t) => t.due === picked);
  const habits = dayHabits(s, picked);
  const grid = calGrid(m, {
    today: todayKey,
    weekStart: s.prefs.week_start === "mon" ? 1 : 0,
    selected: null,
    mark: (k) => open.some((t) => t.due === k),
    heat,
    extraClass: (k) => (k === picked ? "picked" : ""),
    onPick: (k) => {
      pick = k;
      // Swap only this tile, with no motion: a full render() restarts every tile's animations (#37).
      document.querySelector(".col-cal")?.replaceWith(calendarTile(s));
    },
  });
  return redrawn(h("section", { class: "tile col-cal month", "aria-label": "Calendar" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, fmtMonth.format(m)),
      h("span", { class: "cal-nav" },
        (month !== null || pick !== null) && h("button", { class: "btn ghost sm", onclick: () => { month = null; pick = null; render(); } }, "Today"),
        h("button", { class: "btn icon", "aria-label": "Previous", onclick: () => go(-1) }, ic("left")),
        h("button", { class: "btn icon", "aria-label": "Next", onclick: () => go(1) }, ic("right")))),
    grid,
    h("div", { class: "day-detail" },
      h("b", {}, picked === todayKey ? "Today" : fmtDue.format(parseIso(picked))),
      due.length ? h("div", { class: "day-due" }, due.map((t) => h("span", {}, withoutTags(t.text)))) : h("span", { class: "faint" }, "Nothing due."),
      habits?.length ? h("span", { class: "muted" }, `Habits: ${habits.filter((x) => x.done).length} of ${habits.length} done`) : null),
    h("p", { class: "faint cal-note", style: "font-size:11.5px;margin-top:10px" }, historyError ? `Habit history failed: ${historyError}` : "Shade: habits done that day. Dot: something due.")), () => calendarTile(s));
}

/** This week in one row, then the next event or what is due today: the pinned calendar. */
export function weekStrip(s: TodayScreen): HTMLElement {
  const start = s.prefs.week_start === "mon" ? 1 : 0;
  const now = parseIso(s.today.date);
  const first = addDays(now, -((now.getDay() - start + 7) % 7));
  const due = s.today.tasks.filter((t) => !t.done && t.due === s.today.date).length;
  const next: Child = nextEvent(s) ?? (due ? `${due} due today` : "Nothing due today");
  return h("div", { class: "week-strip" },
    h("div", { class: "week-days" }, weekdayNames(start).map((name, i) => {
      const day = addDays(first, i);
      return h("span", { class: iso(day) === s.today.date ? "today" : "" }, h("small", {}, name), String(day.getDate()));
    })),
    h("p", {}, next));
}
