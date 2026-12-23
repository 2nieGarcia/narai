// Today's events from the calendar feeds the user added (placeholder list; nothing when none).
import { invoke, render } from "../app.js";
import { h } from "../ui/dom.js";
import type { TodayScreen } from "../types.js";

interface CalEvent {
  start: number | null;
  end: number | null;
  title: string;
}
interface CalToday {
  events: CalEvent[];
  offline: boolean;
}

const REFRESH_MS = 15 * 60 * 1000;
let data: CalToday | null = null;
/** The feed list the data belongs to, so adding or removing a feed fetches again. */
let fetchedFor = "";
let timer: number | undefined;

const clock = (m: number): string => `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
const when = (e: CalEvent): string => (e.start === null ? "All day" : e.end === null ? clock(e.start) : `${clock(e.start)}–${clock(e.end)}`);

function load(): void {
  invoke<CalToday>("calendar_today").then((d) => {
    data = d;
    render();
  }, () => {});
}

/** The first event that has not ended yet, for the pinned calendar. */
export function nextEvent(): string | null {
  const now = new Date().getHours() * 60 + new Date().getMinutes();
  const e = data?.events.find((x) => (x.end ?? x.start ?? 1440) > now);
  return e ? `${e.start === null ? "" : clock(e.start) + " "}${e.title}` : null;
}

export function eventsTile(s: TodayScreen): HTMLElement | null {
  const feeds = s.prefs.calendars;
  const key = feeds.join("\n");
  if (key !== fetchedFor) {
    fetchedFor = key;
    data = null;
    window.clearInterval(timer);
    timer = feeds.length ? window.setInterval(load, REFRESH_MS) : undefined;
    if (feeds.length) load();
  }
  if (!feeds.length || !data) return null;
  return h("section", { class: "tile", "aria-label": "Today's events" },
    h("div", { class: "tile-head" }, h("span", { class: "tile-title" }, "Today's events")),
    data.events.length
      ? h("ul", { "data-fit": "1" }, data.events.map((e) => h("li", {}, `${when(e)} ${e.title}`)))
      : h("p", { class: "faint" }, "No events today."),
    data.offline && h("p", { class: "faint", style: "font-size:11.5px;margin-top:10px" }, "Calendar offline"));
}
