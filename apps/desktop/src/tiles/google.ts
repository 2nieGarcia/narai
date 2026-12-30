// The Google Calendar connection: its part of Settings, and the sign-in the events tile can ask for again.
import { act, invoke, render } from "../app.js";
import { h } from "../ui/dom.js";

interface Status {
  connected: boolean;
  waiting: boolean;
  ended: boolean;
  offline: boolean;
  calendars: { id: string; name: string; on: boolean }[];
}

/** null until asked, and in a build that cannot connect: nothing is shown. */
let status: Status | null = null;
let waiting = false;
let onConnected = (): void => {};
/** The events tile fetches again after a new sign-in. */
export const afterGoogle = (fn: () => void): void => {
  onConnected = fn;
};

export async function connectGoogle(): Promise<void> {
  if (waiting) return;
  waiting = true;
  render();
  await act("google_connect");
  waiting = false;
  onConnected();
  render();
}

/** The button that starts a sign-in, or the wait for the browser with its way out. */
export const signInControl = (label: string): HTMLElement =>
  waiting || status?.waiting
    ? h("div", { style: "display:flex;gap:6px;align-items:center" },
        h("span", { class: "faint", role: "status" }, "Waiting for your browser…"),
        h("button", { class: "btn sm", onclick: () => void invoke("google_cancel") }, "Cancel"))
    : h("div", {}, h("button", { class: "btn sm", onclick: () => void connectGoogle() }, label));

function view(): HTMLElement {
  const s = status;
  if (!s) return h("div", { id: "google", hidden: true });
  const disconnect = h("button", { class: "btn sm", onclick: () => void act("google_disconnect") }, "Disconnect");
  return h("div", { id: "google", class: "set stackd" },
    h("div", { class: "l" }, h("span", {}, "Google Calendar"),
      h("small", {}, "Narai reads the names of your calendars and today's events, and can change nothing. They come from Google straight to this PC.")),
    s.connected
      ? [
          s.ended && h("p", { role: "alert" }, "Google sign-in has ended. Connect again."),
          s.offline && h("p", { class: "faint" }, "Couldn't reach Google for your list of calendars."),
          s.calendars.map((c) => h("label", { style: "display:flex;gap:8px;align-items:center;justify-content:space-between" },
            h("span", {}, c.name),
            h("span", { class: "switch" }, h("input", {
              type: "checkbox", checked: c.on, "aria-label": `Show ${c.name}`,
              onchange: (e) => {
                c.on = e.target.checked;
                void act("google_choose", { id: c.id, on: c.on });
              },
            }), h("i")))),
          s.ended && signInControl("Reconnect"),
          h("div", {}, disconnect),
        ]
      : signInControl("Connect Google Calendar"));
}

/** Drawn from what is known, then again if Rust says otherwise. */
export function googleSettings(): HTMLElement {
  void invoke<Status | null>("google_status").then((next) => {
    if (JSON.stringify(next) === JSON.stringify(status)) return;
    status = next;
    document.getElementById("google")?.replaceWith(view());
  });
  return view();
}
