// Quick-add pill: keyboard only. Type a task; "/word" picks a bucket or a due day; Tab opens the
// bucket picker, the arrow keys step through buckets; "/bucket Name" makes a bucket inside the
// current one; Enter adds; Escape (or the shortcut again) closes.
import "./ui/small.js";
import { parseLine, slug, unknownWarning, type DueWords, type Parsed } from "./ui/add-line.js";
import { openBucketTree } from "./ui/bucket-tree.js";
import { parseIso } from "./ui/fmt.js";
import { enterTakesTag, tagSuggestions } from "./ui/tags.js";

const text = document.getElementById("text") as HTMLInputElement;
const chip = document.getElementById("bucket") as HTMLElement;
const dueChip = document.getElementById("due") as HTMLElement;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const close = () => window.__TAURI__.window.getCurrentWindow().close();

let buckets: string[] = [""];
let tags: string[] = [];
/** The bucket picked with Tab or the arrows; a "/word" in the text narrows it. */
let picked = "";
const label = (b: string): string => (b ? b.replaceAll("/", " › ") : "Tasks");

/** Sent by Rust, counted from the app's today, which a late day start keeps behind the clock. */
let dueWords: DueWords = [];

/** "/bucket Name" -> the new bucket's full path under the picked bucket; "" when the name is missing; null when not a /bucket line. */
function newBucket(): string | null {
  const m = /^\s*\/bucket(?:\s+(.*))?$/i.exec(text.value);
  if (!m) return null;
  const name = (m[1] ?? "").trim();
  return name ? (picked ? `${picked}/${name}` : name) : "";
}

const parse = (): Parsed => parseLine(text.value, { buckets, picked, dueWords });

const dueLong = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" });

function paint(): void {
  const nb = newBucket();
  if (nb !== null) {
    chip.textContent = nb ? "New bucket: " + label(nb) : "New bucket: type a name";
    dueChip.hidden = true;
    return;
  }
  const p = parse();
  chip.textContent = label(p.bucket);
  dueChip.hidden = !p.due;
  dueChip.textContent = p.due ? `Due ${dueLong.format(parseIso(p.due))}` : "";
}

void invoke<{ current_bucket: string | null; buckets: string[]; tags: string[]; due_words: DueWords }>("quickadd_state").then((s) => {
  dueWords = s.due_words;
  buckets = ["", ...s.buckets];
  tags = s.tags;
  picked = buckets.includes(s.current_bucket ?? "") ? (s.current_bucket ?? "") : "";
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

// ---- Autocomplete: the "/word" under the caret lists due commands and buckets, a "#word" lists tags. ----
const listEl = document.getElementById("list") as HTMLElement;
const ghostEl = document.getElementById("ghost") as HTMLElement;
interface Sugg {
  cmd: string;
  right: string;
  bucket: boolean;
  /** "#" for a tag; commands start with "/". */
  sigil?: "#";
}
let sugg: Sugg[] = [];
let hi = 0;
let typed = "";
let range: [number, number] = [0, 0];
let dismissed = false;

function candidates(): Sugg[] {
  const due = ["today", "tomorrow", "mon", "tue", "wed", "thu", "fri", "sat", "sun"].map((cmd) => ({
    cmd,
    right: dueWords.find(([w]) => w === cmd)?.[1] ?? "",
    bucket: false,
  }));
  const bs = buckets.map((b) => ({ cmd: slug(b), right: label(b), bucket: true }));
  return [{ cmd: "bucket", right: "New bucket here", bucket: false }, ...due, ...bs];
}

function refresh(): void {
  const v = text.value;
  const caret = text.selectionStart ?? v.length;
  let s = caret;
  while (s > 0 && !/\s/.test(v[s - 1]!)) s--;
  let e = caret;
  while (e < v.length && !/\s/.test(v[e]!)) e++;
  const word = v.slice(s, e);
  sugg = [];
  if (!dismissed && word.startsWith("/")) {
    range = [s, e];
    typed = word.slice(1).toLowerCase();
    const all = candidates();
    const pre = all.filter((c) => c.cmd.startsWith(typed) || (c.bucket && c.cmd.split("/").pop()!.startsWith(typed)));
    sugg = [...pre, ...all.filter((c) => c.cmd.includes(typed) && !pre.includes(c))].slice(0, 6);
  } else if (!dismissed && word.startsWith("#")) {
    range = [s, e];
    typed = word.slice(1).toLowerCase();
    sugg = tagSuggestions(word, tags).map((cmd) => ({ cmd, right: "", bucket: false, sigil: "#" }));
  }
  hi = Math.min(hi, Math.max(sugg.length - 1, 0));
  renderList();
}

function renderList(): void {
  listEl.hidden = sugg.length === 0;
  listEl.replaceChildren(
    ...sugg.map((c, i) => {
      const row = document.createElement("div");
      row.className = "qa-opt" + (i === hi ? " on" : "");
      row.setAttribute("role", "option");
      const name = document.createElement("span");
      const lead = c.cmd.toLowerCase().startsWith(typed) ? typed.length : 0;
      const b = document.createElement("b");
      b.textContent = (c.sigil ?? "/") + c.cmd.slice(0, lead);
      name.append(b, c.cmd.slice(lead));
      const right = document.createElement("span");
      right.className = "qa-r";
      right.textContent = c.right;
      row.append(name, right);
      if (c.bucket) {
        const tag = document.createElement("span");
        tag.className = "qa-tag";
        tag.textContent = "bucket";
        row.append(tag);
      }
      row.addEventListener("mousedown", (ev) => {
        ev.preventDefault();
        hi = i;
        complete();
      });
      return row;
    }),
  );
  // Ghost text: the rest of the highlighted command, only when typing at the end.
  const top = sugg[hi];
  const atEnd = text.selectionStart === text.value.length && range[1] === text.value.length;
  const rest = top && atEnd && top.cmd.toLowerCase().startsWith(typed) ? top.cmd.slice(typed.length) : "";
  const hidden = document.createElement("i");
  hidden.textContent = text.value;
  ghostEl.replaceChildren(hidden, rest);
}

function complete(): void {
  const c = sugg[hi];
  if (!c) return;
  const ins = (c.sigil ?? "/") + c.cmd + " ";
  text.value = text.value.slice(0, range[0]) + ins + text.value.slice(range[1]).replace(/^\s+/, "");
  text.setSelectionRange(range[0] + ins.length, range[0] + ins.length);
  paint();
  refresh();
}

/** The text the "no such bucket" warning was shown for: Enter on the same text adds it as it is. */
let warned = "";
function warn(words: string[]): void {
  warned = text.value;
  const row = document.createElement("div");
  row.className = "qa-opt qa-warn";
  row.setAttribute("role", "alert");
  row.textContent = unknownWarning(words);
  listEl.hidden = false;
  listEl.replaceChildren(row);
}

let saving = false;
text.addEventListener("input", () => {
  dismissed = false;
  hi = 0;
  paint();
  refresh();
});
text.addEventListener("keyup", (e) => {
  if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) refresh();
});
text.addEventListener("click", refresh);
text.addEventListener("keydown", async (e) => {
  const open = sugg.length > 0;
  if (e.key === "Escape") {
    if (!open) return void close();
    dismissed = true;
    return refresh();
  }
  if (e.key === "Tab" && !e.shiftKey && !open) {
    e.preventDefault();
    return openBucketTree({
      anchor: chip,
      buckets: buckets.filter((b) => b !== ""),
      current: parse().bucket,
      allowNone: false,
      onPick: (b) => {
        picked = b ?? "";
        paint();
      },
    });
  }
  if (e.key === "Tab" || e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const by = e.key === "ArrowUp" || (e.key === "Tab" && e.shiftKey) ? -1 : 1;
    if (!open) return step(by);
    if (e.key === "Tab" && !e.shiftKey) return complete();
    hi = (hi + by + sugg.length) % sugg.length;
    return renderList();
  }
  const takes = (): boolean => sugg[hi]!.sigil ? enterTakesTag(typed, sugg.map((c) => c.cmd), hi) : sugg[hi]!.cmd !== typed;
  if (e.key === "Enter" && open && takes()) {
    e.preventDefault();
    return complete();
  }
  if (e.key !== "Enter" || saving) return;
  const nb = newBucket();
  if (nb !== null) {
    if (!nb) return;
    saving = true;
    text.setCustomValidity("");
    try {
      await invoke("quickadd_bucket", { path: nb });
      const s = await invoke<{ buckets: string[]; tags: string[]; due_words: DueWords }>("quickadd_state");
      tags = s.tags;
      dueWords = s.due_words;
      buckets = ["", ...s.buckets];
      picked = buckets.includes(nb) ? nb : picked;
      text.value = "";
      paint();
      refresh();
    } catch (err) {
      text.setCustomValidity(String(err));
      text.reportValidity();
    } finally {
      saving = false;
    }
    return;
  }
  const p = parse();
  if (!p.task) return;
  if (p.unknown.length && warned !== text.value) return warn(p.unknown);
  saving = true;
  text.setCustomValidity("");
  try {
    await invoke("add_task", { text: p.task, due: p.due, bucket: p.bucket || null });
    await invoke("quickadd_done");
  } catch (err) {
    // Keep what was typed; show why it failed.
    text.setCustomValidity(String(err));
    text.reportValidity();
  } finally {
    saving = false;
  }
});
