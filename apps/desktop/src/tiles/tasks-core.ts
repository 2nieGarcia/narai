// Tasks tile, part 1: view state, grouping, and every command (tasks, steps, buckets, drag commits).
// The UI parts live in tasks-parts.ts, tasks-views.ts and tasks.ts.
import { act, announce, isWritable, once, render, saveUi, swapRender, today, ui, view } from "../app.js";
import { addDays, iso, parseIso } from "../ui/fmt.js";
import type { Where } from "../ui/drag.js";
import { flipOnly } from "../ui/motion.js";
import { sameTag, tagsOf, withoutTags } from "../ui/tags.js";
import { dropToast, toast } from "../ui/toast.js";
import type { Task, TodayScreen } from "../types.js";

export const S = (): TodayScreen => today() as TodayScreen;

/** Transient view state: what is open, being named or confirmed. Not remembered across launches. */
export const st: {
  open: string | null;
  newIn: string | null;
  newBucketIn: string | null;
  renaming: string | null;
  focusStep: string | null;
  addDue: string | undefined;
  addBucket: string;
  draft: string;
  /** Groups shown whole although the list is very long. */
  whole: Set<string>;
} = { open: null, newIn: null, newBucketIn: null, renaming: null, focusStep: null, addDue: undefined, addBucket: "", draft: "", whole: new Set() };

// ---------- task identity ----------
// `id` (raw text + nth duplicate) survives moves and re-orders, so a dropped task can glide.
// `okey` (bucket + position in its file) survives renames and re-dating, so an open peek stays open.
const byId = new Map<string, Task>();
const ids = new Map<Task, { id: string; okey: string }>();
/** The bucket and text of the open task, to find it again when its file changed somewhere else. */
let opened: { bucket: string; raw: string } | null = null;
export function indexTasks(): void {
  const before = new Set([...ids.keys()].map((t) => `${t.bucket}\u0001${t.raw_text}`));
  byId.clear();
  ids.clear();
  const dup = new Map<string, number>();
  const pos = new Map<string, number>();
  for (const t of S().today.tasks) {
    const d = dup.get(t.raw_text) ?? 0;
    dup.set(t.raw_text, d + 1);
    const p = pos.get(t.bucket) ?? 0;
    pos.set(t.bucket, p + 1);
    const id = `${t.raw_text}\u0001${d}`;
    byId.set(id, t);
    ids.set(t, { id, okey: `${t.bucket}\u0001${p}` });
  }
  followOpen(before);
  // A picked tag that is gone from every task would leave the list empty for no visible reason.
  const kept = ui.tagFilter.filter((x) => S().today.tasks.some((t) => t.tags.some((y) => sameTag(x, y))));
  if (kept.length !== ui.tagFilter.length) {
    ui.tagFilter = kept;
    saveUi();
  }
}
/** Lines added or removed elsewhere shift positions: keep the same task open, not the same place. */
function followOpen(before: Set<string>): void {
  const at = (): Task | undefined => S().today.tasks.find((t) => openKey(t) === st.open);
  const now = at();
  if (st.open && opened && now?.raw_text !== opened.raw) {
    const was = opened;
    const same = S().today.tasks.find((t) => t.bucket === was.bucket && t.raw_text === was.raw);
    // The text is gone: renamed or re-dated in place, unless another known task stands there now.
    if (same) st.open = openKey(same);
    else if (!now || before.has(`${now.bucket}\u0001${now.raw_text}`)) st.open = null;
  }
  const t = at();
  opened = t ? { bucket: t.bucket, raw: t.raw_text } : null;
}
export const taskId = (t: Task): string => ids.get(t)?.id ?? "";
export const openKey = (t: Task): string => ids.get(t)?.okey ?? "";
export const taskById = (id: string): Task | undefined => byId.get(id);
/** What every task command needs to find its line again. */
export const args = (t: Task) => ({ line: t.line_index, rawText: t.raw_text, bucket: t.bucket || null });

// ---------- buckets ----------
export const pretty = (p: string): string => (p ? p.replaceAll("/", " › ") : "Tasks");
export const parentOf = (p: string): string => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");
/** The colour class of a bucket: everything inside a top-level bucket shares its colour. */
export const hue = (p: string): string => (p ? `hue${1 + (siblingsOf("").sort().indexOf(p.split("/")[0] ?? "") % 5)}` : "hue0");
export const leaf = (p: string): string => p.split("/").pop() ?? p;
export const siblingsOf = (parent: string): string[] => S().today.buckets.filter((b) => parentOf(b) === parent);
export const kidsOf = (p: string): string[] => S().today.buckets.filter((b) => b.startsWith(p + "/") && !b.slice(p.length + 1).includes("/"));
export const topBuckets = (): string[] => S().today.buckets.filter((b) => !b.includes("/") && showBucket(b));
export const childBuckets = (p: string): string[] => (p ? kidsOf(p) : S().today.buckets.filter((b) => !b.includes("/"))).filter(showBucket);

/** The bucket filter: empty shows everything; a bucket includes the buckets inside it; "" is the root. */
export function inFilter(path: string): boolean {
  const f = ui.bucketFilter;
  return !f.length || f.some((x) => (x === "" ? path === "" : path === x || path.startsWith(x + "/")));
}
/** Shown as a fold: in the filter itself, or a parent of something that is. */
export function showBucket(b: string): boolean {
  return inFilter(b) || ui.bucketFilter.some((f) => f && f.startsWith(b + "/"));
}
/** File order (line order) within a bucket. The screen sends tasks due-first; reordering needs the file's order. */
export const byLine = (a: Task, b: Task): number => (a.bucket === b.bucket ? a.line_index - b.line_index : 0);
const hasPickedTag = (tags: string[]): boolean => !ui.tagFilter.length || tags.some((x) => ui.tagFilter.some((y) => sameTag(x, y)));
/** Listed under both filters: its bucket is shown and it has any of the picked tags. */
export const shown = (t: Task): boolean => inFilter(t.bucket) && hasPickedTag(t.tags);
export const openTasks = (): Task[] => S().today.tasks.filter((t) => !t.done && shown(t));
export function clearFilters(): void {
  ui.bucketFilter = [];
  ui.tagFilter = [];
  saveUi();
  swapRender(".col-tasks");
}
export const inside = (t: Task, b: string): boolean => t.bucket === b || t.bucket.startsWith(b + "/");

export function bucketStats(b: string) {
  const all = S().today.tasks.filter((t) => inside(t, b));
  const open = all.filter((t) => !t.done);
  const now = S().today.date;
  const listed = open.filter((t) => hasPickedTag(t.tags));
  return { open: listed.length, done: all.length - open.length, total: all.length, due: listed.filter((t) => t.due && t.due <= now).length, kids: kidsOf(b).length };
}

export function bucketNameError(name: string, parent: string, except?: string): string | null {
  const n = name.trim();
  if (!n) return "Name the bucket first.";
  if (/[\\/:*?"<>|]/.test(n)) return "A bucket name can't contain / \\ : * ? \" < > |";
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(n) || /[. ]$/.test(n)) return "Windows doesn't allow that name.";
  const path = parent ? `${parent}/${n}` : n;
  if (S().today.buckets.some((b) => b !== except && b.toLowerCase() === path.toLowerCase())) return `There's already a bucket called ${n} in ${pretty(parent)}.`;
  return null;
}

export function openPath(p: string): void {
  if (!p) return;
  const parts = p.split("/");
  let changed = false;
  parts.forEach((_, i) => {
    const q = parts.slice(0, i + 1).join("/");
    if (!ui.folds.includes(q)) {
      ui.folds.push(q);
      changed = true;
    }
  });
  if (changed) saveUi();
}

/** Where the folder views are: a bucket that still exists and is not filtered away, else the top. */
export const viewAt = (): string => (ui.at && S().today.buckets.includes(ui.at) && showBucket(ui.at) ? ui.at : "");
export function goTo(p: string): void {
  ui.at = p;
  saveUi();
  st.newBucketIn = null;
  view.millerEnd = true;
  swapRender(".xview");
}
/** "New task here" / "New bucket inside" from a bucket's tools: in the folder views, go there first. */
export function enterIfBrowsing(path: string): void {
  if (ui.taskView !== "board") {
    ui.at = path;
    saveUi();
  }
}

// ---------- groups ----------
export interface Group {
  key: string;
  label: string;
  full?: string;
  /** Set on bucket groups; undefined on due-date groups. */
  path?: string;
  /** Due groups: the date a dropped task gets (null = no date). */
  due?: string | null;
  tone?: "bad";
  accept?: boolean;
  test: (t: Task) => boolean;
}
function dueGroupDefs(): Group[] {
  const now = S().today.date;
  const d0 = parseIso(now);
  const tom = iso(addDays(d0, 1));
  const sun = iso(addDays(d0, (7 - d0.getDay()) % 7));
  const nextMon = iso(addDays(d0, (8 - d0.getDay()) % 7 || 7));
  const laterFrom = sun > tom ? sun : tom;
  const defs: (Group | false)[] = [
    { key: "d:overdue", label: "Overdue", tone: "bad", accept: false, test: (t) => !!t.due && t.due < now },
    { key: "d:today", label: "Today", due: now, test: (t) => t.due === now },
    { key: "d:tomorrow", label: "Tomorrow", due: tom, test: (t) => t.due === tom },
    sun > tom && { key: "d:week", label: "This week", due: sun, test: (t) => !!t.due && t.due > tom && t.due <= sun },
    { key: "d:later", label: "Later", due: nextMon > laterFrom ? nextMon : iso(addDays(d0, 7)), test: (t) => !!t.due && t.due > laterFrom },
    { key: "d:none", label: "No date", due: null, test: (t) => !t.due },
  ];
  return defs.filter((g): g is Group => !!g);
}
/** The root bucket (tasks.md) can't be deleted, so views hide it while it holds no task and other buckets exist (#32). */
export const rootEmpty = (p: string): boolean => p === "" && S().today.buckets.length > 0 && !S().today.tasks.some((t) => t.bucket === "");
function bucketGroupDefs(withRoot = !rootEmpty("")): Group[] {
  const all = [...(withRoot ? [""] : []), ...S().today.buckets];
  return all.map((b) => ({ key: "b:" + b, label: b ? leaf(b) : "Tasks", full: b ? pretty(b) : undefined, path: b, test: (t: Task) => t.bucket === b }));
}
export const byDueNow = (): boolean => ui.taskGroup === "due" && ui.taskView === "board";
export const groupDefs = (): Group[] => (byDueNow() ? dueGroupDefs() : bucketGroupDefs());
export const groupByPath = (p: string): Group => bucketGroupDefs(true).find((g) => g.path === p) as Group;
// Bucket groups list tasks as they sit in the file, so a drag-reorder shows where it landed; due groups keep due order.
export const tasksIn = (g: Group): Task[] => { const xs = openTasks().filter(g.test); return g.path === undefined ? xs : xs.sort(byLine); };
/** Above this many tasks, each group shows only its first few: drawing every card makes a tick slow (#83). */
const MANY = 500;
const FEW = 10;
/** How many of a group's tasks to draw. The open one is always among them. */
export function shownOf(key: string, tasks: Task[]): number {
  if (S().today.tasks.length <= MANY || st.whole.has(key)) return tasks.length;
  return Math.max(FEW, tasks.findIndex((t) => openKey(t) === st.open) + 1);
}
export function groupName(g: Group | "done"): string {
  if (g === "done") return "Done";
  return g.path === undefined ? (g.key === "d:none" ? "No date" : `Due ${g.label.toLowerCase()}`) : g.full || g.label;
}

// ---------- task commands ----------
export async function setDone(t: Task, done: boolean): Promise<void> {
  const ok = await act("set_task", { ...args(t), done });
  const key = `task:${t.bucket}:${t.raw_text}`;
  if (ok && !done) dropToast(key);
  if (ok && done) toast({ key, kind: "ok", title: "Task done", body: withoutTags(t.text), undo: () => void act("set_task", { ...args(t), done: false }) });
}

export async function addTask(text: string, due: string | null, bucket: string): Promise<boolean> {
  openPath(bucket);
  st.whole.add("b:" + bucket); // it goes to the end, which a long list leaves out
  const ok = await act("add_task", { text, due: due || null, bucket: bucket || null });
  if (ok) {
    const by = !inFilter(bucket) ? "bucket" : !hasPickedTag(tagsOf(text)) ? "tag" : null;
    const name = withoutTags(text);
    toast({
      kind: "ok",
      title: "Task added",
      body: by ? `${name} is in ${pretty(bucket)}, hidden by the ${by} filter` : name,
      action: by ? { label: "Show all", run: clearFilters } : undefined,
    });
  }
  return ok;
}

/** Rename keeps a due date: the command replaces the whole line text, so the date is put back after. */
export async function renameTask(t: Task, name: string): Promise<void> {
  if (!name || name === t.text) return;
  const { line_index: line, bucket, due } = t;
  const ok = await act("rename_task", { ...args(t), text: name });
  if (!ok) return;
  const now = () => S().today.tasks.find((x) => x.line_index === line && x.bucket === bucket);
  const fresh = now();
  if (due && fresh && !fresh.due) await act("set_task_due", { ...args(fresh), due });
  toast({ kind: "ok", title: "Renamed", undo: () => { const n = now(); if (n) void act("rename_task", { ...args(n), text: t.raw_text }); } });
}

export const setDue = (t: Task, due: string): Promise<boolean> => act("set_task_due", { ...args(t), due: due || null });

export async function deleteTask(t: Task): Promise<void> {
  st.open = null;
  const ok = await act("delete_task", args(t));
  if (ok) toast({ kind: "ok", title: "Task deleted", body: withoutTags(t.text), undo: () => void act("undelete_task", { rawText: t.raw_text, bucket: t.bucket || null }) });
}

/** Re-date into a due group. Order inside a date group follows the file, so a drop only changes the date. */
async function reDate(t: Task, g: Group): Promise<boolean> {
  const to = g.due ?? null;
  if ((t.due ?? null) === to) return false;
  const { line_index: line, bucket, due: old } = t;
  st.open = null;
  const ok = await act("set_task_due", { ...args(t), due: to });
  if (ok) {
    toast({
      kind: "ok",
      title: `Moved to ${groupName(g)}`,
      body: withoutTags(t.text),
      undo: () => {
        const n = S().today.tasks.find((x) => x.line_index === line && x.bucket === bucket);
        if (n) void act("set_task_due", { ...args(n), due: old });
      },
    });
  }
  return ok;
}

/** Put `t` into group `g` at `index` among that group's other open tasks (Infinity = end). */
export async function moveTo(t: Task, g: Group, index: number): Promise<boolean> {
  if (!isWritable() || g.accept === false) return false;
  flipOnly.add("t:" + taskId(t));
  if (g.path === undefined) return reDate(t, g);
  const to = g.path;
  const all = S().today.tasks;
  const visible = tasksIn(g).filter((x) => x !== t);
  const others = all.filter((x) => x.bucket === to && x !== t).sort(byLine);
  // The command counts every task in the file (done ones too); the view only shows the open ones.
  const anchor = visible[index];
  const last = visible[visible.length - 1];
  // Dropped where it already is: leave the file alone, hidden neighbours and all.
  if (to === t.bucket && Math.min(index, visible.length) === tasksIn(g).indexOf(t)) return false;
  const at = anchor ? others.indexOf(anchor) : last ? others.indexOf(last) + 1 : others.length;
  openPath(to);
  st.open = null;
  if (to === t.bucket) {
    if (all.filter((x) => x.bucket === to).sort(byLine).indexOf(t) === at) return false;
    return act("reorder_task", { ...args(t), toIndex: at });
  }
  const prev = { bucket: t.bucket, at: all.filter((x) => x.bucket === t.bucket).sort(byLine).indexOf(t) };
  const ok = await act("move_task", { ...args(t), to: to || null, index: at });
  if (ok) {
    toast({
      kind: "ok",
      title: `Moved to ${groupName(g)}`,
      body: withoutTags(t.text),
      undo: () => {
        const n = S().today.tasks.find((x) => x.raw_text === t.raw_text && x.bucket === to);
        if (n) void act("move_task", { ...args(n), to: prev.bucket || null, index: prev.at });
      },
    });
  }
  return ok;
}

/** Alt + arrows: up and down within a group, left and right to the neighbouring group. */
export function keyMove(e: KeyboardEvent, t: Task): void {
  if (!e.altKey || !isWritable() || !["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) return;
  e.preventDefault();
  const all = groupDefs();
  const cur = all.find((g) => g.test(t));
  if (!cur) return;
  const said = (g: Group) => {
    const list = tasksIn(g);
    const i = list.findIndex((x) => x.raw_text === t.raw_text || (x.text === t.text && x.bucket === (g.path ?? t.bucket)));
    announce(`${withoutTags(t.text)}: ${groupName(g)}${i >= 0 ? `, position ${i + 1} of ${list.length}` : ""}.`);
  };
  if (e.key === "ArrowUp" || e.key === "ArrowDown") {
    if (cur.path === undefined) return announce("Grouped by date, Alt and the left and right arrows move a task between dates.");
    const list = tasksIn(cur);
    const j = list.indexOf(t) + (e.key === "ArrowUp" ? -1 : 1);
    if (j < 0 || j >= list.length) return announce(`${withoutTags(t.text)} is already ${j < 0 ? "first" : "last"} in ${groupName(cur)}.`);
    if (j >= FEW) st.whole.add(cur.key); // keep the moved task, and the focus on it, on screen
    void moveTo(t, cur, j).then((ok) => ok && said(cur));
    return;
  }
  const usable = all.filter((g) => g.accept !== false);
  let k = usable.indexOf(cur);
  k = k < 0 ? 0 : k + (e.key === "ArrowLeft" ? -1 : 1);
  const next = usable[k];
  if (!next) return;
  st.whole.add(next.key);
  void moveTo(t, next, Infinity).then((ok) => ok && said(next));
}

/** The drag engine dropped a task on group `key` at `index`. */
export function commitTask(id: string, key: string, index: number): void {
  const t = taskById(id);
  if (!t || !isWritable()) return;
  if (key === "done") {
    void setDone(t, true);
    return;
  }
  const g = groupDefs().find((x) => x.key === key);
  if (g) void moveTo(t, g, index);
}

// ---------- steps ----------
/** A step of task `taskId` was dragged from position `from` to `toIndex` among its siblings. */
export function commitStep(taskId: string, from: number, toIndex: number): void {
  const t = taskById(taskId);
  const step = t?.steps[from];
  if (t && step && isWritable()) void act("reorder_step", { ...args(t), step: step.text, toIndex });
}
export const setStep = (t: Task, step: string, done: boolean): Promise<boolean> => act("set_step", { ...args(t), step, done });
export const deleteStep = (t: Task, step: string): Promise<boolean> => act("delete_step", { ...args(t), step });
export const addStep = (t: Task, text: string): Promise<boolean> => act("add_steps", { ...args(t), steps: [text] });

// ---------- bucket commands ----------
/** Every UI path that names a bucket follows a rename or move. */
function relocateUi(from: string, into: string): void {
  const re = (p: string) => (p === from || p.startsWith(from + "/") ? into + p.slice(from.length) : p);
  ui.folds = ui.folds.map(re);
  ui.bucketFilter = ui.bucketFilter.map(re);
  ui.at = re(ui.at);
  st.addBucket = re(st.addBucket);
  saveUi();
}
async function relocate(from: string, into: string): Promise<boolean> {
  relocateUi(from, into);
  const ok = await act("rename_bucket", { from, to: into });
  if (!ok) {
    relocateUi(into, from);
    render();
  }
  return ok;
}

export async function createBucket(parent: string, name: string): Promise<boolean> {
  const err = bucketNameError(name, parent);
  if (err) {
    toast({ kind: "err", title: err });
    return false;
  }
  const path = parent ? `${parent}/${name.trim()}` : name.trim();
  const widen = ui.bucketFilter.length > 0 && !inFilter(path);
  if (widen) ui.bucketFilter.push(path);
  openPath(path);
  st.newBucketIn = null;
  let ok = false;
  await once("bucket:new", async () => {
    ok = await act("create_bucket", { path });
  });
  if (!ok) {
    if (widen) ui.bucketFilter.pop();
    st.newBucketIn = parent;
    render();
    return false;
  }
  saveUi();
  toast({
    kind: "ok",
    title: "Bucket created",
    body: pretty(path),
    undo: () => {
      if (!S().today.tasks.some((t) => t.bucket === path) && !kidsOf(path).length) void act("delete_bucket", { path });
    },
  });
  return true;
}

export async function renameBucket(path: string, name: string): Promise<boolean> {
  const parent = parentOf(path);
  const err = bucketNameError(name, parent, path);
  if (err) {
    toast({ kind: "err", title: err });
    return false;
  }
  const to = parent ? `${parent}/${name.trim()}` : name.trim();
  st.renaming = null;
  if (to === path) {
    render();
    return true;
  }
  const ok = await relocate(path, to);
  if (ok) toast({ kind: "ok", title: `Renamed to ${name.trim()}`, undo: () => void relocate(to, path) });
  else {
    st.renaming = path;
    render(); // the failed write already drew the screen without the field
  }
  return ok;
}

export async function deleteBucket(path: string): Promise<void> {
  if (kidsOf(path).length) {
    toast({ kind: "err", title: `Move or delete the buckets inside ${leaf(path)} first.` });
    return;
  }
  const up = parentOf(path);
  const n = S().today.tasks.filter((t) => t.bucket === path).length;
  const wasFiltered = ui.bucketFilter.includes(path);
  ui.bucketFilter = ui.bucketFilter.filter((f) => f !== path);
  saveUi();
  const ok = await act("delete_bucket", { path });
  if (ok) {
    toast({ kind: "ok", title: `Deleted ${leaf(path)}`, body: n ? `${n} task${n > 1 ? "s" : ""} moved up to ${pretty(up)}.` : "" });
  } else if (wasFiltered) {
    ui.bucketFilter.push(path);
    saveUi();
  }
}

export async function moveBucket(from: string, parent: string): Promise<boolean> {
  if (parent === from || parent.startsWith(from + "/")) {
    toast({ kind: "err", title: "A bucket can't go inside itself." });
    return false;
  }
  if (parentOf(from) === parent) return false;
  const name = leaf(from);
  const err = bucketNameError(name, parent);
  if (err) {
    toast({ kind: "err", title: err });
    return false;
  }
  const to = parent ? `${parent}/${name}` : name;
  openPath(parent);
  const ok = await relocate(from, to);
  if (ok) {
    openPath(to);
    toast({ kind: "ok", title: `Moved ${name} ${parent ? `into ${pretty(parent)}` : "to the top level"}`, undo: () => void relocate(to, from) });
  }
  return ok;
}

/** Make `from` child number `index` of `parent`, counting the parent's buckets without `from`. */
async function placeBucket(from: string, parent: string, index: number): Promise<boolean> {
  const was = parentOf(from);
  const at = siblingsOf(was).indexOf(from);
  if (parent === was && index === at) return false;
  if (parent === from || parent.startsWith(from + "/")) {
    toast({ kind: "err", title: "A bucket can't go inside itself." });
    return false;
  }
  const name = leaf(from);
  const err = parent === was ? null : bucketNameError(name, parent);
  if (err) {
    toast({ kind: "err", title: err });
    return false;
  }
  const to = parent ? `${parent}/${name}` : name;
  const send = async (path: string, dest: string, into: string, i: number): Promise<boolean> => {
    relocateUi(path, dest);
    const ok = await act("reorder_bucket", { path, parent: into, index: i });
    if (!ok) {
      relocateUi(dest, path);
      render();
    }
    return ok;
  };
  if (parent !== was) openPath(parent);
  const ok = await send(from, to, parent, index);
  if (ok) {
    if (parent !== was) openPath(to);
    const moved = parent === was ? "" : parent ? ` into ${pretty(parent)}` : " to the top level";
    toast({ kind: "ok", title: `Moved ${name}${moved}`, undo: () => void send(to, from, was, at) });
  }
  return ok;
}

export function reorderBucket(from: string, target: string, where: Where): void {
  const parent = parentOf(target);
  const others = siblingsOf(parent).filter((b) => b !== from);
  void placeBucket(from, parent, others.indexOf(target) + (where === "after" ? 1 : 0));
}

const focusBucket = (path: string): void => document.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"][tabindex]`)?.focus({ preventScroll: true });

/** Alt+↑ and Alt+↓ (and the menu): one place earlier or later among its siblings. */
export function stepBucket(path: string, by: -1 | 1): void {
  const all = siblingsOf(parentOf(path));
  const to = all.indexOf(path) + by;
  if (to < 0 || to >= all.length) return announce(`${pretty(path)} is already ${by < 0 ? "first" : "last"}.`);
  void placeBucket(path, parentOf(path), to).then((ok) => {
    if (!ok) return;
    focusBucket(path);
    announce(`${leaf(path)}, ${to + 1} of ${all.length}`);
  });
}

/** Keyboard on a bucket header, like an outline: Alt+→ tucks it into the bucket above, Alt+← moves it out a level. */
export function bucketKey(e: KeyboardEvent, path: string): void {
  if (!isWritable() || !e.altKey || !e.key.startsWith("Arrow")) return;
  e.preventDefault();
  if (e.key === "ArrowUp" || e.key === "ArrowDown") return stepBucket(path, e.key === "ArrowUp" ? -1 : 1);
  const up = parentOf(path);
  let parent: string;
  if (e.key === "ArrowLeft") {
    if (!path.includes("/")) return announce(`${pretty(path)} is already at the top level.`);
    parent = parentOf(up);
  } else {
    const siblings = siblingsOf(up);
    const above = siblings[siblings.indexOf(path) - 1];
    if (!above) return announce(`No bucket above ${pretty(path)} to move it into.`);
    parent = above;
  }
  const to = parent ? `${parent}/${leaf(path)}` : leaf(path);
  void moveBucket(path, parent).then((ok) => ok && focusBucket(to));
}
