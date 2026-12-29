// The pop-out lock-in timer (#58): the clock first, sized to the window, then what the lock-in is
// for and two real buttons. The session lives in Rust; this page only shows it, and follows
// `focus-changed` so it matches the main window. The finish chime plays in the main window only.
import { bucketLabel, openBucketTree } from "./ui/bucket-tree.js";
import { askPanel, type Ask } from "./ui/confirm.js";
import { h, ic, type IconName } from "./ui/dom.js";
import { progress } from "./ui/small.js";
import { progressMarks } from "./ui/backgrounds.js";

interface Focus {
  label: string | null;
  bucket: string | null;
  /** null = counting up. */
  planned_minutes: number | null;
  elapsed_ms: number;
  remaining_ms: number;
  paused: boolean;
  drift_paused: boolean;
  nudge: unknown | null;
}

const root = document.getElementById("timer")!;
const face = document.getElementById("face")!;
let focus: Focus | null = null;
/** With no lock-in: what a new one starts from. `minutes` is null when counting up. */
let idle: { minutes: number | null; read_only: boolean } | null = null;
/** Why the last start failed. */
let failed = "";
/** What is on the face now, so an unchanged answer keeps an open question, picker or button focus. */
let painted = "";
/** When the clock hits zero, in this page's clock; reset on every answer from Rust. */
let endsAt = 0;
/** When the last answer arrived; count-up time is measured from here. */
let anchorAt = 0;
/** Minutes already logged today; count-up shows them plus this session, like the dashboard and the pill. */
let logged = 0;
/** Numbers each load() so only the latest answer is applied. */
let seq = 0;
/** The stop question showing, if any: log or not, then "really throw it away?". */
let asking: null | "stop" | "discard" = null;
/** Bucket paths for the picker, fetched once ("" = root Tasks). */
let buckets: string[] | null = null;

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

const pad = (n: number): string => String(n).padStart(2, "0");
const stopped = (f: Focus): boolean => f.paused || f.drift_paused;
const elapsed = (f: Focus): number => f.elapsed_ms + (stopped(f) ? 0 : Date.now() - anchorAt);

/** Time left when counting down, today's total when counting up, as hours, minutes, seconds pairs. */
function shown(f: Focus): string[] {
  const ms = f.planned_minutes === null ? logged * 60000 + elapsed(f) : stopped(f) ? f.remaining_ms : endsAt - Date.now();
  const t = Math.max(0, f.planned_minutes === null ? Math.floor(ms / 1000) : Math.ceil(ms / 1000));
  return parts(t);
}

const parts = (s: number): string[] => [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60].map(pad);

const hm = (m: number): string => (m >= 60 ? `${Math.floor(m / 60)}h ${pad(m % 60)}m` : `${m}m`);

/** Paint the clock and the progress (bar, ring, marks or the picture itself, by style); runs every 250 ms. */
function tick(): void {
  const f = focus;
  const clock = document.getElementById("clock");
  if (!f || !clock) return;
  shown(f).forEach((v, i) => { const c = clock.children[i]; if (c) c.textContent = v; });
  // Count-down: the share of the lock-in done. Count-up: the share of the current hour.
  const e = elapsed(f);
  const p = f.planned_minutes === null ? (e % 3600000) / 3600000 : Math.min(1, e / (f.planned_minutes * 60000));
  root.style.setProperty("--p", p.toFixed(4));
  document.querySelectorAll(".w-marks i").forEach((m, i, all) => m.classList.toggle("on", i < Math.round(p * all.length)));
  progress(p);
}

async function load(): Promise<void> {
  buckets ??= await invoke<{ buckets: string[] }>("quickadd_state").then((s) => s.buckets, () => []);
  const mine = ++seq;
  let at = 0;
  const [status, total] = await Promise.all([
    invoke<Focus | null>("focus_status").then((f) => {
      at = Date.now();
      return f;
    }),
    invoke<number>("focus_logged_today").catch(() => logged),
  ]);
  const next = status ? null : await invoke<typeof idle>("timer_idle").catch(() => idle);
  if (mine !== seq) return;
  const key = JSON.stringify([status && { ...status, elapsed_ms: 0, remaining_ms: 0 }, total, next]);
  const same = key === painted;
  painted = key;
  idle = next;
  focus = status;
  logged = total;
  anchorAt = at;
  if (focus) {
    endsAt = anchorAt + focus.remaining_ms;
    failed = "";
  } else asking = null;
  if (same) tick(); // nothing but the clock moved: keep an open question or picker
  else render();
}

/** Run a focus command; `focus-changed` brings the new state to both windows. */
function act(cmd: string): void {
  asking = null;
  invoke(cmd).catch(() => undefined).finally(load);
}

function start(): void {
  if (!idle || idle.read_only) return;
  failed = "";
  invoke("focus_start", { minutes: idle.minutes, label: null }).then(load, (e) => {
    failed = String(e);
    render();
  });
}

/** The stop question, inline: this window is too small for a popover. */
function question(f: Focus): HTMLElement {
  const m = Math.floor(elapsed(f) / 60000);
  const back = (): void => { asking = null; render(); };
  const a: Ask = asking === "discard"
    ? { title: `Throw away ${hm(m)}?`, detail: "Nothing gets logged. This can't be undone.", confirm: "Throw away", danger: true, cancel: "Keep going", onConfirm: () => act("focus_discard"), onCancel: back }
    : {
        title: "Stop the focus session?",
        detail: m > 0 ? `${hm(m)} so far.` : "Less than a minute so far, so nothing gets logged.",
        confirm: m > 0 ? `Log ${hm(m)}` : "Stop",
        cancel: "Keep going",
        onConfirm: () => act("focus_stop"),
        onCancel: back,
        extra: m > 0 ? { label: "Don't log", onClick: () => { asking = "discard"; render(); } } : undefined,
      };
  return askPanel(a);
}

function render(): void {
  const f = focus;
  const btn = (label: string, icon: IconName, fn: () => void, cls = ""): HTMLButtonElement =>
    h("button", { class: `w-ib ${cls}`, type: "button", "aria-label": label, title: label, onclick: fn }, ic(icon));
  const close = btn("Back to the main window", "x", () => void invoke("timer_close"));
  root.classList.toggle("asking", !!f && !!asking);
  if (!f) {
    progress(0);
    root.style.setProperty("--p", "0");
    const readOnly = idle?.read_only ?? false;
    const go = btn("Start (Space)", "play", start, "main");
    go.disabled = !idle || readOnly;
    if (readOnly) go.title = "This vault is read-only.";
    const [hh, mm, ss] = parts((idle?.minutes ?? logged) * 60);
    face.replaceChildren(
      h("div", { class: "w-in" },
        progressMarks(),
        h("div", { class: "w-top" },
          h("p", { class: "w-clock", role: "timer", title: idle?.minutes == null ? "Total today" : "Length" }, h("span", {}, hh), h("span", {}, mm), h("span", {}, ss))),
        h("div", { class: "w-low" }, h("p", { class: failed ? "w-task err" : "w-task", role: "status", title: failed }, failed))),
      h("div", { class: "w-ctl" }, go, close));
    return;
  }
  if (asking) {
    face.replaceChildren(question(f));
    return;
  }
  // Only a pause gets a word: a running clock says enough by moving.
  const subject = f.nudge !== null ? "Narai is asking something in the main window."
    : f.drift_paused ? "Paused while distracted"
    : f.paused ? "Paused"
    : [f.label, f.bucket !== null ? bucketLabel(f.bucket) : null].filter(Boolean).join(", ");
  const pick: HTMLButtonElement = btn(`List: ${bucketLabel(f.bucket)}`, "folder", () =>
    openBucketTree({ anchor: pick, buckets: buckets ?? [], current: f.bucket, allowNone: true, onPick: (b) => void invoke("focus_bucket", { bucket: b }) }));
  face.replaceChildren(
    h("div", { class: "w-in" },
      progressMarks(),
      h("div", { class: "w-top" },
        h("p", { class: "w-clock", id: "clock", role: "timer", title: f.planned_minutes === null ? "Total today" : "Time left" }, h("span", {}), h("span", {}), h("span", {}))),
      h("div", { class: "w-low" }, h("p", { class: "w-task", title: subject }, subject))),
    h("div", { class: "w-ctl" },
      stopped(f) ? btn("Resume (Space)", "play", () => act("focus_resume"), "main") : btn("Pause (Space)", "pause", () => act("focus_pause"), "main"),
      btn("Stop", "stop", () => { asking = "stop"; render(); }),
      pick,
      close));
  tick();
}

// Space starts, pauses and resumes; Esc backs out of the stop question.
addEventListener("keydown", (e) => {
  if (!focus) {
    if (e.key === " " && !e.repeat && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      start();
    }
    return;
  }
  if (e.key === "Escape" && asking) {
    asking = null;
    render();
  } else if (e.key === " " && !asking && !(e.target instanceof HTMLButtonElement)) {
    e.preventDefault();
    act(stopped(focus) ? "focus_resume" : "focus_pause");
  }
});

setInterval(tick, 250);
window.__TAURI__.event.listen("focus-changed", () => load());
window.__TAURI__.event.listen("focus-finished", () => load());
window.__TAURI__.event.listen("logged-today", () => load());

load().then(() => requestAnimationFrame(() => invoke("ready")));

export {};
