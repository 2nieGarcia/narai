// The Tasks tile: header, quick add, and the board (by bucket or by due date). The other views are in
// tasks-views.ts, the shared pieces in tasks-parts.ts and every command in tasks-core.ts.
import { isWritable, once, render, saveUi, swapRender, ui } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { initDrag } from "../ui/drag.js";
import { duePicker, listbox, type ListOption } from "../ui/pop.js";
import type { TodayScreen } from "../types.js";
import {
  S, addTask, bucketKey, byDueNow, commitStep, commitTask, groupDefs, inFilter, indexTasks, kidsOf, moveBucket, openTasks, pretty, showBucket, st, tasksIn,
  type Group,
} from "./tasks-core.js";
import { bucketFilter, bucketLabel, bucketTools, deleteConfirm, dueCtx, newBucketRow, newRow, taskList, taskRow } from "./tasks-parts.js";
import { columnsView, foldersView, projectsView } from "./tasks-views.js";

let dragReady = false;

const VIEWS: [typeof ui.taskView, string][] = [["board", "Board"], ["folders", "Folders"], ["columns", "Columns"], ["projects", "Projects"]];
const GROUPS: [typeof ui.taskGroup, string][] = [["bucket", "Bucket"], ["due", "Due"]];

export function tasksTile(s: TodayScreen): HTMLElement {
  if (!dragReady) {
    dragReady = true;
    initDrag({ commitTask, commitStep, commitBucket: (from, to) => void moveBucket(from, to) });
  }
  indexTasks();
  const w = isWritable();
  const open = openTasks();
  const done = s.today.tasks.filter((t) => t.done && inFilter(t.bucket));
  const board = ui.taskView === "board";
  const byBucket = ui.taskGroup !== "due";
  const count = (b: string): number => open.filter((t) => t.bucket === b || t.bucket.startsWith(b + "/")).length;

  /** A sub-bucket inside a board column: a titled block that is always open. */
  const section = (b: string): HTMLElement => {
    const g = groupDefs().find((x) => x.path === b) as Group;
    const own = inFilter(b);
    return h("div", { class: "subsec", "data-flip": "ss:" + b },
      h("div", { class: "subsec-head", tabindex: "0", "data-drop-group": own ? g.key : null, "data-bucket-drop": b, "data-drag": st.renaming === b || !w ? null : "bucket", "data-path": b, onkeydown: (e) => bucketKey(e, b) },
        bucketLabel(b, count(b)),
        st.renaming !== b && bucketTools(b)),
      deleteConfirm(b),
      own && [taskList(g, true), newRow(g)],
      kidsOf(b).filter(showBucket).map(section),
      newBucketRow(b));
  };

  let body: HTMLElement;
  if (ui.taskView === "folders") body = foldersView();
  else if (ui.taskView === "columns") body = columnsView();
  else if (ui.taskView === "projects") body = projectsView();
  else {
    // Sub-buckets either sit inside their top-level bucket's column, or get columns of their own.
    const groups = groupDefs();
    const nest = byBucket && ui.boardNest !== "columns";
    const cols = !byBucket ? groups.filter((g) => g.accept !== false || tasksIn(g).length)
      : nest ? groups.filter((g) => (g.path ? !g.path.includes("/") && showBucket(g.path) : inFilter("")))
      : groups.filter((g) => inFilter(g.path ?? ""));
    const mk = (g: Group): HTMLElement => {
      const p = g.path ?? "";
      const named = byBucket && !!p;
      return h("div", { class: `bcol ${nest ? "nested" : ""}`, "data-flip": "col:" + g.key },
        h("div", { class: "bcol-head", "data-drop-group": g.accept === false || (byBucket && !inFilter(p)) ? null : g.key, "data-bucket-drop": byBucket ? p : null, "data-drag": named && w && st.renaming !== p ? "bucket" : null, "data-path": named ? p : null },
          named && st.renaming === p
            ? bucketLabel(p)
            : [h("span", { class: `bname ${g.tone === "bad" ? "bad-t" : ""}` }, nest ? g.label : g.full || g.label), h("span", { class: "count" }, String(nest && p ? count(p) : tasksIn(g).length))],
          named && h("span", { style: "margin-left:auto;display:flex" }, bucketTools(p)),
          byBucket && !p && w && h("button", { class: "btn icon", style: "margin-left:auto", title: "New bucket", "aria-label": "New bucket", onclick: () => { st.newBucketIn = ""; render(); } }, ic("folderPlus", 15))),
        named && deleteConfirm(p),
        (!nest || inFilter(p)) && [taskList(g, true), newRow(g)],
        nest && p && [kidsOf(p).filter(showBucket).map(section), newBucketRow(p)]);
    };
    body = h("div", { class: "board" },
      boardCols(cols, mk, byBucket, nest, w),
      h("div", { class: "bcol done-col" },
        h("div", { class: "bcol-head", "data-drop-group": w ? "done" : null }, ic("check", 14), "Done", h("span", { class: "count" }, String(done.length))),
        h("div", { class: "dnd-list", "data-kind": "task", "data-group": "done", "aria-label": "Done" }, done.map((t) => taskRow(t, true)))));
  }

  const showAll = (): void => { ui.bucketFilter = []; saveUi(); swapRender(".col-tasks"); };
  const chips = ui.bucketFilter.length > 0 && h("div", { class: "fchips" },
    h("span", { class: "faint" }, "Showing"),
    ui.bucketFilter.map((p) => h("span", { class: "fchip", "data-flip": "chip:" + p }, pretty(p),
      h("button", { "aria-label": `Stop showing only ${pretty(p)}`, onclick: () => { ui.bucketFilter = ui.bucketFilter.filter((x) => x !== p); saveUi(); swapRender(".col-tasks"); } }, ic("x", 10)))),
    h("button", { class: "btn ghost sm", onclick: showAll }, "Show all"));

  return h("section", { class: `tile col-tasks ${board ? "wide" : ""}`, "aria-label": "Tasks" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Tasks ", h("span", { class: "mono faint" }, `${open.length} open`)),
      h("div", { class: "task-tools" },
        bucketFilter(),
        h("button", { class: "btn ghost sm", title: "Show the current task and what is next", onclick: () => void window.__TAURI__.core.invoke("current_open") }, "Now"),
        h("div", { class: "seg", role: "group", "aria-label": "View" }, VIEWS.map(([v, l]) =>
          h("button", { "aria-pressed": String(ui.taskView === v), onclick: () => { ui.taskView = v; saveUi(); swapRender(".col-tasks, .col-cal, .col-habits"); } }, l))),
        board && h("div", { class: "seg", role: "group", "aria-label": "Group by" }, GROUPS.map(([v, l]) =>
          h("button", { "aria-pressed": String(ui.taskGroup === v), onclick: () => { ui.taskGroup = v; saveUi(); swapRender(".col-tasks"); } }, l))),
        w && h("button", { class: "btn ghost sm", "aria-label": "New bucket", title: "New bucket", onclick: () => {
          st.newBucketIn = "";
          if (byDueNow()) { ui.taskGroup = "bucket"; saveUi(); }
          render();
        } }, ic("folderPlus", 14), "Bucket"))),
    chips, w && quickAdd(), body);
}

/** The add row: text, due date, bucket. */
function quickAdd(): HTMLElement {
  const s = S();
  const due = st.addDue ?? (s.prefs.default_due === "today" ? s.today.date : "");
  const bucket = s.today.buckets.includes(st.addBucket) ? st.addBucket : "";
  const text = h("input", { class: "input text", placeholder: "Add a task", "aria-label": "New task", value: st.draft, oninput: (e) => { st.draft = e.target.value; } });
  const opts: ListOption[] = [{ value: "", label: "Tasks", hint: "no bucket" }, ...s.today.buckets.map((b) => ({ value: b, label: b.split("/").pop() ?? b, depth: b.split("/").length }))];
  return h("form", { class: "add-task", onsubmit: (e) => {
    e.preventDefault();
    const v = text.value.trim();
    if (!v) return text.focus();
    void once("add-task", async () => {
      st.draft = "";
      st.addDue = undefined;
      if (!(await addTask(v, due, bucket))) {
        st.draft = v;
        render();
      }
    });
  } }, text,
    duePicker(due, dueCtx(), (k) => { st.addDue = k; render(); }),
    listbox(opts, { label: "Bucket", prefix: "In", value: bucket, onChange: (v) => { st.addBucket = v; render(); } }),
    h("button", { class: "btn accent", type: "submit" }, ic("plus", 14), "Add"));
}

/** Board columns plus, for buckets, the new-bucket column: after its parent's columns, or a "+ New bucket" at the end. */
function boardCols(cols: Group[], mk: (g: Group) => HTMLElement, byBucket: boolean, nest: boolean, writable: boolean): HTMLElement[] {
  const out = cols.map(mk);
  if (!byBucket || !writable) return out;
  const p = st.newBucketIn;
  if (p === null || (nest && p !== "")) {
    out.push(h("button", { class: "bcol addcol", "data-flip": "col:add", onclick: () => { st.newBucketIn = ""; render(); } }, ic("folderPlus", 15), "New bucket"));
    return out;
  }
  let at = out.length;
  if (p) {
    const last = cols.reduce((k, g, i) => ((g.path ?? "") === p || (g.path ?? "").startsWith(p + "/") ? i : k), -1);
    if (last >= 0) at = last + 1;
  }
  out.splice(at, 0, h("div", { class: "bcol newcol", "data-flip": "col:new" },
    h("div", { class: "bcol-head" }, ic("folderPlus", 14), p ? `Inside ${pretty(p)}` : "New bucket"),
    newBucketRow(p)));
  return out;
}
