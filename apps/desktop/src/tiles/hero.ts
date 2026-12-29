// The timer: the clock on the painting with its controls, the timer's own options, and the daily goal.
// The session lives in Rust (`screen.focus`). Clocks are never re-rendered to tick: when a fresh
// Screen arrives we note when it arrived, and `paintClocks` (every 250 ms) writes the digits.
import { act, chime, fetchScreen, invoke, render, today } from "../app.js";
import { bucketLabel, openBucketTree } from "../ui/bucket-tree.js";
import { askAt } from "../ui/confirm.js";
import { closePop } from "../ui/pop.js";
import { h, ic, type Child } from "../ui/dom.js";
import { openPanel, pins } from "../shelf.js";
import { hm, hms, ms2 } from "../ui/fmt.js";
import { layoutSegs, setDigits } from "../ui/motion.js";
import { toast } from "../ui/toast.js";
import type { Focus, TodayScreen } from "../types.js";

/** When the current Screen arrived, in this page's clock. */
let anchorAt = 0;
/** When the count-down hits zero, in this page's clock. */
let endsAt = 0;
/** The custom count-down length being typed (minutes), kept across renders. */
let customLen = "";
/** What the next lock-in is for, as typed; kept across renders. */
let nextLabel = "";
let breakingDown = false;

/** Called when a fresh Screen arrives. */
export function anchorFocus(s: TodayScreen): void {
  anchorAt = Date.now();
  endsAt = s.focus ? anchorAt + s.focus.remaining_ms : 0;
  if (!s.focus) {
    breakingDown = false;
  }
}

export const stopped = (f: Focus): boolean => f.paused || f.drift_paused;
export const elapsedMs = (f: Focus): number => f.elapsed_ms + (stopped(f) ? 0 : Date.now() - anchorAt);

/** Stop asks first: log the time (the usual answer), keep going, or throw it away after a second ask. */
function askStop(anchor: HTMLElement, f: Focus): void {
  const m = Math.floor(elapsedMs(f) / 60000);
  askAt(anchor, {
    title: "Stop the focus session?",
    detail: m > 0 ? `${hm(m)} so far.` : "Less than a minute so far, so nothing gets logged.",
    confirm: m > 0 ? `Log ${hm(m)}` : "Stop",
    cancel: "Keep going",
    onConfirm: () => void act("focus_stop"),
    extra: m > 0 ? {
      label: "Don't log",
      onClick: () => askAt(anchor, {
        title: `Throw away ${hm(m)}?`,
        detail: "Nothing gets logged. This can't be undone.",
        confirm: "Throw away",
        danger: true,
        cancel: "Keep going",
        onConfirm: () => void act("focus_discard"),
      }),
    } : undefined,
  });
}
const leftMs = (f: Focus): number => (stopped(f) ? f.remaining_ms : Math.max(0, endsAt - Date.now()));

/** Minutes a new count-down would run: the custom box if filled, else the saved default. */
function idleLength(s: TodayScreen): number {
  const n = Number(customLen);
  return Number.isInteger(n) && n >= 1 && n <= 600 ? n : s.prefs.default_length;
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
  const label = nextLabel.trim() || null;
  void act("focus_start", { minutes, label }).then((ok) => {
    if (!ok) return;
    customLen = "";
    nextLabel = "";
    render();
  });
}

/** `focus-finished` from Rust: say what was logged, chime unless it was thrown away. */
export function onFocusFinished(p: { minutes: number; discarded: boolean; waiting: boolean; error: string | null }): void {
  closePop(); // a "Stop?" question about a session that has ended
  if (p.error) toast({ kind: "err", title: "The session was not logged.", body: p.error });
  else if (p.waiting) toast({ kind: "err", title: `Narai kept your ${hm(p.minutes)}.`, body: "Your folder can't be written right now. The session is added when it is back." });
  else if (p.discarded) toast({ kind: "info", title: "Stopped. Nothing was logged." });
  else if (p.minutes > 0) {
    chime();
    toast({ kind: "ok", title: `Logged ${hm(p.minutes)}`, body: "Added to today's sessions." });
  } else toast({ kind: "info", title: "Stopped. Nothing was logged." });
  void fetchScreen();
}
export function onTimerClosed(): void {
  void fetchScreen();
}

async function togglePopOut(out: boolean): Promise<void> {
  if (out) return void invoke("timer_close"); // `timer-closed` redraws
  try {
    await invoke("timer_open");
  } catch (e) {
    toast({ kind: "err", title: String(e) });
  }
  await fetchScreen();
  // The label changed, so focus cannot be found again by name.
  document.querySelector<HTMLElement>("[data-focus='popout']")?.focus({ preventScroll: true });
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
      h("p", {}, `You got distracted by ${n.app}. Back to ${task}?`),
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

/** The clock and its controls, with any pinned panels beside it. */
export function hero(s: TodayScreen): HTMLElement {
  const f = s.focus;
  const writable = !s.read_only;
  const down = f ? f.planned_minutes !== null : s.prefs.timer_mode === "down";
  // The pause prompt carries its own Resume and Finish.
  const buttons = f?.nudge?.kind === "paused" ? null
    : !f ? h("button", { class: "btn accent", "data-focus": "timer", disabled: !writable, title: writable ? null : "This vault is read-only.", onclick: startTimer }, ic("play", 14), "Start")
    : [
        stopped(f)
          ? h("button", { class: "btn accent", "data-focus": "timer", onclick: () => void act("focus_resume") }, ic("play", 14), "Resume")
          : h("button", { class: "btn accent", "data-focus": "timer", onclick: () => void act("focus_pause") }, ic("pause", 14), "Pause"),
        h("button", { class: "btn", "data-focus": "timer", onclick: (e: Event) => askStop(e.currentTarget as HTMLElement, f) }, "Stop…"),
      ];
  const popLabel = s.popped_out ? "Bring the clock back" : "Pop the clock out";
  return h("section", { class: `hero clock-${s.prefs.shelf.clock}`, "aria-label": "Timer" },
    pins(s, "left"),
    h("div", { class: "timer" },
      h("div", { class: "timer-clock", "data-move": "clock" },
        h("div", { class: "big-clock", id: "big-clock", role: "timer", "aria-live": "off" }, ""),
        h("div", { class: "timer-goal" },
          h("span", { class: "track", role: "img", "aria-label": "Progress to your daily goal" }, h("i", { id: "goal-bar" })),
          h("span", { id: "hero-sub" }, ""))),
      h("div", { class: "timer-do", "data-move": "controls" },
        h("div", { class: "timer-what" },
          f
            ? h("p", { class: "timer-label" }, f.label ?? "Focusing")
            : writable && h("input", { class: "input", type: "text", maxLength: 80, placeholder: "What are you working on?", "aria-label": "What are you working on?", value: nextLabel,
                oninput: (e) => { nextLabel = e.target.value; },
                onkeydown: (e) => { if (e.key === "Enter") startTimer(); } }),
          bucketPicker(s)),
        h("div", { class: "timer-acts" },
          buttons,
          h("button", { class: "btn icon", type: "button", "data-focus": "popout", "aria-label": popLabel, title: popLabel, "aria-pressed": String(s.popped_out), onclick: () => void togglePopOut(s.popped_out) }, ic("popout", 16)),
          h("button", { class: "btn", type: "button", "data-opens": "timer", "aria-label": `Timer options: ${down ? `count down, ${hm(f?.planned_minutes ?? idleLength(s))}` : "count up"}`, title: "Count up or down, length", onclick: () => openPanel("timer") },
            down ? hm(f?.planned_minutes ?? idleLength(s)) : "Count up", ic("chev", 12))))),
    pins(s, "right"),
    f && nudgeBox(f, writable));
}

/** What the timer does, behind the button next to Start. */
export function timerOptions(s: TodayScreen): Child[] {
  const f = s.focus;
  const down = f ? f.planned_minutes !== null : s.prefs.timer_mode === "down";
  const set = (key: string, value: unknown): void => void act("set_preference", { key, value });
  const tick = (label: string, hint: string, on: boolean, key: string) => h("label", { class: "choice", title: hint }, h("span", {}, label),
    h("span", { class: "switch" }, h("input", { type: "checkbox", checked: on, "aria-label": label, onchange: (e) => set(key, e.target.checked) }), h("i")));
  return [
    h("div", { class: "seg", role: "group", "aria-label": "Timer mode" },
      ([["up", "Count up"], ["down", "Count down"]] as const).map(([v, l]) => h("button", {
        type: "button", "aria-pressed": String((down ? "down" : "up") === v), disabled: !!f, title: f ? "Stop the timer to switch" : null, onclick: () => set("timer_mode", v),
      }, l))),
    !f && down && h("div", { class: "lengths" },
      h("div", { class: "seg", role: "group", "aria-label": "Length" }, [15, 25, 50, 90].map((m) => h("button", {
        type: "button", "aria-pressed": String(customLen === "" && s.prefs.default_length === m),
        onclick: () => { customLen = ""; set("default_length", m); },
      }, `${m}m`))),
      h("input", {
        class: "input num", type: "number", min: 1, max: 600, placeholder: "min", "aria-label": "Custom length in minutes", value: customLen,
        oninput: (e) => {
          customLen = e.target.value;
          document.querySelectorAll(".lengths .seg button").forEach((b) => b.setAttribute("aria-pressed", "false"));
          layoutSegs();
          paintClocks();
        },
        onkeydown: (e) => { if (e.key === "Enter") startTimer(); },
      })),
    tick("Keep Narai on top", "The Narai window stays above other windows", s.prefs.keel_on_top, "keel_on_top"),
    tick("Floating clock", "A small clock above every other window", s.prefs.floating_timer, "floating_timer"),
  ];
}

/** The saved current bucket; lock-ins start with it, and changing it mid-lock-in keeps the clock running. */
function bucketPicker(s: TodayScreen): HTMLElement {
  const current = s.prefs.current_bucket;
  const btn = h("button", {
    class: "btn bucket-pick", "aria-haspopup": "listbox", "aria-label": `Working in: ${bucketLabel(current)}`, title: "The list you are working in. A focus session starts with it.",
    onclick: () => openBucketTree({ anchor: btn, buckets: s.today.buckets, current, allowNone: true, onPick: (b) => void act("focus_bucket", { bucket: b }) }),
  }, h("span", {}, bucketLabel(current)), ic("chev", 12));
  return btn;
}

export function goalTile(s: TodayScreen): HTMLElement {
  const goal = s.prefs.daily_goal_hours;
  return h("section", { class: "tile", "aria-label": "Daily goal" },
    h("div", { class: "goal-line" }, h("span", { class: "goal-num", id: "goal-num" }, ""), h("span", { id: "goal-word" }, "left of"),
      h("input", {
        class: "input num", style: "height:28px;width:52px", type: "number", min: 1, max: 16, value: String(goal), "aria-label": "Daily goal in hours",
        onchange: (e) => {
          const v = Math.round(Number(e.target.value));
          if (v >= 1 && v <= 16) void act("set_preference", { key: "daily_goal_hours", value: v });
          else {
            toast({ kind: "err", title: "Use 1 to 16 hours." });
            e.target.value = String(goal);
          }
        },
      }), "h"),
    h("div", { class: "hours", id: "goal-hours", "aria-hidden": "true" }, Array.from({ length: goal }, () => h("i"))));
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
  const sub = byId("hero-sub");
  setDigits(big, down ? (len >= 60 ? hms(left) : ms2(left)) : hms(total));
  const goal = s.prefs.daily_goal_hours * 3600000;
  if (sub) {
    const today = `${hm(Math.floor(total / 60000))} of ${s.prefs.daily_goal_hours} h`;
    sub.textContent = f?.drift_paused ? "Paused while distracted" : f?.paused ? `Paused at ${hms(e)}` : f && !down ? `Session ${hms(e)}` : today;
  }
  const bar = byId("goal-bar");
  if (bar) bar.style.width = `${Math.min(100, (total / goal) * 100)}%`;
  const remain = goal - total;
  setDigits(byId("goal-num"), remain > 0 ? hm(Math.ceil(remain / 60000)) : `+${hm(Math.floor(-remain / 60000))}`);
  const word = byId("goal-word");
  if (word) word.textContent = remain > 0 ? "left of" : "over";
  const done = total / 3600000;
  [...(byId("goal-hours")?.children ?? [])].forEach((d, i) => (d as HTMLElement).style.setProperty("--f", String(Math.max(0, Math.min(1, done - i)))));
}
setInterval(paintClocks, 250);
