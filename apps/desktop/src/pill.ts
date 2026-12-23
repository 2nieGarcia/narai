// The floating pill: the lock-in clock in a small always-on-top window, with play and pause.
// The session lives in Rust; this page shows it and follows `focus-changed` like the pop-out timer.
import { ic } from "./ui/dom.js";
import "./ui/small.js";

interface Focus {
  bucket: string | null;
  planned_minutes: number | null;
  elapsed_ms: number;
  remaining_ms: number;
  paused: boolean;
  drift_paused: boolean;
}

const time = document.getElementById("pill-time")!;
const btn = document.getElementById("pill-btn") as HTMLButtonElement;
const bar = document.getElementById("pill-bar")!;
const low = document.getElementById("pill-low")!;
let focus: Focus | null = null;
/** When the clock hits zero, in this page's clock; reset on every answer from Rust. */
let endsAt = 0;
/** When the last answer arrived; count-up time is measured from here. */
let anchorAt = 0;
/** Minutes already logged today; count-up shows them plus the running session, like the dashboard. */
let logged = 0;
/** Numbers each load() so only the latest answer is applied. */
let seq = 0;

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

const stopped = (f: Focus): boolean => f.paused || f.drift_paused;

/** M:SS under an hour, H:MM:SS from one hour. */
function clock(ms: number, round: (s: number) => number): string {
  const total = Math.max(0, round(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  return total >= 3600
    ? `${Math.floor(total / 3600)}:${pad(Math.floor(total / 60) % 60)}:${pad(total % 60)}`
    : `${Math.floor(total / 60)}:${pad(total % 60)}`;
}

const bucketEl = document.getElementById("pill-bucket")!;

function paint(): void {
  const f = focus;
  bucketEl.hidden = !f || f.bucket === null;
  bucketEl.textContent = f && f.bucket !== null ? (f.bucket ? f.bucket.replaceAll("/", " › ") : "Tasks") : "";
  if (!f) {
    time.textContent = "--:--";
    time.classList.remove("paused");
    time.title = "";
    low.hidden = true;
    bar.hidden = true;
    return;
  }
  const down = f.planned_minutes !== null;
  const pausedNow = stopped(f);
  const elapsed = f.elapsed_ms + (pausedNow ? 0 : Date.now() - anchorAt);
  const left = pausedNow ? f.remaining_ms : endsAt - Date.now();
  // Count-down rounds up; count-up rounds down, as the dashboard does.
  time.textContent = down ? clock(left, Math.ceil) : clock(logged * 60000 + elapsed, Math.floor);
  time.title = down ? "Time left" : "Total today";
  time.classList.toggle("paused", pausedNow);
  low.hidden = false;
  const does = pausedNow ? "Resume" : "Pause";
  // Swapped only when it changes: a new icon under the mouse would lose the click.
  if (btn.ariaLabel !== does || !btn.firstChild) btn.replaceChildren(ic(pausedNow ? "play" : "pause", 14));
  btn.ariaLabel = does;
  btn.title = does;
  bar.hidden = !down;
  if (down) bar.style.width = `${Math.min(100, (elapsed / (f.planned_minutes! * 60000)) * 100)}%`;
}

async function load(): Promise<void> {
  const mine = ++seq;
  let at = 0;
  // Applied together, so a just-finished session is never counted twice or dropped for a frame.
  const [status, total] = await Promise.all([
    invoke<Focus | null>("focus_status").then((f) => {
      at = Date.now();
      return f;
    }),
    invoke<number>("focus_logged_today").catch(() => logged),
  ]);
  if (mine !== seq) return;
  focus = status;
  logged = total;
  anchorAt = at;
  if (focus) endsAt = anchorAt + focus.remaining_ms;
  paint();
}

btn.onclick = () => {
  if (!focus) return;
  invoke(stopped(focus) ? "focus_resume" : "focus_pause").catch(() => undefined).finally(load);
};

setInterval(() => {
  if (focus && !stopped(focus)) paint();
}, 250);

// The window is a fixed size no longer: it follows the pill, so nothing is cut off (#52).
const pill = document.getElementById("pill")!;
const fit = (): void => {
  const r = pill.getBoundingClientRect();
  invoke("pill_fit", { width: Math.ceil(r.width) + 4, height: Math.ceil(r.height) + 4 }).catch(() => undefined);
};
new ResizeObserver(fit).observe(pill);

window.__TAURI__.event.listen("focus-changed", () => load());
window.__TAURI__.event.listen("focus-finished", () => load());
window.__TAURI__.event.listen("logged-today", () => load());
// The dashboard stops refreshing while hidden; the pill still has to notice a new day.
setInterval(load, 60_000);

load().then(fit);

export {};
