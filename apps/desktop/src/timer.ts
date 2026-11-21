// The pop-out lock-in timer: a big clock with pause, resume and stop. The session lives in Rust;
// this page only shows it, and follows `focus-changed` so it matches the main window.
// The finish chime plays in the main window only, so it sounds once.
import "./theme.js";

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
let confirmingStop = false;

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

function button(text: string, onclick: () => void, primary = false): HTMLButtonElement {
  const b = document.createElement("button");
  b.textContent = text;
  b.onclick = onclick;
  if (primary) b.className = "primary";
  return b;
}

function line(cls: string, text: string): HTMLParagraphElement {
  const p = document.createElement("p");
  p.className = cls;
  p.textContent = text;
  return p;
}

function clock(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  return total >= 3600
    ? `${Math.floor(total / 3600)}:${pad(Math.floor(total / 60) % 60)}:${pad(total % 60)}`
    : `${Math.floor(total / 60)}:${pad(total % 60)}`;
}

const stopped = (f: Focus): boolean => f.paused || f.drift_paused;

/** Time left when counting down, time so far when counting up. */
function shown(f: Focus): string {
  if (f.planned_minutes === null) return clock(f.elapsed_ms + (stopped(f) ? 0 : Date.now() - anchorAt));
  return clock(stopped(f) ? f.remaining_ms : endsAt - Date.now());
}

/** Bucket paths for the picker, fetched once ("" = root Tasks). */
let buckets: string[] | null = null;

/** Which bucket the lock-in is for; switching keeps the clock running. */
function bucketPicker(f: Focus): HTMLSelectElement {
  const sel = document.createElement("select");
  sel.className = "bucket-pick";
  sel.ariaLabel = "Bucket";
  sel.add(new Option("No bucket", "\u0000", false, f.bucket === null));
  for (const b of ["", ...(buckets ?? [])]) sel.add(new Option(b ? b.replaceAll("/", " › ") : "Tasks", b, false, f.bucket === b));
  // focus_bucket sends focus-changed, which reloads this page.
  sel.onchange = () => void invoke("focus_bucket", { bucket: sel.value === "\u0000" ? null : sel.value });
  return sel;
}

async function load(): Promise<void> {
  buckets ??= await invoke<{ buckets: string[] }>("quickadd_state").then((s) => s.buckets, () => []);
  focus = await invoke<Focus | null>("focus_status");
  anchorAt = Date.now();
  if (focus) endsAt = anchorAt + focus.remaining_ms;
  render();
}

/** Run a focus command; `focus-changed` brings the new state to both windows. */
function act(cmd: string): void {
  confirmingStop = false;
  invoke(cmd).catch(() => undefined).finally(load);
}

function render(): void {
  if (!focus) {
    root.replaceChildren(line("meta", "No lock-in running."));
    return;
  }
  const f = focus;
  const time = line("clock", shown(f));
  time.id = "clock";
  time.setAttribute("role", "timer");
  const controls = document.createElement("div");
  controls.className = "row";
  if (confirmingStop) {
    controls.append(
      line("meta", "Stop now? Log the minutes you did, or throw this session away."),
      button("Keep going", () => { confirmingStop = false; render(); }, true),
      button("Stop and log", () => act("focus_stop")),
      button("Stop, don't log", () => act("focus_discard")),
    );
  } else {
    controls.append(
      stopped(f) ? button("Resume", () => act("focus_resume"), true) : button("Pause", () => act("focus_pause")),
      button("Stop", () => { confirmingStop = true; render(); }),
    );
  }
  const close = button("×", () => invoke("timer_close"));
  close.className = "icon close";
  close.ariaLabel = "Put the timer back in the main window";
  close.title = "Back to the main window";
  const parts: (HTMLElement | false)[] = [
    close,
    line("focus-label", f.label ?? (f.planned_minutes === null ? "Counting up" : "Locked in")),
    bucketPicker(f),
    time,
    stopped(f) && line("meta", f.drift_paused ? "Paused while you drifted" : "Paused"),
    f.nudge !== null && line("meta", "Keel is asking something in the main window."),
    controls,
  ];
  root.replaceChildren(...parts.filter((p): p is HTMLElement => p !== false));
}

setInterval(() => {
  const time = document.getElementById("clock");
  if (time && focus && !stopped(focus)) time.textContent = shown(focus);
}, 250);

window.__TAURI__.event.listen("focus-changed", () => load());
window.__TAURI__.event.listen("focus-finished", () => load());

load().then(() => requestAnimationFrame(() => invoke("ready")));

export {};
