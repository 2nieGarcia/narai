// Quick-add pill: keyboard only. Type a task; "/word" picks a bucket or a due day; Tab or the
// arrow keys switch bucket; Enter adds; Escape (or the shortcut again) closes.
import "./theme.js";

const text = document.getElementById("text") as HTMLInputElement;
const chip = document.getElementById("bucket") as HTMLElement;
const dueChip = document.getElementById("due") as HTMLElement;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const close = () => window.__TAURI__.window.getCurrentWindow().close();

let buckets: string[] = [""];
/** The bucket picked with Tab or the arrows; a "/word" in the text narrows it. */
let picked = "";
const label = (b: string): string => (b ? b.replaceAll("/", " › ") : "Tasks");

const iso = (d: Date): string =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/** "/today", "/tomorrow" (or "/tmr"), "/mon".."/sun" (the next one) -> YYYY-MM-DD. */
function dueFor(word: string): string | null {
  const d = new Date();
  if (word === "today") return iso(d);
  if (word === "tomorrow" || word === "tmr") return iso(new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1));
  const day = DAYS.indexOf(word.slice(0, 3));
  if (day < 0 || word.length < 3) return null;
  const ahead = (day - d.getDay() + 7) % 7 || 7;
  return iso(new Date(d.getFullYear(), d.getMonth(), d.getDate() + ahead));
}

/** Buckets matching a "/word": the last part starting with it first, then any part containing it. */
function bucketsFor(word: string): string[] {
  const w = word.toLowerCase();
  const name = (b: string): string => (b ? b.toLowerCase() : "tasks");
  const starts = buckets.filter((b) => name(b).split("/").pop()!.startsWith(w));
  return [...starts, ...buckets.filter((b) => name(b).includes(w) && !starts.includes(b))];
}

interface Parsed {
  task: string;
  bucket: string;
  due: string | null;
  /** Buckets the "/word" matched, so Tab cycles only those. */
  matches: string[] | null;
}

function parse(): Parsed {
  let bucket = picked;
  let due: string | null = null;
  let matches: string[] | null = null;
  const keep: string[] = [];
  for (const word of text.value.split(/\s+/)) {
    const cmd = word.startsWith("/") && word.length > 1 ? word.slice(1).toLowerCase() : null;
    const d = cmd ? dueFor(cmd) : null;
    const found = cmd && !d ? bucketsFor(cmd) : [];
    if (d) due = d;
    else if (found.length) {
      matches = found;
      bucket = found.includes(picked) ? picked : found[0]!;
    } else keep.push(word);
  }
  return { task: keep.join(" ").trim(), bucket, due, matches };
}

function paint(): void {
  const p = parse();
  chip.textContent = label(p.bucket);
  chip.classList.toggle("on", p.matches !== null);
  dueChip.hidden = !p.due;
  dueChip.textContent = p.due ?? "";
}

void invoke<{ last_bucket: string; buckets: string[] }>("quickadd_state").then((s) => {
  buckets = ["", ...s.buckets];
  picked = buckets.includes(s.last_bucket) ? s.last_bucket : "";
  paint();
  text.focus();
});

function step(by: number): void {
  const p = parse();
  const list = p.matches ?? buckets;
  const at = list.indexOf(p.bucket);
  picked = list[(at + by + list.length) % list.length] ?? "";
  paint();
}

let saving = false;
text.addEventListener("input", paint);
text.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") return void close();
  if (e.key === "Tab" || e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    return step(e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey) ? -1 : 1);
  }
  if (e.key !== "Enter" || saving) return;
  const p = parse();
  if (!p.task) return;
  saving = true;
  text.setCustomValidity("");
  try {
    await invoke("add_task", { text: p.task, due: p.due, bucket: p.bucket || null });
    await invoke("quickadd_done", { bucket: p.bucket });
  } catch (err) {
    // Keep what was typed; show why it failed.
    text.setCustomValidity(String(err));
    text.reportValidity();
  } finally {
    saving = false;
  }
});
