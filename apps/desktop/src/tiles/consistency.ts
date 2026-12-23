// A GitHub-style grid of the habit history: all habits by share done, or one habit done/missed.
import { saveUi, swapRender, ui } from "../app.js";
import { addDays, fmtDue, iso, parseIso } from "../ui/fmt.js";
import { h } from "../ui/dom.js";
import { listbox } from "../ui/pop.js";
import type { TodayScreen } from "../types.js";
import { dayHabits, ensureHistory, habitNames, historyError, historyReady, historySlugs, redrawn } from "./history.js";

/** Percent of scheduled habits done in the last 30 days. */
export function monthRate(s: TodayScreen): number {
  let of = 0;
  let done = 0;
  for (let i = 0; i < 30; i++) {
    const day = dayHabits(s, iso(addDays(parseIso(s.today.date), -i))) ?? [];
    of += day.length;
    done += day.filter((x) => x.done).length;
  }
  return of ? Math.round((done / of) * 100) : 0;
}

/** The last 15 weeks as small boxes: the pinned year. */
export function miniYear(s: TodayScreen): HTMLElement {
  const now = parseIso(s.today.date);
  const start = addDays(now, -14 * 7 - ((now.getDay() - (s.prefs.week_start === "mon" ? 1 : 0) + 7) % 7));
  return h("div", { class: "mini-year", role: "img", "aria-label": `Last 15 weeks, ${monthRate(s)}% of habits done this month` }, Array.from({ length: 105 }, (_, i) => {
    const k = iso(addDays(start, i));
    const day = dayHabits(s, k) ?? [];
    return h("i", { class: `c${k > s.today.date ? " future" : level(day.filter((x) => x.done).length, day.length)}` });
  }));
}

const level = (done: number, of: number): string => (of === 0 || done === 0 ? "" : ` l${Math.min(4, Math.ceil((done / of) * 4))}`);

export function consistencyTile(s: TodayScreen): HTMLElement {
  const weeks = ui.gridWeeks;
  const todayKey = s.today.date;
  const now = parseIso(todayKey);
  const ws = s.prefs.week_start === "mon" ? 1 : 0;
  const names = new Map(s.today.habits.map((x) => [x.slug, x.name]));
  const habits = [...names.keys(), ...historySlugs().filter((x) => !names.has(x))].map((slug) => ({ slug, name: names.get(slug) ?? habitNames.get(slug) ?? slug }));
  const one = habits.find((x) => x.slug === ui.consView) ?? null;
  const setView = (v: string): void => {
    ui.consView = v;
    saveUi();
    swapRender(".gh-wrap, .cons-figs");
  };

  const cells: HTMLElement[] = [];
  let sched = 0;
  let hit = 0;
  const start = addDays(now, -(weeks - 1) * 7 - ((now.getDay() - ws + 7) % 7));
  const rows = ws === 1 ? ["Mon", "", "Wed", "", "Fri", "", ""] : ["", "Mon", "", "Wed", "", "Fri", ""];
  cells.push(h("span", { class: "mlabel" }), ...rows.map((r) => h("span", { class: "dlabel" }, r)));
  let lastMonth = -1;
  for (let w = 0; w < weeks; w++) {
    const first = addDays(start, w * 7);
    const showMonth = first.getMonth() !== lastMonth && first.getDate() <= 7;
    if (first.getMonth() !== lastMonth) lastMonth = first.getMonth();
    cells.push(h("span", { class: "mlabel" }, showMonth ? first.toLocaleString("en-GB", { month: "short" }) : ""));
    for (let d = 0; d < 7; d++) {
      const day = addDays(first, d);
      const k = iso(day);
      let cls = "c";
      let tip = fmtDue.format(day);
      if (k > todayKey) cls += " future";
      else {
        const dh = dayHabits(s, k) ?? [];
        if (one) {
          const e = dh.find((x) => x.slug === one.slug);
          if (!e) {
            cls += " off";
            tip += ": not scheduled";
          } else {
            sched++;
            cls += e.done ? " l4" : " miss";
            if (e.done) hit++;
            tip += e.done ? ": done" : ": not done";
          }
        } else {
          const n = dh.filter((x) => x.done).length;
          sched += dh.length;
          hit += n;
          cls += level(n, dh.length);
          tip += `: ${n} of ${dh.length} habits`;
        }
      }
      if (k === todayKey) cls += " today";
      cells.push(h("span", { class: cls, title: tip }));
    }
  }

  const rate = (slug: string): number => {
    let sc = 0;
    let dn = 0;
    for (let i = 0; i < weeks * 7; i++) {
      const e = dayHabits(s, iso(addDays(now, -i)))?.find((x) => x.slug === slug);
      if (e) {
        sc++;
        if (e.done) dn++;
      }
    }
    return sc ? Math.round((dn / sc) * 100) : 0;
  };

  const body = historyReady()
    ? [
        h("div", { class: "gh-wrap" }, h("div", { class: "gh", "data-weeks": String(weeks), role: "img", "aria-label": `${one ? one.name : "All habits"}: ${hit} of ${sched} scheduled` }, cells)),
        h("div", { class: "cons-figs" },
          h("div", {}, h("b", { "data-count": "1" }, `${sched ? Math.round((hit / sched) * 100) : 0}%`), h("span", {}, "of scheduled days")),
          h("div", {}, h("b", { "data-count": "1" }, String(hit)), h("span", {}, one ? "days done" : "habit ticks"))),
        h("div", { class: "cons-habits", "aria-label": "Per habit" }, habits.map((x) => {
          const pct = rate(x.slug);
          return h("button", {
            class: "hr", type: "button", title: `Show ${x.name}`,
            style: `border:0;background:none;padding:2px 0;cursor:pointer;text-align:left;${one?.slug === x.slug ? "color:var(--accent)" : ""}`,
            onclick: () => setView(one?.slug === x.slug ? "all" : x.slug),
          }, h("span", {}, x.name), h("span", { class: "hb" }, h("i", { style: `width:${pct}%` })), h("span", { class: "mono", style: "text-align:right", "data-count": "1" }, `${pct}%`));
        })),
      ]
    : [h("p", { class: historyError ? "" : "faint", style: historyError ? "color:var(--bad)" : "" }, historyError ?? "Counting…")];

  return redrawn(h("section", { class: "tile col-cons", "aria-label": "Consistency" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Consistency"),
      h("div", { style: "display:flex;gap:8px;align-items:center;flex-wrap:wrap" },
        listbox([{ value: "all", label: "All habits" }, ...habits.map((x) => ({ value: x.slug, label: x.name }))], { label: "Show", value: one?.slug ?? "all", onChange: setView }),
        h("div", { class: "seg" }, ([[12, "12w"], [26, "26w"], [52, "1y"]] as const).map(([v, l]) =>
          h("button", {
            "aria-pressed": String(ui.gridWeeks === v),
            onclick: () => {
              ui.gridWeeks = v;
              saveUi();
              swapRender(".gh-wrap, .cons-figs");
              ensureHistory();
            },
          }, l)))),
    ),
    h("div", { class: "cons-body" }, body),
    h("div", { class: "cons-foot" },
      h("span", {}, one ? "Filled: done. Outline: scheduled, not done. Blank: not scheduled." : "Share of that day's scheduled habits done. No streaks, on purpose."),
      h("span", { class: "legend" }, "Less ", ["", "l1", "l2", "l3", "l4"].map((l) => h("span", { class: `c ${l}`, style: "display:inline-block;width:11px;height:11px" })), " More"))), () => consistencyTile(s));
}
