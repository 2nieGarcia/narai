// Tasks tile, part 3: the views that browse buckets like folders: Folders, Columns and Projects.
import { isWritable, render, ui, saveUi } from "../app.js";
import { h, ic } from "../ui/dom.js";
import {
  bucketKey, bucketStats, childBuckets, hue, rootEmpty, goTo, groupByPath, inFilter, kidsOf, leaf, openTasks, parentOf, pretty, st, tasksIn, viewAt, topBuckets,
} from "./tasks-core.js";
import { bucketLabel, bucketTarget, bucketTools, linkMark, linkOf, newBucketRow, newRow, taskList } from "./tasks-parts.js";

const pathCrumbs = (p: string): string[] => ["", ...(p ? p.split("/").map((_, i, a) => a.slice(0, i + 1).join("/")) : [])];
const folderIcon = (size: number): HTMLElement => h("span", { class: "fi" }, ic("folderFill", size));
const addBtn = (cls: string, parent: string, ...kids: (string | HTMLElement)[]): HTMLElement | null =>
  isWritable() && !linkOf(parent) ? h("button", { class: cls, onclick: () => { st.newBucketIn = parent; render(); } }, ...kids) : null;

function crumbBar(at: string): HTMLElement {
  return h("nav", { class: "crumbs", "aria-label": "Where you are" },
    h("button", { class: "btn icon", "aria-label": "Up one level", disabled: !at, onclick: () => goTo(parentOf(at)) }, ic("left")),
    pathCrumbs(at).map((p, i, a) => [
      i > 0 && h("span", { class: "sep", "aria-hidden": "true" }, "›"),
      h("button", { class: `crumb ${i === a.length - 1 ? "here" : ""}`, "aria-current": i === a.length - 1 ? "location" : null, "data-drop-group": inFilter(p) ? "b:" + p : null, "data-bucket-drop": p, onclick: () => goTo(p) }, p ? leaf(p) : "All tasks"),
    ]));
}

/** 1. Folders: like a file explorer. Sub-buckets as folder cards, then this bucket's own tasks. */
function folderCard(b: string): HTMLElement {
  const s = bucketStats(b);
  return h("div", bucketTarget(b, `fcard ${hue(b)}`, { "data-bucket-axis": "x", "data-flip": "fc:" + b, "aria-label": `${pretty(b)}, ${s.open} open` }),
    folderIcon(24),
    h("div", { class: "fbody" },
      st.renaming === b ? bucketLabel(b) : h("span", { class: "fname" }, leaf(b), " ", linkMark(b)),
      h("span", { class: "fmeta" }, `${s.open} open`, s.kids > 0 && `, ${s.kids} inside`, s.due > 0 && h("span", { class: "tag accent" }, `${s.due} due`)),
      h("span", { class: "fbar", "aria-hidden": "true" }, h("i", { style: `width:${s.total ? Math.round((s.done / s.total) * 100) : 0}%` }))),
    st.renaming !== b && bucketTools(b));
}
export function foldersView(): HTMLElement {
  const at = viewAt();
  const g = groupByPath(at);
  return h("div", { class: "xview" },
    crumbBar(at),
    h("div", { class: "fgrid" },
      childBuckets(at).map(folderCard),
      st.newBucketIn === at && isWritable()
        ? h("div", { class: "fcard newf" }, newBucketRow(at))
        : addBtn("fcard addf", at, ic("folderPlus", 18), at ? "New bucket inside" : "New bucket")),
    !rootEmpty(at) && [
    h("div", { class: "fsec-head" }, at ? `Tasks in ${leaf(at)}` : "Tasks with no bucket", h("span", { class: "count" }, String(tasksIn(g).length))),
    inFilter(at) ? [taskList(g, true), newRow(g)] : h("p", { class: "faint" }, "Hidden by the bucket filter.")]);
}

/** 2. Columns: like a Finder column view. Every level of the path stays on screen, left to right. */
function millerCol(p: string, selected: string | undefined): HTMLElement {
  const g = groupByPath(p);
  return h("div", { class: "mcol", "data-flip": "mc:" + p },
    h("div", { class: "mhead" }, p ? leaf(p) : "All tasks", h("span", { class: "count" }, String(p ? bucketStats(p).open : openTasks().length))),
    childBuckets(p).map((b) => [
      h("div", bucketTarget(b, `mrow ${hue(b)} ${b === selected ? "on" : ""}`, { "data-bucket-axis": "y", "aria-current": b === selected ? "true" : null }),
        folderIcon(16),
        st.renaming === b ? bucketLabel(b) : h("span", { class: "fname" }, leaf(b), " ", linkMark(b)),
        h("span", { class: "count" }, String(bucketStats(b).open)),
        st.renaming !== b && bucketTools(b),
        h("span", { class: "chev", "aria-hidden": "true" }, ic("right", 14))),
    ]),
    st.newBucketIn === p && isWritable() ? newBucketRow(p) : addBtn("newrow", p, ic("folderPlus", 14), "New bucket"),
    !rootEmpty(p) && [
    h("div", { class: "mdiv", "aria-hidden": "true" }),
    inFilter(p) && [taskList(g, false), newRow(g)]]);
}
export function columnsView(): HTMLElement {
  const at = viewAt();
  const chain = pathCrumbs(at);
  return h("div", { class: "xview" }, crumbBar(at), h("div", { class: "miller" }, chain.map((p, i) => millerCol(p, chain[i + 1]))));
}

/** 3. Projects: a bucket tree on the left; the chosen bucket on the right as a board of its sections. */
function treeRows(b: string, depth: number, at: string): (HTMLElement | false)[] {
  const kids = childBuckets(b);
  const open = ui.folds.includes(b) || at.startsWith(b + "/");
  return [
    h("div", bucketTarget(b, `prow ${hue(b)} ${b === at ? "on" : ""}`, { "data-bucket-axis": "y", style: `padding-left:${6 + depth * 14}px`, "aria-current": b === at ? "true" : null }),
      kids.length
        ? h("button", { class: "tw", "aria-label": `${open ? "Collapse" : "Expand"} ${leaf(b)}`, "aria-expanded": String(open), onclick: () => {
            ui.folds = open ? ui.folds.filter((x) => x !== b) : [...ui.folds, b];
            saveUi();
            render();
          } }, ic(open ? "chev" : "right", 12))
        : h("span", { class: "tw-sp" }),
      folderIcon(15),
      h("span", { class: "fname" }, leaf(b), " ", linkMark(b)),
      h("span", { class: "count" }, String(bucketStats(b).open))),
    ...(open ? kids.flatMap((k) => treeRows(k, depth + 1, at)) : []),
  ];
}
export function projectsView(): HTMLElement {
  const at = viewAt();
  const g = groupByPath(at);
  const secs = childBuckets(at);
  const w = isWritable();
  return h("div", { class: "xview projects" },
    h("aside", { class: "ptree", "aria-label": "Buckets" },
      h("div", { class: `prow ${at === "" ? "on" : ""}`, role: "button", tabindex: "0", "data-bucket-drop": "", "data-drop-group": inFilter("") ? "b:" : null, onclick: () => goTo(""), onkeydown: (e) => (e.key === "Enter" || e.key === " ") && goTo("") },
        h("span", { class: "tw-sp" }), ic("folder", 15), h("span", { class: "fname" }, "All tasks"), h("span", { class: "count" }, String(openTasks().length))),
      topBuckets().map((b) => treeRows(b, 0, at))),
    h("section", { class: "ppane" },
      h("div", { class: "phead" },
        h("div", {}, h("h3", { class: "ptitle" }, !at ? "All tasks" : st.renaming === at ? bucketLabel(at) : leaf(at)), at.includes("/") && h("span", { class: "faint", style: "font-size:12px" }, `in ${pretty(parentOf(at))}`)),
        at && st.renaming !== at && bucketTools(at)),
      h("div", { class: "board" },
        !rootEmpty(at) && (inFilter(at) || !secs.length) && h("div", { class: "bcol" },
          h("div", { class: "bcol-head", "data-drop-group": inFilter(at) ? g.key : null }, h("span", { class: "bname" }, at ? "No section" : "No bucket"), h("span", { class: "count" }, String(tasksIn(g).length))),
          inFilter(at) && [taskList(g, true), newRow(g)]),
        secs.map((b) => {
          const sg = groupByPath(b);
          const deeper = kidsOf(b).length;
          return h("div", { class: `bcol ${hue(b)}`, "data-flip": "pc:" + b },
            h("div", { class: "bcol-head", "data-drag": st.renaming === b || !w ? null : "bucket", "data-path": b, "data-bucket-drop": b, "data-bucket-axis": "x", "data-drop-group": inFilter(b) ? sg.key : null, tabindex: w ? "0" : null, onkeydown: (e: KeyboardEvent) => bucketKey(e, b) },
              st.renaming === b ? bucketLabel(b) : [h("span", { class: "bname" }, leaf(b)), linkMark(b), h("span", { class: "count", title: "Open tasks here and inside" }, String(bucketStats(b).open))],
              st.renaming !== b && h("span", { style: "margin-left:auto;display:flex" }, bucketTools(b))),
            deeper > 0 && h("button", { class: "subchip", onclick: () => goTo(b) }, folderIcon(13), `${deeper} inside`, ic("right", 12)),
            inFilter(b) && [taskList(sg, true), newRow(sg)]);
        }),
        st.newBucketIn === at && w
          ? h("div", { class: "bcol newcol" }, h("div", { class: "bcol-head" }, ic("folderPlus", 14), at ? "New bucket inside" : "New bucket"), newBucketRow(at))
          : addBtn("bcol addcol", at, ic("folderPlus", 15), at ? "New bucket inside" : "New bucket"))));
}

