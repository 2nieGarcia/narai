// "Now" notepad: the saved current bucket (or the running lock-in's label), its open tasks, then
// today's habits left to do. Keyboard only: arrows move, Enter checks the item off, Ctrl+Z undoes
// it, Tab opens the bucket picker (works without a lock-in), Escape closes.
import "./theme.js";
import { bucketLabel, openBucketTree } from "./ui/bucket-tree.js";
import { fmtDue, parseIso } from "./ui/fmt.js";

interface NextTask {
  text: string;
  bucket: string;
  line: number;
  raw_text: string;
  due: string | null;
}
interface NowHabit {
  name: string;
  slug: string;
}
interface CurrentView {
  current: string | null;
  locked_in: boolean;
  bucket: string | null;
  buckets: string[];
  next: NextTask[];
  habits: NowHabit[];
  date: string;
}
type Item = { task: NextTask } | { habit: NowHabit };

const now = document.getElementById("now")!;
const list = document.getElementById("list")!;
const keys = document.querySelector(".note-keys")!;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const pretty = (b: string): string => (b ? b.replaceAll("/", " › ") : "Tasks");

let view: CurrentView | null = null;
let sel = 0;
let picking = false;
let lastDone: Item | null = null;

const items = (): Item[] => (view ? [...view.next.map((task) => ({ task })), ...view.habits.map((habit) => ({ habit }))] : []);

function row(main: string, sub: string, selected: boolean, late = false): HTMLLIElement {
  const li = document.createElement("li");
  li.setAttribute("role", "option");
  li.setAttribute("aria-selected", String(selected));
  li.className = selected ? "sel" : "";
  const small = document.createElement("small");
  small.textContent = sub;
  small.classList.toggle("late", late);
  li.append(main, small);
  return li;
}

/** "Overdue · School › Math": when it is due, and its bucket unless that is the one shown. */
function taskSub(t: NextTask, v: CurrentView): string {
  const due = !t.due ? "" : t.due < v.date ? "Overdue" : t.due === v.date ? "Today" : fmtDue.format(parseIso(t.due));
  return [due, t.bucket === v.bucket ? "" : pretty(t.bucket)].filter(Boolean).join(" · ");
}

function paint(): void {
  if (!view) return;
  const v = view;
  const all = items();
  sel = Math.min(sel, Math.max(all.length - 1, 0));
  now.textContent = v.locked_in ? (v.current ?? bucketLabel(v.bucket)) : bucketLabel(v.bucket);
  if (v.next.length) now.textContent += ` · ${v.next.length} open`;
  now.classList.remove("idle");
  keys.textContent = "↑↓ · Enter done · Tab bucket · Esc";
  if (all.length) {
    list.replaceChildren(...all.map((it, i) => "task" in it
      ? row(`☐ ${it.task.text}`, taskSub(it.task, v), i === sel, !!it.task.due && it.task.due < v.date)
      : row(`○ ${it.habit.name}`, "habit", i === sel)));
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

async function check(it: Item, done: boolean): Promise<void> {
  try {
    if ("task" in it) {
      // The window reloads on the focus-changed event the command sends.
      await invoke("current_done", { line: it.task.line, rawText: it.task.raw_text, bucket: it.task.bucket || null, done });
    } else {
      await invoke("set_habit", { date: view!.date, name: it.habit.name, done });
      await load();
    }
  } catch (err) {
    now.textContent = String(err);
  }
}

function pickBucket(): void {
  if (!view) return;
  picking = true;
  openBucketTree({
    anchor: document.querySelector(".note-head")!,
    buckets: view.buckets,
    current: view.bucket,
    allowNone: true,
    onPick: (bucket) => void invoke("focus_bucket", { bucket }).catch((err) => { now.textContent = String(err); }),
    onClose: () => { picking = false; },
  });
}

document.addEventListener("keydown", async (e) => {
  if (picking) return; // the picker handles its own keys
  if (!view) return void (e.key === "Escape" && invoke("current_close"));
  const all = items();
  if (e.key === "Escape") return void invoke("current_close");
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (all.length) sel = (sel + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length;
    return paint();
  }
  if (e.key === "Tab") {
    e.preventDefault();
    return pickBucket();
  }
  if (e.key === "z" && (e.ctrlKey || e.metaKey) && lastDone) {
    const it = lastDone;
    lastDone = null;
    return check(it, false);
  }
  if (e.key !== "Enter") return;
  const it = all[sel];
  if (it) {
    lastDone = it;
    await check(it, true);
  }
});

window.__TAURI__.event.listen("focus-changed", () => void load());
window.__TAURI__.event.listen("focus-finished", () => void load());

void load();

export {};
