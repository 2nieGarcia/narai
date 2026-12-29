// Tasks tile, part 2: the pieces every view shares (task row or card, the opened task, "+ New task",
// bucket tools, the inline name field, the delete confirm and the bucket filter).
import { act, render, isWritable, saveUi, swapRender, ui } from "../app.js";
import { parseLine, unknownWarning, type Parsed } from "../ui/add-line.js";
import { checkSvg, h, ic, type Child, type Props } from "../ui/dom.js";
import { fmtDue, parseIso } from "../ui/fmt.js";
import { askAt } from "../ui/confirm.js";
import { closePop, duePicker, listbox, menu, popover } from "../ui/pop.js";
import { dropToast, toast } from "../ui/toast.js";
import { suggestTags } from "../ui/tag-suggest.js";
import { allTags, sameTag, withoutTags } from "../ui/tags.js";
import type { LinkedFolder, Task } from "../types.js";
import {
  S, addStep, addTask, bucketKey, bucketNameError, byDueNow, clearFilters, createBucket, deleteBucket, deleteStep, deleteTask, enterIfBrowsing,
  goTo, groupByPath, groupName, hue, inFilter, keyMove, kidsOf, leaf, moveTo, openKey, openPath, parentOf, pretty, renameBucket, renameTask, setDone, setDue, setStep, shownOf, st,
  taskId, tasksIn, type Group, siblingsOf, stepBucket,
} from "./tasks-core.js";

const dragAttr = (kind: string): string | null => (isWritable() ? kind : null);
export const dueCtx = (disabled = false) => ({
  today: S().today.date,
  weekStart: (S().prefs.week_start === "mon" ? 1 : 0) as 0 | 1,
  hasDue: (k: string) => S().today.tasks.some((t) => !t.done && t.due === k),
  disabled,
});

function dueTag(due: string | null): HTMLElement | null {
  if (!due) return null;
  const now = S().today.date;
  if (due < now) return h("span", { class: "tag bad" }, `Overdue, ${fmtDue.format(parseIso(due))}`);
  if (due === now) return h("span", { class: "tag accent" }, "Today");
  return h("span", { class: "tag" }, fmtDue.format(parseIso(due)));
}

function chk(checked: boolean, label: string, onchange: (v: boolean) => void, cls = "", disabled = false): HTMLElement {
  return h("span", { class: `check ${cls}` },
    h("input", { type: "checkbox", checked, disabled, "aria-label": label, onchange: (e) => onchange(e.target.checked) }),
    h("i", { html: checkSvg }));
}

const tagPicked = (tag: string): boolean => ui.tagFilter.some((x) => sameTag(x, tag));
function toggleTag(tag: string): void {
  ui.tagFilter = tagPicked(tag) ? ui.tagFilter.filter((x) => !sameTag(x, tag)) : [...ui.tagFilter, tag];
  saveUi();
  swapRender(".col-tasks");
}
/** A task's tags under its name. On an open task they filter the list; they must not start a drag. */
const tagChips = (t: Task): Child => t.tags.map((tag) => t.done
  ? h("span", { class: "tag" }, `#${tag}`)
  : h("button", {
    type: "button", class: "tag tagb", "aria-label": `Show only tasks tagged ${tag}`, "aria-pressed": String(tagPicked(tag)),
    onpointerdown: (e: Event) => e.stopPropagation(),
    onclick: (e: Event) => { e.stopPropagation(); toggleTag(tag); },
  }, `#${tag}`));

/** One task, as a list row or a board card. Click its name to open it in place. */
export function taskRow(t: Task, card: boolean): HTMLElement {
  const sd = t.steps.filter((s) => s.done).length;
  const key = openKey(t);
  const open = st.open === key;
  const byDue = byDueNow();
  const w = isWritable();
  const name = withoutTags(t.text);
  return h(card ? "div" : "li", { class: `${card ? "tcard" : "trow"} ${hue(t.bucket)} ${t.done ? "done" : ""} ${open ? "open" : ""}`, "data-drag": t.done ? null : dragAttr("task"), "data-id": taskId(t) },
    !t.done && w && h("button", { class: "grip", "aria-label": `Move ${name}. Alt and the arrow keys move it.`, title: "Drag to move, or Alt and the arrow keys", onkeydown: (e) => keyMove(e, t) }, ic("grip", 14)),
    chk(t.done, name, (v) => void setDone(t, v), "", !w),
    h("div", { class: "body" },
      open && w && !t.done ? nameEdit(t) : h("button", { class: "tname", "aria-expanded": String(open), onclick: () => { st.open = openKey(t) === st.open ? null : openKey(t); render(); } }, open ? t.text : name),
      h("span", { class: "sub" },
        !t.done && (!byDue || card) && dueTag(t.due),
        (byDue || t.done) && t.bucket && h("span", { class: "tag" }, pretty(t.bucket)),
        tagChips(t),
        t.steps.length > 0 && [h("span", { class: "bar-mini" }, h("i", { style: `width:${(sd / t.steps.length) * 100}%` })), h("span", { class: "mono" }, `${sd}/${t.steps.length}`)]),
      open && peek(t)));
}

/** The open task's name, edited where it sits: a textarea so a long name wraps. Enter saves, Esc closes. */
function nameEdit(t: Task): HTMLElement {
  return h("textarea", { class: "tname-in", rows: 1, "aria-label": "Task name",
    onchange: (e) => void renameTask(t, e.target.value.trim().replace(/\s*\n\s*/g, " ")),
    onkeydown: (e) => {
      if (e.key === "Enter") { e.preventDefault(); e.target.blur(); }
      if (e.key === "Escape") { st.open = null; render(); }
    } }, t.text);
}

/** The opened task under its name: steps (drag to reorder), a field for the next step, then date, delete, close. */
function peek(t: Task): HTMLElement {
  const w = isWritable();
  const key = openKey(t);
  const stepIn = h("input", { class: "input", placeholder: "Add a step", "aria-label": "New step, then Enter",
    onkeydown: (e) => {
      const v = e.target.value.trim();
      if (e.key === "Enter" && v) { st.focusStep = key; void addStep(t, v); }
      if (e.key === "Escape") { st.open = null; render(); }
    } });
  if (st.focusStep === key) {
    st.focusStep = null;
    queueMicrotask(() => stepIn.focus());
  }
  return h("div", { class: "peek" },
    t.steps.length > 0 && h("ul", { class: "dnd-list steps-dnd", "data-kind": "step", "data-task": taskId(t), "aria-label": "Steps" }, t.steps.map((s, i) =>
      h("li", { class: `srow ${s.done ? "done" : ""}`, "data-drag": dragAttr("step"), "data-id": i },
        h("span", { class: "grip sm", "aria-hidden": "true" }, ic("grip", 12)),
        chk(s.done, s.text, (v) => void setStep(t, s.text, v), "sm", !w),
        h("span", { class: "stext" }, s.text),
        w && h("button", { class: "btn icon", style: "width:24px;height:24px", "aria-label": `Delete step ${s.text}`, onclick: () => void deleteStep(t, s.text) }, ic("x", 12))))),
    w && stepIn,
    w && !t.done && S().today.buckets.length > 0 && listbox(
      [{ value: "", label: "Tasks", hint: "no bucket" }, ...S().today.buckets.map((b) => ({ value: b, label: leaf(b), depth: b.split("/").length }))],
      { label: "Move to bucket", prefix: "In", value: t.bucket, onChange: (b) => void moveTo(t, groupByPath(b), Infinity) }),
    h("div", { class: "peek-acts" },
      duePicker(t.due, dueCtx(!w), (k) => void setDue(t, k)),
      w && h("button", {
        class: "btn icon del", "aria-label": "Delete task", title: "Delete task",
        onclick: (e: Event) => askAt(e.currentTarget as HTMLElement, {
          title: `Delete “${withoutTags(t.text)}”?`,
          detail: t.steps.length ? `Its ${t.steps.length} ${t.steps.length === 1 ? "step goes" : "steps go"} too.` : undefined,
          confirm: "Delete",
          danger: true,
          onConfirm: () => void deleteTask(t),
        }),
      }, ic("trash", 14)),
      h("button", { class: "btn icon", "aria-label": "Close", title: "Close (Esc)", onclick: () => { st.open = null; render(); } }, ic("up", 14))));
}

export const parseAdd = (text: string, bucket: string): Parsed =>
  parseLine(text, { buckets: ["", ...S().today.buckets], picked: bucket, dueWords: S().due_words });

/** The line the unknown "/word" warning was shown for: Enter on the same text adds it as it is. */
let warned = "";
/** A typed line as the task to add, or null after saying why not. A typed word beats `bucket` and `due`. */
export function readAddLine(text: string, bucket: string, due: string | null): { task: string; bucket: string; due: string | null } | null {
  const p = parseAdd(text, bucket);
  if (!p.task) {
    toast({ kind: "err", key: "add-line", title: "Type the task too." });
    return null;
  }
  if (p.unknown.length && warned !== text) {
    warned = text;
    toast({ kind: "err", key: "add-line", title: unknownWarning(p.unknown) });
    return null;
  }
  warned = "";
  dropToast("add-line");
  return { task: p.task, bucket: p.bucket, due: p.due ?? due };
}

/** "+ New task" at the end of a group; the new task gets that group's bucket or date. */
export function newRow(g: Group): HTMLElement | null {
  if (g.accept === false || !isWritable()) return null;
  const link = g.path ? linkOf(g.path) : undefined;
  if (link && link.state !== "ok") return linkProblem(link);
  if (st.newIn === g.key) {
    const sel = `[data-new="${CSS.escape(g.key)}"] input`;
    const inp = h("input", { class: "input", placeholder: "Task name, then Enter", "aria-label": `New task in ${groupName(g)}`, style: "width:100%;height:32px" });
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Escape") { st.newIn = null; render(); }
      if (e.key === "Enter" && inp.value.trim()) {
        const due = g.path === undefined ? g.due ?? null : S().prefs.default_due === "today" ? S().today.date : null;
        const line = readAddLine(inp.value, g.path ?? "", due);
        // The field stays open for the next one.
        if (line) void addTask(line.task, line.due, line.bucket).then(() => document.querySelector<HTMLElement>(sel)?.focus());
      }
    });
    inp.addEventListener("blur", () => {
      setTimeout(() => {
        if (st.newIn === g.key && !document.querySelector(`${sel}:focus`)) { st.newIn = null; render(); }
      }, 120);
    });
    suggestTags(inp, () => allTags(S().today.tasks));
    queueMicrotask(() => inp.focus());
    return h("div", { class: "newin", "data-new": g.key }, inp);
  }
  return h("button", { class: "newrow", "data-new": g.key, onclick: () => { st.newIn = g.key; render(); } }, ic("plus", 14), "New task");
}

/** "Show 23 more" under a group a very long list cut short. */
export function moreRow(key: string, tasks: Task[]): Child {
  const left = tasks.length - shownOf(key, tasks);
  return left > 0 && h("button", { class: "newrow", type: "button", onclick: () => { st.whole.add(key); render(); } }, ic("chev", 14), `Show ${left} more`);
}

export function taskList(g: Group, card: boolean): Child[] {
  const tasks = tasksIn(g);
  return [h(card ? "div" : "ul", { class: `dnd-list ${card ? "cardlist" : ""}`, "data-kind": "task", "data-group": g.key, "data-accept": g.accept === false ? "false" : null, "aria-label": groupName(g) }, tasks.slice(0, shownOf(g.key, tasks)).map((t) => taskRow(t, card))), moreRow(g.key, tasks)];
}

// ---------- buckets ----------
/** Small icon buttons on a bucket header. They never toggle the view around them. */
export function bucketTools(path: string): HTMLElement | null {
  if (!isWritable()) return null;
  const stop = (fn: (e: Event) => void) => (e: Event): void => { e.preventDefault(); e.stopPropagation(); fn(e); };
  const name = pretty(path);
  return h("span", { class: "btools" },
    h("button", { class: "btn icon", title: "Feed the Now list", "aria-label": `Toggle ${name} as a priority`, onclick: stop(() => void act("priority_toggle", { bucket: path })) }, S().prefs.priority_buckets.includes(path) ? "★" : "☆"),
    h("button", { class: "btn icon", title: "New task here", "aria-label": `New task in ${name}`, onclick: stop(() => newTaskHere(path)) }, ic("plus", 14)),
    !linkOf(path) && h("button", { class: "btn icon", title: "New bucket inside", "aria-label": `New bucket inside ${name}`, onclick: stop(() => newBucketHere(path)) }, ic("folderPlus", 15)),
    h("button", { class: "btn icon", title: "More", "aria-label": `More for ${name}`, "aria-haspopup": "menu", onclick: stop((e) => bucketMenu(e.currentTarget as HTMLElement, path)) }, ic("dots", 15)));
}
function newTaskHere(path: string): void {
  st.newIn = "b:" + path;
  openPath(path);
  enterIfBrowsing(path);
  render();
}
function newBucketHere(path: string): void {
  st.newBucketIn = path;
  openPath(path);
  enterIfBrowsing(path);
  render();
}
function bucketMenu(anchor: HTMLElement, path: string): void {
  const all = siblingsOf(parentOf(path));
  const at = all.indexOf(path);
  const linked = linkOf(path);
  menu(anchor, pretty(path), [
    { label: "New task here", icon: "plus", run: () => newTaskHere(path) },
    ...(linked ? [] : [{ label: "New bucket inside", icon: "folderPlus" as const, run: () => newBucketHere(path) }]),
    { label: "Rename", icon: "edit", run: () => { st.renaming = path; render(); } },
    ...(at > 0 ? [{ label: "Move up", icon: "up" as const, run: () => stepBucket(path, -1) }] : []),
    ...(at < all.length - 1 ? [{ label: "Move down", icon: "chev" as const, run: () => stepBucket(path, 1) }] : []),
    { label: "Show only this", icon: "filter", run: () => { ui.bucketFilter = [path]; saveUi(); swapRender(".col-tasks"); } },
    linked
      ? { label: "Unlink…", icon: "link", run: () => askUnlink(anchor, linked) }
      : { label: "Delete…", icon: "trash", danger: true, run: () => askDeleteBucket(anchor, path) },
  ]);
}

/** The inline name field for a new bucket or a rename. `onDone(null)` = cancelled. */
function bucketNameField(label: string, value: string, onDone: (v: string | null, blurred?: boolean) => void): HTMLInputElement {
  const inp = h("input", { class: "input", value, placeholder: "Bucket name, then Enter", "aria-label": label, style: "height:30px;width:100%" });
  inp.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); });
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation(); // Space must not toggle the bucket around it
    if (e.key === "Enter") onDone(inp.value);
    if (e.key === "Escape") onDone(null);
  });
  inp.addEventListener("blur", () => setTimeout(() => { if (document.body.contains(inp)) onDone(inp.value.trim() ? inp.value : null, true); }, 100));
  queueMicrotask(() => { inp.focus(); inp.select(); });
  return inp;
}
export function newBucketRow(parent: string): HTMLElement | null {
  if (st.newBucketIn !== parent || !isWritable() || linkOf(parent)) return null;
  let finished = false;
  return h("div", { class: "newbucket" }, ic("folderPlus", 14),
    bucketNameField(parent ? `Name of the new bucket inside ${pretty(parent)}` : "Name of the new bucket", "", (v, blurred) => {
      if (finished) return;
      // A bad name keeps the field open so it can be fixed; clicking away from one just cancels.
      if (v === null || (blurred && bucketNameError(v, parent))) {
        finished = true;
        st.newBucketIn = null;
        render();
      } else {
        finished = true;
        void createBucket(parent, v).then((ok) => { if (!ok) finished = false; });
      }
    }));
}
export function bucketLabel(path: string, count?: number): Child {
  if (st.renaming === path) {
    let finished = false;
    return bucketNameField(`New name for ${pretty(path)}`, leaf(path), (v, blurred) => {
      if (finished) return;
      if (v === null || (blurred && bucketNameError(v, parentOf(path), path))) {
        finished = true;
        st.renaming = null;
        render();
      } else {
        finished = true;
        void renameBucket(path, v).then((ok) => { if (!ok) finished = false; });
      }
    });
  }
  return [h("span", { class: "bname" }, leaf(path)), linkMark(path), count !== undefined && h("span", { class: "count" }, String(count))];
}

// ---------- linked folders ----------
/** The link behind a bucket. None in a clash: the vault's own bucket has the name. */
export const linkOf = (path: string): LinkedFolder | undefined => S().links.find((l) => l.bucket === path && l.state !== "clash");

/** The small link sign beside a linked bucket's name. */
export function linkMark(path: string): HTMLElement | null {
  const l = linkOf(path);
  return l ? h("span", { class: "faint", role: "img", title: l.folder, "aria-label": `Linked to ${l.folder}` }, ic("link", 12)) : null;
}

const createFile = (bucket: string): void => void act("create_linked_file", { bucket });

/** What a linked column says instead of "New task" when its file can't be used. */
function linkProblem(l: LinkedFolder): HTMLElement {
  return h("div", { class: "faint", style: "padding:6px 8px;font-size:12px;overflow-wrap:anywhere" },
    l.state === "no_folder" ? `Folder not found: ${l.folder}` : l.state === "no_file" ? "No narai.md here" : "narai.md can't be read",
    l.state === "no_file" && h("button", { class: "btn sm", style: "margin-left:8px", "aria-label": `Create narai.md for ${l.bucket}`, onclick: () => createFile(l.bucket) }, "Create"));
}

/** Pick a folder, say what linking it means, then link it. `anchor` finds the button again after a redraw. */
export async function linkFolder(anchor: string): Promise<void> {
  const folder = await window.__TAURI__.core.invoke<string | null>("pick_folder");
  if (!folder) return;
  const has = await window.__TAURI__.core.invoke<boolean>("linked_file_exists", { folder });
  const at = document.querySelector<HTMLElement>(anchor);
  if (!at) return;
  askAt(at, {
    title: "Link this folder?",
    detail: `Narai will read and write only narai.md in ${folder}. If that folder is a public repository and you commit the file, anyone can read these tasks.`,
    confirm: has ? "Link" : "Link and create narai.md",
    cancel: "Cancel",
    onConfirm: () => void act("link_folder", { folder }).then((ok) => {
      const made = ok && S().links.find((l) => l.folder === folder);
      if (made && made.state === "no_file") createFile(made.bucket);
    }),
  });
}

function askUnlink(anchor: HTMLElement, l: LinkedFolder): void {
  askAt(anchor, {
    title: `Unlink ${l.bucket}?`,
    detail: `Its tasks leave Narai. The narai.md file in ${l.folder} stays as it is.`,
    confirm: "Unlink",
    onConfirm: () => void act("unlink_folder", { bucket: l.bucket }),
  });
}

const LINK_STATES: Record<LinkedFolder["state"], string> = {
  ok: "",
  no_folder: "Folder not found",
  no_file: "No narai.md here",
  unreadable: "narai.md can't be read",
  clash: "Another bucket has this name. Rename one to see the folder's tasks.",
};

/** The linked folders as Settings lists them. */
export function linkedFolders(): Child[] {
  return [
    h("h4", {}, "Linked folders"),
    h("div", { class: "set stackd" },
      h("small", {}, "A project folder as a bucket. Narai reads and writes only the narai.md inside it."),
      S().links.map((l) => h("div", { style: "display:flex;flex-wrap:wrap;align-items:center;gap:6px" },
        h("div", { class: "l", style: "flex:1;min-width:10rem;display:grid;gap:2px" }, h("span", {}, l.bucket), h("code", { class: "path" }, l.folder), l.state !== "ok" && h("small", {}, LINK_STATES[l.state])),
        l.state === "no_file" && h("button", { class: "btn sm", "aria-label": `Create narai.md for ${l.bucket}`, onclick: () => createFile(l.bucket) }, "Create narai.md"),
        h("button", { class: "btn sm", "aria-label": `Unlink ${l.bucket}`, onclick: (e: Event) => askUnlink(e.currentTarget as HTMLElement, l) }, "Unlink"))),
      h("div", {}, h("button", { class: "btn sm", "data-link": "", onclick: () => void linkFolder("[data-link]") }, ic("link", 14), "Link a folder…"))),
  ];
}
/** Delete a bucket after asking. One with buckets inside has to be emptied first. */
function askDeleteBucket(anchor: HTMLElement, path: string): void {
  const kids = kidsOf(path).length;
  if (kids) {
    toast({ kind: "err", title: `Move or delete the ${kids} bucket${kids > 1 ? "s" : ""} inside ${leaf(path)} first.` });
    return;
  }
  const n = S().today.tasks.filter((t) => t.bucket === path).length;
  askAt(anchor, {
    title: `Delete ${leaf(path)}?`,
    detail: n ? `Its ${n} task${n > 1 ? "s" : ""} move up to ${pretty(parentOf(path))}.` : "It has no tasks.",
    confirm: "Delete",
    danger: true,
    onConfirm: () => void deleteBucket(path),
  });
}

/** Shared attributes for anything that stands for a bucket: open it, drag it, drop tasks or buckets on it. */
export function bucketTarget(b: string, cls: string, extra: Props = {}): Props {
  return {
    class: cls, role: "button", tabindex: "0", "data-drag": st.renaming === b ? null : dragAttr("bucket"), "data-path": b, "data-bucket-drop": b, "data-drop-group": inFilter(b) ? "b:" + b : null,
    onclick: (e: Event) => { if (!(e.target as Element).closest(".btn, input, .tw")) goTo(b); },
    onkeydown: (e: KeyboardEvent) => {
      if ((e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) { e.preventDefault(); goTo(b); } else bucketKey(e, b);
    },
    ...extra,
  };
}

/** Filter by bucket: a checklist in a popover; the board and the views follow it. */
export function bucketFilter(): HTMLElement {
  const f = ui.bucketFilter;
  const tf = ui.tagFilter;
  const many = f.length > 1 || tf.length > 1;
  const label = [
    f.length === 1 ? pretty(f[0] ?? "") : f.length > 1 && `${f.length} buckets`,
    tf.length > 0 && (many ? `${tf.length} tag${tf.length > 1 ? "s" : ""}` : `#${tf[0]}`),
  ].filter(Boolean).join(", ") || "All buckets";
  const trigger = h("button", { type: "button", class: `lb-trigger ${f.length || tf.length ? "on" : ""}`, "aria-haspopup": "dialog", "aria-label": `Filter tasks: ${label}` },
    ic("filter", 14), h("span", { class: "v" }, label), ic("chev", 14));
  trigger.onclick = () => {
    const picked = new Set(f);
    const before = JSON.stringify([...picked].sort());
    // A tag picked on a task that is now done stays listed, so it can be unticked.
    const tags = allTags(S().today.tasks);
    tags.push(...tf.filter((x) => !tags.some((y) => sameTag(x, y))));
    const pickedTags = new Set(tags.filter(tagPicked));
    const tagsBefore = JSON.stringify([...pickedTags]);
    const rows = h("div", { class: "fl-list" });
    const paint = (): void => rows.replaceChildren(...([["", "Tasks (no bucket)"], ...S().today.buckets.map((b) => [b, leaf(b)])] as [string, string][]).map(([v, l]) => {
      const depth = v ? v.split("/").length : 1;
      const covered = !!v && [...picked].some((p) => p && v.startsWith(p + "/"));
      return h("label", { class: `fl-row ${covered ? "covered" : ""}`, style: `padding-left:${8 + (depth - 1) * 16}px` },
        h("input", { type: "checkbox", checked: picked.has(v) || covered, disabled: covered, onchange: (e) => { if (e.target.checked) picked.add(v); else picked.delete(v); paint(); } }), l,
        covered && h("span", { class: "faint", style: "font-size:11px" }, "included"));
    }), ...(tags.length ? [h("b", { class: "fl-sub" }, "Tags"), ...tags.map((t) => h("label", { class: "fl-row" },
      h("input", { type: "checkbox", checked: pickedTags.has(t), onchange: (e) => { if (e.target.checked) pickedTags.add(t); else pickedTags.delete(t); } }), `#${t}`))] : []));
    paint();
    popover(trigger, h("div", { class: "fl", role: "dialog", "aria-label": "Filter tasks" },
      h("div", { class: "fl-head" }, h("b", {}, "Show buckets"), h("button", { class: "btn ghost sm", onclick: () => { picked.clear(); pickedTags.clear(); paint(); } }, "All")),
      rows,
      h("div", { class: "fl-foot" }, h("span", { class: "faint" }, "A bucket includes the ones inside it."), h("button", { class: "btn accent sm", onclick: () => closePop() }, "Done"))),
    { onClose: () => {
      const next = [...picked].filter((v) => !(v && [...picked].some((p) => p && v.startsWith(p + "/"))));
      const nextTags = tags.filter((t) => pickedTags.has(t));
      if (JSON.stringify([...next].sort()) !== before || JSON.stringify(nextTags) !== tagsBefore) {
        ui.bucketFilter = next;
        ui.tagFilter = nextTags;
        saveUi();
        setTimeout(() => swapRender(".col-tasks"), 0);
      }
    } });
  };
  return trigger;
}
