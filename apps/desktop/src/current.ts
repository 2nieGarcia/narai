// "Now" notepad: the running lock-in, then the tasks left in its bucket. Keyboard only:
// arrows move, Enter checks the task off, Ctrl+Z undoes it, Tab opens the bucket picker
// (switches the lock-in's bucket without touching the clock), Escape closes.
import "./theme.js";

interface NextTask {
  text: string;
  bucket: string;
  line: number;
  raw_text: string;
}
interface CurrentView {
  current: string | null;
  locked_in: boolean;
  bucket: string | null;
  buckets: string[];
  next: NextTask[];
}

const now = document.getElementById("now")!;
const list = document.getElementById("list")!;
const keys = document.querySelector(".note-keys")!;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const pretty = (b: string): string => (b ? b.replaceAll("/", " › ") : "Tasks");

let view: CurrentView | null = null;
let sel = 0;
/** Picking a bucket instead of looking at tasks. */
let picking = false;
let lastDone: NextTask | null = null;

function row(main: string, sub: string, selected: boolean): HTMLLIElement {
  const li = document.createElement("li");
  li.setAttribute("role", "option");
  li.setAttribute("aria-selected", String(selected));
  li.className = selected ? "sel" : "";
  const small = document.createElement("small");
  small.textContent = sub;
  li.append(main, small);
  return li;
}

function paint(): void {
  if (!view) return;
  const v = view;
  const items = picking ? v.buckets : v.next;
  sel = Math.min(sel, Math.max(items.length - 1, 0));
  const label = v.current ?? (v.bucket !== null ? pretty(v.bucket) : "Locked in");
  now.textContent = picking ? "Switch bucket" : v.locked_in ? label : "No lock-in running";
  now.classList.toggle("idle", !v.locked_in && !picking);
  keys.textContent = picking
    ? "↑↓ · Enter pick · Esc back"
    : v.locked_in ? `${v.bucket !== null ? pretty(v.bucket) : "No bucket"} · Tab switch` : "↑↓ · Enter done · Esc";
  if (picking) {
    list.replaceChildren(...v.buckets.map((b, i) => row(b === v.bucket ? `● ${pretty(b)}` : pretty(b), "", i === sel)));
  } else if (v.next.length) {
    list.replaceChildren(...v.next.map((t, i) => row(`☐ ${t.text}`, t.bucket === v.bucket ? "" : pretty(t.bucket), i === sel)));
  } else {
    list.replaceChildren(Object.assign(document.createElement("li"), { className: "empty", textContent: "Nothing open here. Nice." }));
  }
  list.querySelector(".sel")?.scrollIntoView({ block: "nearest" });
}

async function load(): Promise<void> {
  try {
    view = await invoke<CurrentView>("current_view");
  } catch (err) {
    now.textContent = String(err);
    view = null;
    list.replaceChildren();
    return;
  }
  paint();
}

async function check(t: NextTask, done: boolean): Promise<void> {
  try {
    // The window reloads on the focus-changed event the command sends.
    await invoke("current_done", { line: t.line, rawText: t.raw_text, bucket: t.bucket || null, done });
  } catch (err) {
    now.textContent = String(err);
  }
}

document.addEventListener("keydown", async (e) => {
  if (!view) return void (e.key === "Escape" && invoke("current_close"));
  const items = picking ? view.buckets : view.next;
  if (e.key === "Escape") {
    if (picking) {
      picking = false;
      sel = 0;
      return paint();
    }
    return void invoke("current_close");
  }
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (items.length) sel = (sel + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
    return paint();
  }
  if (e.key === "Tab" && view.locked_in) {
    e.preventDefault();
    picking = !picking;
    sel = picking ? Math.max(view.buckets.indexOf(view.bucket ?? ""), 0) : 0;
    return paint();
  }
  if (e.key === "z" && (e.ctrlKey || e.metaKey) && lastDone && !picking) {
    const t = lastDone;
    lastDone = null;
    return check(t, false);
  }
  if (e.key !== "Enter") return;
  if (picking) {
    const b = view.buckets[sel];
    picking = false;
    sel = 0;
    if (b !== undefined) await invoke("focus_bucket", { bucket: b });
    return;
  }
  const t = view.next[sel];
  if (t) {
    lastDone = t;
    await check(t, true);
  }
});

window.__TAURI__.event.listen("focus-changed", () => void load());
window.__TAURI__.event.listen("focus-finished", () => void load());

void load();

export {};
