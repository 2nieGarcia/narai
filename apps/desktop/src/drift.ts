// The drift card: a small window on top of the distraction. Rust fills in the text and the window
// title, and closes the card once the user answers, here or in the main window.
import "./ui/small.js";

declare global {
  interface Window {
    __DRIFT__?: { text: string; window: string };
  }
}

interface Focus {
  label: string | null;
  bucket: string | null;
  /** null = counting up. */
  planned_minutes: number | null;
  elapsed_ms: number;
  remaining_ms: number;
  paused: boolean;
  drift_paused: boolean;
}

const $ = (id: string) => document.getElementById(id)!;
let focus: Focus | null = null;
let endsAt = 0;
let anchorAt = 0;

function clock(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  return total >= 3600
    ? `${Math.floor(total / 3600)}:${pad(Math.floor(total / 60) % 60)}:${pad(total % 60)}`
    : `${Math.floor(total / 60)}:${pad(total % 60)}`;
}

const stopped = (f: Focus): boolean => f.paused || f.drift_paused;

function shown(f: Focus): string {
  if (f.planned_minutes === null) return `${clock(f.elapsed_ms + (stopped(f) ? 0 : Date.now() - anchorAt))} in`;
  return `${clock(stopped(f) ? f.remaining_ms : endsAt - Date.now())} left`;
}

async function load(): Promise<void> {
  focus = await window.__TAURI__.core.invoke<Focus | null>("focus_status");
  anchorAt = Date.now();
  if (focus) endsAt = anchorAt + focus.remaining_ms;
  $("ctx").hidden = !focus;
  if (!focus) return;
  const task = $("task");
  task.replaceChildren("Working on ");
  const b = document.createElement("b");
  const where = focus.bucket === null ? null : focus.bucket ? focus.bucket.replaceAll("/", " › ") : "Tasks";
  b.textContent = focus.label ?? where ?? "Focusing";
  task.append(b);
  if (focus.label && where) task.append(`, ${where}`);
  $("time").textContent = shown(focus);
}

$("text").textContent = window.__DRIFT__?.text ?? "You got distracted. Back to work?";
$("where").textContent = window.__DRIFT__?.window ?? "";
const invoke = (cmd: string) => void window.__TAURI__.core.invoke(cmd);
$("back").addEventListener("click", () => invoke("focus_dismiss"));
$("stop").addEventListener("click", () => invoke("focus_stop"));
$("back").focus();

setInterval(() => {
  if (focus && !stopped(focus)) $("time").textContent = shown(focus);
}, 250);
window.__TAURI__.event.listen("focus-changed", () => void load());
window.__TAURI__.event.listen("focus-finished", () => void load());
void load();
