// Today's lock-in sessions as a sawtooth: each session climbs to its length, then drops.
import { today } from "../app.js";
import { h } from "../ui/dom.js";
import { addDays, fmtClock, hm, parseIso } from "../ui/fmt.js";
import type { TodayScreen } from "../types.js";
import { elapsedMs } from "./hero.js";

/** Local ms of a "HH:MM" start on the screen's date; before the day-start hour it was the next calendar day. */
export function startMs(date: string, hhmm: string, dayStart: number): number {
  const [hh = 0, mm = 0] = hhmm.split(":").map(Number);
  const d = parseIso(date);
  if (hh < dayStart) d.setDate(d.getDate() + 1);
  d.setHours(hh, mm, 0, 0);
  // Logged on the day it ended, so a start still to come belongs to the evening before.
  if (d.getTime() > Date.now()) d.setDate(d.getDate() - 1);
  return d.getTime();
}

/** The drawing and its labels. Labels get their place from script: the page's CSP drops inline styles in markup. */
function chart(s: TodayScreen): HTMLElement[] {
  const now = Date.now();
  const parts: { a: number; b: number; m: number; live?: boolean }[] = [];
  for (const e of s.today.focus_log) {
    if (!e.start) continue;
    const a = startMs(s.today.date, e.start, s.prefs.day_start);
    parts.push({ a, b: a + e.minutes * 60000, m: e.minutes });
  }
  parts.sort((p, q) => p.a - q.a);
  const liveMs = s.focus ? elapsedMs(s.focus) : 0;
  if (liveMs > 0) parts.push({ a: now - liveMs, b: now, m: liveMs / 60000, live: true });
  if (!parts.length) return [h("p", { class: "faint chart-empty" }, "Your sessions draw here, from the start of the day to now.")];
  const x0 = Math.min(...parts.map((p) => p.a), now - 3600000) - 15 * 60000;
  // The clock may be set behind a logged session; widen the axis so nothing draws off the chart.
  const x1 = Math.max(now, ...parts.map((p) => p.b));
  const W = 600, H = 220, L = 34, B = 22, top = 10;
  const yMax = Math.ceil(Math.max(90, ...parts.map((p) => p.m)) / 30) * 30;
  const X = (t: number): number => L + ((t - x0) / (x1 - x0)) * (W - L - 8);
  const Y = (m: number): number => H - B - (m / yMax) * (H - B - top);
  let d = `M ${X(x0)} ${Y(0)}`;
  for (const p of parts) {
    d += ` L ${X(p.a)} ${Y(0)} Q ${X(p.a + (p.b - p.a) * 0.75)} ${Y(p.m * 0.15)} ${X(p.b)} ${Y(p.m)}`;
    if (!p.live) d += ` L ${X(p.b)} ${Y(0)}`;
  }
  const area = `${d} L ${X(parts[parts.length - 1]?.b ?? now)} ${Y(0)} Z`;
  const grid = Array.from({ length: yMax / 30 + 1 }, (_, i) => i * 30);
  // The labels are HTML over the svg, so the svg can stretch to the card without stretching any text.
  const at = (x: number, y: number, text: string, pos = ""): HTMLElement =>
    h("span", { class: `axis ${pos}`, style: `left:${(x / W) * 100}%;top:${(y / H) * 100}%` }, text);
  const labels = [...grid.map((g) => at(0, Y(g), `${g}m`)), at(L, H - B / 2, fmtClock.format(new Date(x0)), "x0"), at(W - 8, H - B / 2, fmtClock.format(new Date(x1)), "x1")];
  return [h("div", { class: "chart-svg", html: `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="Lock-in sessions through the day">
    ${grid.map((g) => `<line x1="${L}" x2="${W - 8}" y1="${Y(g)}" y2="${Y(g)}" stroke="var(--line)" stroke-width="1" vector-effect="non-scaling-stroke"/>`).join("")}
    <path class="area" d="${area}" fill="color-mix(in srgb, var(--accent) 12%, transparent)" stroke="none"/>
    <path class="line" pathLength="1" stroke-dasharray="1" d="${d}" fill="none" stroke="var(--accent)" stroke-width="1.6" vector-effect="non-scaling-stroke"/>
    <line x1="${X(now)}" x2="${X(now)}" y1="${top}" y2="${H - B}" stroke="var(--line-2)" stroke-dasharray="3 3" vector-effect="non-scaling-stroke"/></svg>` }), ...labels];
}

/** Minutes of each of the last seven days, today's running session included. */
const lastDays = (s: TodayScreen): number[] => s.today.focus_week.map((m, i) => (i === 6 && s.focus ? m + Math.floor(elapsedMs(s.focus) / 60000) : m));
export const weekMinutes = (s: TodayScreen): number => lastDays(s).reduce((a, m) => a + m, 0);

/** Lock-in time of the last seven days as bars, today last. */
export function weekBars(s: TodayScreen): HTMLElement {
  const days = lastDays(s);
  const most = Math.max(60, ...days);
  return h("div", { class: "bars", role: "img", "aria-label": `Last seven days: ${days.map((m) => hm(m)).join(", ")}` }, days.map((m, i) => {
    const day = addDays(parseIso(s.today.date), i - 6);
    return h("span", { class: i === 6 ? "today" : "", title: `${day.toLocaleString("en-GB", { weekday: "long" })}: ${hm(m)}` },
      h("i", { style: `height:${m ? Math.max(6, (m / most) * 100) : 2}%` }), h("small", {}, day.toLocaleString("en-GB", { weekday: "narrow" })));
  }));
}

export function rhythmTile(s: TodayScreen): HTMLElement {
  const n = s.today.focus_log.length;
  return h("section", { class: "tile col-rhythm rhythm", "aria-label": "Session rhythm" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Session rhythm"),
      h("span", { class: "mono faint", style: "font-size:12px" }, `${n} ${n === 1 ? "session" : "sessions"} today`)),
    h("div", { class: "chart" }, chart(s)));
}

// A running session grows with the clock: redraw only the chart, every 15 s.
setInterval(() => {
  const s = today();
  const box = document.querySelector<HTMLElement>(".rhythm .chart");
  if (s?.focus && box) box.replaceChildren(...chart(s));
}, 15_000);
