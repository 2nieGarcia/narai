// Today's events from the calendar feeds and the Google calendars the user added (nothing when none).
import { invoke, render } from "../app.js";
import { h } from "../ui/dom.js";
import type { TodayScreen } from "../types.js";
import { afterGoogle, signInControl } from "./google.js";

interface CalEvent {
  start: number | null;
  end: number | null;
  title: string;
}
interface CalToday {
  events: CalEvent[];
  offline: boolean;
  google_ended: boolean;
}

const REFRESH_MS = 15 * 60 * 1000;
let data: CalToday | null = null;
/** The sources the data belongs to, so adding or removing one fetches again. */
let fetchedFor = "";
let timer: number | undefined;
afterGoogle(() => {
  fetchedFor = "";
});

const clock = (m: number): string => `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
const when = (e: CalEvent): string => (e.start === null ? "All day" : e.end === null ? clock(e.start) : `${clock(e.start)}–${clock(e.end)}`);

function load(): void {
  invoke<CalToday>("calendar_today").then((d) => {
    data = d;
    render();
  }, () => {});
}

/** The first event that has not ended yet, for the pinned calendar. */
export function nextEvent(s: TodayScreen): string | null {
  keepFresh(s);
  if (data?.google_ended) return "Google sign-in has ended";
  const now = new Date().getHours() * 60 + new Date().getMinutes();
  const e = data?.events.find((x) => (x.end ?? x.start ?? 1440) > now);
  return e ? `${e.start === null ? "" : clock(e.start) + " "}${e.title}` : null;
}

/** Fetch when the sources changed, then every 15 minutes. False when there are none. */
function keepFresh(s: TodayScreen): boolean {
  const sources = [...s.prefs.calendars, ...s.prefs.google_calendars];
  const key = sources.join("\n");
  if (key !== fetchedFor) {
    fetchedFor = key;
    data = null;
    window.clearInterval(timer);
    timer = sources.length ? window.setInterval(load, REFRESH_MS) : undefined;
    if (sources.length) load();
  }
  return sources.length > 0;
}

export function eventsTile(s: TodayScreen): HTMLElement | null {
  if (!keepFresh(s) || !data) return null;
  return h("section", { class: "tile", "aria-label": "Today's events" },
    h("div", { class: "tile-head" }, h("span", { class: "tile-title" }, "Today's events")),
    data.events.length
      ? h("ul", { "data-fit": "1" }, data.events.map((e) => h("li", {}, `${when(e)} ${e.title}`)))
      : h("p", { class: "faint" }, "No events today."),
    data.offline && h("p", { class: "faint", style: "font-size:11.5px;margin-top:10px" }, "Calendar offline"),
    data.google_ended && [h("p", { role: "alert" }, "Google sign-in has ended. Connect again."), signInControl("Reconnect")]);
}
