// The timer: hero tile, the two side tiles (current session, daily goal) and the floating pill.
// The session lives in Rust (`screen.focus`). Clocks are never re-rendered to tick: when a fresh
// Screen arrives we note when it arrived, and `paintClocks` (every 250 ms) writes the digits.
import { act, chime, fetchScreen, invoke, render, setClockSize, today } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { hm, hms, ms2 } from "../ui/fmt.js";
import { layoutSegs, setDigits } from "../ui/motion.js";
import { toast } from "../ui/toast.js";
import type { Focus, TodayScreen } from "../types.js";

/** When the current Screen arrived, in this page's clock. */
let anchorAt = 0;
/** When the count-down hits zero, in this page's clock. */
let endsAt = 0;
/** The stop box: "stop" asks log or not; "discard" asks to confirm throwing the time away. */
let stopAsk: null | "stop" | "discard" = null;
/** The custom count-down length being typed (minutes), kept across renders. */
let customLen = "";
let breakingDown = false;
/** The clock is in its own window (`timer_open`) until that window says it closed. */
let poppedOut = false;

/** Called when a fresh Screen arrives. */
export function anchorFocus(s: TodayScreen): void {
  anchorAt = Date.now();
  endsAt = s.focus ? anchorAt + s.focus.remaining_ms : 0;
  if (!s.focus) {
    stopAsk = null;
    breakingDown = false;
  }
}

export const stopped = (f: Focus): boolean => f.paused || f.drift_paused;
export const elapsedMs = (f: Focus): number => f.elapsed_ms + (stopped(f) ? 0 : Date.now() - anchorAt);
const leftMs = (f: Focus): number => (stopped(f) ? f.remaining_ms : Math.max(0, endsAt - Date.now()));

/** Minutes a new count-down would run: the custom box if filled, else the saved default. */
function idleLength(s: TodayScreen): number {
  const n = Number(customLen);
  return customLen !== "" && n > 0 ? n : s.prefs.default_length;
}

export function startTimer(): void {
  const s = today();
  if (!s || s.focus || s.read_only) return;
  let minutes: number | null = null;
  if (s.prefs.timer_mode === "down") {
    minutes = customLen !== "" ? Number(customLen) : s.prefs.default_length;
    if (!Number.isInteger(minutes) || minutes < 1 || minutes > 600) {
      toast({ kind: "err", title: "Use a whole number of minutes, 1 to 600." });
      return;
    }
  }
  customLen = "";
  void act("focus_start", { minutes, label: null });
}

/** `focus-finished` from Rust: say what was logged, chime unless it was thrown away. */
export function onFocusFinished(p: { minutes: number; discarded: boolean; error: string | null }): void {
  stopAsk = null;
  if (p.error) toast({ kind: "err", title: "The session was not logged.", body: p.error });
  else if (p.discarded) toast({ kind: "info", title: "Stopped. Nothing was logged." });
  else if (p.minutes > 0) {
    chime();
    toast({ kind: "ok", title: `Logged ${hm(p.minutes)}`, body: "Added to today's Focus section." });
  } else toast({ kind: "info", title: "Stopped. Nothing was logged." });
  void fetchScreen();
}
export function onTimerClosed(): void {
  poppedOut = false;
  void fetchScreen();
}

// ---------- hero ----------
function nudgeBox(f: Focus, writable: boolean): HTMLElement | null {
  const n = f.nudge;
  if (!n) return null;
  const task = f.label ?? "this";
  if (n.kind === "paused") {
    return h("aside", { class: "nudge-box", role: "status" },
      h("p", {}, "That pause ran long. Pick it back up, or finish and keep what you did?"),
      h("div", { class: "row" },
        h("button", { class: "btn accent", onclick: () => void act("focus_resume") }, "Resume"),
        h("button", { class: "btn", onclick: () => void act("focus_stop") }, "Finish")));
  }
  if (n.kind === "drift") {
    return h("aside", { class: "nudge-box", role: "status" },
      h("p", {}, `You drifted to ${n.app}. Back to ${task}?`),
      h("div", { class: "row" }, h("button", { class: "btn accent", onclick: () => void act("focus_dismiss") }, "Back to work")));
  }
  const step = h("input", { class: "input", type: "text", placeholder: "Smallest next step", "aria-label": "Smallest next step" });
  return h("aside", { class: "nudge-box", role: "status" },
    h("p", {}, `Still working on ${task}? Nothing has been touched for ${n.minutes} minutes. Need to break it down smaller?`),
    breakingDown && writable
      ? h("form", { onsubmit: async (e: SubmitEvent) => {
          e.preventDefault();
          breakingDown = false;
          if (step.value.trim()) await act("add_task", { text: step.value, due: null, bucket: null });
          await act("focus_dismiss");
        } }, step, h("button", { class: "btn accent", type: "submit" }, "Add"))
      : h("div", { class: "row" },
          h("button", { class: "btn accent", onclick: () => void act("focus_dismiss") }, "Still on it"),
          writable && h("button", { class: "btn", onclick: () => {
            breakingDown = true;
            render();
            document.querySelector<HTMLInputElement>("input[aria-label='Smallest next step']")?.focus();
          } }, "Break it down")));
}

function clockSlider(size: number): HTMLInputElement {
  return h("input", {
    type: "range", min: 10, max: 100, value: String(size), "aria-label": "Clock size",
    oninput: (e) => setClockSize(Number(e.target.value)),
    onchange: (e) => void act("set_preference", { key: "clock_size", value: Number(e.target.value) }),
  });
}

export function heroTile(s: TodayScreen): HTMLElement {
  const f = s.focus;
  const run = f !== null;
  const down = run ? f.planned_minutes !== null : s.prefs.timer_mode === "down";
  const writable = !s.read_only;
  const status: [string, string] = !f ? ["idle", "Ready"] : stopped(f) ? ["pause", "Paused"] : ["run", "Working"];
  const modeSeg = h("div", { class: "seg", role: "group", "aria-label": "Timer mode" },
    ([["up", "Count up"], ["down", "Count down"]] as const).map(([v, l]) => h("button", {
      "aria-pressed": String((down ? "down" : "up") === v), disabled: run, title: run ? "Stop the timer to switch" : null,
      onclick: () => void act("set_preference", { key: "timer_mode", value: v }),
    }, l)));

  let controls: HTMLElement | null;
  if (f?.nudge?.kind === "paused") controls = null; // the pause prompt carries its own Resume and Finish
  else if (f && stopAsk) {
    const m = Math.floor(elapsedMs(f) / 60000);
    controls = stopAsk === "discard"
      ? h("div", { class: "stop-ask", role: "alert" },
          h("span", {}, `Throw away ${m} ${m === 1 ? "minute" : "minutes"}? This can't be undone.`),
          h("button", { class: "btn danger", onclick: () => { stopAsk = null; void act("focus_discard"); } }, "Throw away"),
          h("button", { class: "btn ghost", onclick: () => { stopAsk = "stop"; render(); } }, "Keep"))
      : h("div", { class: "stop-ask", role: "alert" },
          h("span", {}, `Stop now? ${hm(m)} so far.`),
          h("button", { class: "btn accent", onclick: () => { stopAsk = null; void act("focus_stop"); } }, m > 0 ? `Log ${hm(m)}` : "Stop"),
          h("button", { class: "btn", onclick: () => { stopAsk = "discard"; render(); } }, "Don't log"),
          h("button", { class: "btn ghost", onclick: () => { stopAsk = null; render(); } }, "Keep going"));
  } else if (!f) {
    controls = h("div", { class: "controls" }, h("button", { class: "btn accent big", disabled: !writable, title: writable ? null : "This vault is read-only.", onclick: startTimer }, ic("play"), "Start"));
  } else {
    controls = h("div", { class: "controls" },
      stopped(f) ? h("button", { class: "btn accent big", onclick: () => void act("focus_resume") }, "Resume") : h("button", { class: "btn big", onclick: () => void act("focus_pause") }, "Pause"),
      h("button", { class: "btn ghost", onclick: () => { stopAsk = "stop"; render(); } }, "Stop…"));
  }

  const lengths = !run && down && h("div", { class: "lengths" },
    h("div", { class: "seg", role: "group", "aria-label": "Length" }, [15, 25, 50, 90].map((m) => h("button", {
      "aria-pressed": String(customLen === "" && s.prefs.default_length === m),
      onclick: () => { customLen = ""; void act("set_preference", { key: "default_length", value: m }); },
    }, `${m}m`))),
    h("span", { class: "faint", style: "font-size:12px" }, "or"),
    h("input", {
      class: "input num", type: "number", min: 1, max: 600, placeholder: "min", "aria-label": "Custom length in minutes", value: customLen,
      oninput: (e) => {
        customLen = e.target.value;
        document.querySelectorAll(".lengths .seg button").forEach((b) => b.setAttribute("aria-pressed", "false"));
        layoutSegs();
        paintClocks();
      },
      onkeydown: (e) => { if (e.key === "Enter") startTimer(); },
    }));

  const tools = h("div", { class: "hero-tools" },
    f && !poppedOut && h("button", { class: "btn sm", title: "Open the clock in its own window", onclick: () => {
      invoke("timer_open").then(() => { poppedOut = true; }, (e) => toast({ kind: "err", title: String(e) })).finally(() => render());
    } }, "Pop out"),
    f && poppedOut && h("span", {}, "The clock is also in its own window."),
    f && poppedOut && h("button", { class: "btn sm", onclick: () => void invoke("timer_close") }, "Bring it back"),
    h("label", { title: "Keep the Keel window above other windows" }, h("input", { type: "checkbox", checked: s.prefs.keel_on_top, onchange: (e) => void act("set_preference", { key: "keel_on_top", value: e.target.checked }) }), "Keep on top"),
    h("label", {}, "Size", clockSlider(Math.round(s.prefs.clock_size))));

  return h("section", { class: "tile col-hero hero", "aria-label": "Timer" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title", id: "hero-label" }, ""),
      h("div", { style: "display:flex;gap:12px;align-items:center" }, modeSeg, h("span", { class: `status ${status[0]}` }, h("span", { class: "dot" }), status[1]))),
    h("div", { class: "big-clock", id: "big-clock", role: "timer", "aria-live": "off" }, ""),
    h("p", { class: "sub", id: "hero-sub" }, ""),
    f && nudgeBox(f, writable),
    lengths,
    controls,
    tools);
}

export function sideTiles(s: TodayScreen): HTMLElement {
  const goal = s.prefs.daily_goal_hours;
  return h("div", { class: "col-side" },
    h("section", { class: "tile", "aria-label": "Current session" },
      h("div", { class: "tile-head", style: "margin-bottom:0" }, h("span", { class: "tile-title" }, "Current session"), h("span", { class: "faint mono", style: "font-size:12px", id: "sess-of" }, "")),
      h("div", { class: "mid-clock", id: "sess-clock" }, "00:00:00"),
      h("div", { class: "track", id: "sess-track" }, h("i"), h("b"))),
    h("section", { class: "tile", "aria-label": "Daily goal" },
      h("div", { class: "tile-head", style: "margin-bottom:0" }, h("span", { class: "tile-title" }, "Daily goal")),
      h("div", { class: "goal-num", id: "goal-num" }, ""),
      h("div", { class: "goal-line" }, h("span", { id: "goal-word" }, "remaining of"),
        h("input", {
          class: "input num", style: "height:28px;width:52px", type: "number", min: 1, max: 16, value: String(goal), "aria-label": "Daily goal in hours",
          onchange: (e) => {
            const v = Math.round(Number(e.target.value));
            if (v >= 1 && v <= 16) void act("set_preference", { key: "daily_goal_hours", value: v });
            else toast({ kind: "err", title: "Use 1 to 16 hours." });
          },
        }), "h target"),
      h("div", { class: "dots", id: "goal-dots", "aria-hidden": "true" }, Array.from({ length: goal * 4 }, () => h("i")))));
}

/** The floating pill: a small clock with play and pause, shown when Settings has it on. */
export function floatingPill(s: TodayScreen): HTMLElement {
  const f = s.focus;
  const label = !f ? "Start" : stopped(f) ? "Resume" : "Pause";
  return h("div", { class: "pill", "aria-label": "Timer" },
    h("span", { class: "ptimer" },
      h("span", { class: "pd" }), h("span", { class: "pt mono" }, "--:--"),
      h("button", { class: "pb", "aria-label": label, onclick: () => {
        if (!f) startTimer();
        else if (stopped(f)) void act("focus_resume");
        else void act("focus_pause");
      } }, ic(f && !stopped(f) ? "pause" : "play", 14))),
    h("span", { class: "pmsg" }));
}

const byId = (id: string): HTMLElement | null => document.getElementById(id);

/** Write every clock from the current Screen. Cheap; runs on each render and every 250 ms. */
export function paintClocks(): void {
  const s = today();
  const big = byId("big-clock"); // absent when the hero row is hidden
  if (!s) return;
  const f = s.focus;
  const run = f !== null;
  const down = run ? f.planned_minutes !== null : s.prefs.timer_mode === "down";
  const e = f ? elapsedMs(f) : 0;
  const total = s.today.focus_minutes * 60000 + e;
  const planned = f?.planned_minutes ?? 0;
  const len = run ? planned : idleLength(s);
  const left = f ? leftMs(f) : len * 60000;
  const label = byId("hero-label");
  const sub = byId("hero-sub");
  if (down) {
    setDigits(big, len >= 60 ? hms(left) : ms2(left));
    if (label) label.textContent = "Count down";
    if (sub) sub.textContent = f ? `${f.drift_paused ? "Paused while you drifted" : f.paused ? "Paused" : "Locked in"} · ${hm(Math.floor(total / 60000))} today` : `${hm(len)} lock-in · ${hm(Math.floor(total / 60000))} today`;
  } else {
    setDigits(big, hms(total));
    if (label) label.textContent = "Total today";
    if (sub) sub.textContent = !f ? "Ready when you are." : f.drift_paused ? "Paused while you drifted. Time on a distraction doesn't count." : f.paused ? "Paused. Pauses don't count." : "Locked in.";
  }
  setDigits(byId("sess-clock"), hms(e));
  const mini = byId("mini-clock");
  if (mini) mini.textContent = `${f ? (stopped(f) ? "❚❚" : "●") : "○"} ${down && run ? ms2(left) : hms(total)}`;
  const frac = f ? (down ? e / (planned * 60000) : (e % 3600000) / 3600000) : 0;
  const tr = byId("sess-track");
  const pct = `${Math.min(100, frac * 100)}%`;
  if (tr?.firstElementChild instanceof HTMLElement) tr.firstElementChild.style.width = pct;
  if (tr?.lastElementChild instanceof HTMLElement) tr.lastElementChild.style.left = pct;
  const ofEl = byId("sess-of");
  if (ofEl) ofEl.textContent = f ? (down ? `of ${hm(planned)}` : "hour mark") : "";
  const goal = s.prefs.daily_goal_hours * 3600000;
  const remain = goal - total;
  setDigits(byId("goal-num"), remain > 0 ? hm(Math.ceil(remain / 60000)) : `+${hm(Math.floor(-remain / 60000))}`);
  const word = byId("goal-word");
  if (word) word.textContent = remain > 0 ? "remaining of" : "over your";
  const on = Math.floor(total / (15 * 60000));
  [...(byId("goal-dots")?.children ?? [])].forEach((d, i) => d.classList.toggle("on", i < on));
  const pill = document.querySelector<HTMLElement>(".pill");
  if (pill) {
    pill.classList.toggle("run", !!f && !stopped(f));
    pill.classList.toggle("pause", !!f && stopped(f));
    setDigits(pill.querySelector<HTMLElement>(".pt"), f ? (down ? ms2(left) : ms2(e)) : "--:--");
  }
}
setInterval(paintClocks, 250);

