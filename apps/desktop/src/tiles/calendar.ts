// The month: shaded by the share of that day's habits done, a dot where a task is due.
import { render } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { addDays, fmtDue, fmtMonth, iso, parseIso } from "../ui/fmt.js";
import { requestCalSlide } from "../ui/motion.js";
import { calGrid } from "../ui/pop.js";
import type { TodayScreen } from "../types.js";
import { dayHabits, historyError } from "./history.js";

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
    // A short card shows one week, so its arrows move a week.
    const other = document.querySelector<HTMLElement>(".col-cal .cal-grid button:not(.wk)");
    if (other && getComputedStyle(other).display === "none") {
      const to = addDays(parseIso(picked), dir * 7);
      pick = iso(to);
      month = new Date(to.getFullYear(), to.getMonth(), 1);
    } else month = new Date(m.getFullYear(), m.getMonth() + dir, 1);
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
  // A short card shows only one week: the picked day's, else today's, else the first.
  const days = [...grid.querySelectorAll("button")];
  const hit = days.findIndex((b) => b.classList.contains("picked"));
  const at = hit >= 0 ? hit : Math.max(0, days.findIndex((b) => b.classList.contains("today")));
  days.slice(Math.floor(at / 7) * 7, Math.floor(at / 7) * 7 + 7).forEach((b) => b.classList.add("wk"));
  return h("section", { class: "tile col-cal month", "aria-label": "Calendar" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, fmtMonth.format(m)),
      h("span", { class: "cal-nav" },
        (month !== null || pick !== null) && h("button", { class: "btn ghost sm", onclick: () => { month = null; pick = null; render(); } }, "Today"),
        h("button", { class: "btn icon", "aria-label": "Previous", onclick: () => go(-1) }, ic("left")),
        h("button", { class: "btn icon", "aria-label": "Next", onclick: () => go(1) }, ic("right")))),
    grid,
    h("div", { class: "day-detail" },
      h("b", {}, picked === todayKey ? "Today" : fmtDue.format(parseIso(picked))),
      due.length ? h("div", { class: "day-due", "data-fit": "1" }, due.map((t) => h("span", {}, "• ", t.text))) : h("span", { class: "faint" }, "Nothing due."),
      habits?.length ? h("span", { class: "muted" }, `Habits: ${habits.filter((x) => x.done).length} of ${habits.length} done`) : null),
    h("p", { class: "faint cal-note", style: "font-size:11.5px;margin-top:10px" }, historyError ? `Habit history failed: ${historyError}` : "Shade: habits done that day. Dot: something due."));
}
