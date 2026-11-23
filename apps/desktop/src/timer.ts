// The pop-out lock-in timer (#58): the clock first, sized to the window, then what the lock-in is
// for and two real buttons. The session lives in Rust; this page only shows it, and follows
// `focus-changed` so it matches the main window. The finish chime plays in the main window only.
import "./theme.js";
import { bucketLabel, openBucketTree } from "./ui/bucket-tree.js";
import { askPanel, type Ask } from "./ui/confirm.js";
import { h, ic } from "./ui/dom.js";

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
let focus: Focus | null = null;
/** When the clock hits zero, in this page's clock; reset on every answer from Rust. */
let endsAt = 0;
/** When the last answer arrived; count-up time is measured from here. */
let anchorAt = 0;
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

/** Time left when counting down, time so far when counting up. With hours showing, the seconds sit back. */
function shown(f: Focus): [string, string] {
  const ms = f.planned_minutes === null ? elapsed(f) : stopped(f) ? f.remaining_ms : endsAt - Date.now();
  const t = Math.max(0, f.planned_minutes === null ? Math.floor(ms / 1000) : Math.ceil(ms / 1000));
  const s = `:${pad(t % 60)}`;
  return t >= 3600 ? [`${Math.floor(t / 3600)}:${pad(Math.floor(t / 60) % 60)}`, s] : [`${Math.floor(t / 60)}${s}`, ""];
}

const hm = (m: number): string => (m >= 60 ? `${Math.floor(m / 60)}h ${pad(m % 60)}m` : `${m}m`);

/** Paint the clock and the progress line; runs every 250 ms. */
function tick(): void {
  const f = focus;
  const clock = document.getElementById("clock");
  if (!f || !clock) return;
  const [big, sec] = shown(f);
  clock.firstElementChild!.textContent = big;
  clock.lastElementChild!.textContent = sec;
  // The clock fills the width it has: a font size from the number of characters showing.
  clock.style.setProperty("--n", String(big.length + sec.length * 0.6));
  const bar = document.getElementById("tprog");
  if (bar && f.planned_minutes !== null) bar.style.transform = `scaleX(${Math.min(1, elapsed(f) / (f.planned_minutes * 60000))})`;
}

async function load(): Promise<void> {
  buckets ??= await invoke<{ buckets: string[] }>("quickadd_state").then((s) => s.buckets, () => []);
  focus = await invoke<Focus | null>("focus_status");
  anchorAt = Date.now();
  if (focus) endsAt = anchorAt + focus.remaining_ms;
  else asking = null;
  render();
}

/** Run a focus command; `focus-changed` brings the new state to both windows. */
function act(cmd: string): void {
  asking = null;
  invoke(cmd).catch(() => undefined).finally(load);
}

function status(f: Focus): [string, string] {
  if (f.drift_paused) return ["Paused while you drifted", "pause"];
  if (f.paused) return ["Paused", "pause"];
  return [f.planned_minutes === null ? "Counting up" : "Locked in", "run"];
}

/** The stop question, inline: this window is too small for a popover. */
function question(f: Focus): HTMLElement {
  const m = Math.floor(elapsed(f) / 60000);
  const back = (): void => { asking = null; render(); };
  const a: Ask = asking === "discard"
    ? { title: `Throw away ${hm(m)}?`, detail: "Nothing gets logged. This can't be undone.", confirm: "Throw away", danger: true, cancel: "Keep going", onConfirm: () => act("focus_discard"), onCancel: back }
    : {
        title: "Stop the lock-in?",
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
  const close = h("button", { class: "btn icon tclose", "aria-label": "Put the timer back in the main window", title: "Back to the main window", onclick: () => void invoke("timer_close") }, ic("x", 14));
  const f = focus;
  if (!f) {
    root.replaceChildren(h("header", { class: "thead" }, h("span", { class: "tstate" }, "Keel"), close), h("p", { class: "tempty" }, "No lock-in running."));
    return;
  }
  const [word, tone] = status(f);
  const head = h("header", { class: "thead" }, h("span", { class: `tstate ${tone}` }, word), close);
  if (asking) {
    // The question needs the whole window when it is small; the header comes back with the clock.
    root.replaceChildren(question(f));
    return;
  }
  const pick = h("button", {
    class: "tbucket", "aria-haspopup": "listbox", title: "The bucket this lock-in is for",
    onclick: () => openBucketTree({ anchor: pick, buckets: buckets ?? [], current: f.bucket, allowNone: true, onPick: (b) => void invoke("focus_bucket", { bucket: b }) }),
  }, h("span", { class: "tbl" }, bucketLabel(f.bucket)), ic("chev", 12));
  const pauseBtn = stopped(f)
    ? h("button", { class: "btn accent", onclick: () => act("focus_resume") }, ic("play", 14), h("span", { class: "tl" }, "Resume"))
    : h("button", { class: "btn", onclick: () => act("focus_pause") }, ic("pause", 14), h("span", { class: "tl" }, "Pause"));
  root.replaceChildren(
    head,
    h("p", { class: `tclock ${tone}`, id: "clock", role: "timer" }, h("span", {}), h("span", { class: "tsec" })),
    h("div", { class: "tmeta" },
      f.nudge !== null
        ? h("span", { class: "tnudge" }, "Keel is asking something in the main window.")
        : [f.label && h("span", { class: "tlabel" }, f.label), pick]),
    h("div", { class: "tacts" }, pauseBtn,
      h("button", { class: "btn", onclick: () => { asking = "stop"; render(); } }, ic("stop", 14), h("span", { class: "tl" }, "Stop"))),
    ...(f.planned_minutes !== null ? [h("i", { class: "tprog", id: "tprog", "aria-hidden": "true" })] : []),
  );
  tick();
}

// Space pauses and resumes; Esc backs out of the stop question.
addEventListener("keydown", (e) => {
  if (!focus) return;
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

load().then(() => requestAnimationFrame(() => invoke("ready")));

export {};
