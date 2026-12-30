// The pointer drag engine (mouse, pen and touch alike). It finds where a drop would land and tells
// the tile code through `DragHandlers`; it never changes data itself.
//
// Markup it reads: `data-drag="task|step|bucket|habit"` on the thing dragged (`data-id`, `data-path`),
// `.dnd-list[data-kind="task|step|habit"][data-group]` as list targets, `[data-drop-group]` as "drop at
// the end of this group", `[data-bucket-drop]` as a bucket to drop a bucket into. One that also has
// `data-path` and `data-bucket-axis="x|y"` takes a bucket before or after it at its two ends.
import { h } from "./dom.js";
import { flipFrom, flipOnly } from "./motion.js";
import { closePop } from "./pop.js";

export interface DragHandlers {
  /** A task card or row was dropped on `group` (a `data-group` / `data-drop-group` key) at `index` (Infinity = end). */
  commitTask(id: string, group: string, index: number): void;
  /** A step of task `taskId` moved from position `from` to `toIndex` among its siblings. */
  commitStep(taskId: string, from: number, toIndex: number): void;
  /** A bucket was dropped into bucket `to` ("" = top level). */
  commitBucket(from: string, to: string): void;
  /** A bucket was dropped just before or after bucket `target`. */
  reorderBucket(from: string, target: string, where: Where): void;
  /** Habit `from` was dropped just before or after habit `target`; `at` is where it was let go. */
  reorderHabit(from: string, target: string, where: Where, at: DOMRect): void;
  /** False for a bucket nothing can be dropped into (a linked folder). */
  holdsBuckets(path: string): boolean;
}

export type Where = "before" | "after";

interface Target {
  group?: string;
  index?: number;
  path?: string;
  where?: Where;
}
interface State {
  cand: { src: HTMLElement; kind: string; x: number; y: number } | null;
  on: boolean;
  ghost: HTMLElement | null;
  off: { x: number; y: number };
  line: HTMLElement | null;
  target: Target | null;
  hot: Element | null;
  hoverOpen: ReturnType<typeof setTimeout> | null;
  raf: number;
  px: number;
  py: number;
  edgeSince: number | null;
  justEnded: boolean;
}
const DR: State = { cand: null, on: false, ghost: null, off: { x: 0, y: 0 }, line: null, target: null, hot: null, hoverOpen: null, raf: 0, px: 0, py: 0, edgeSince: null, justEnded: false };
let handlers: DragHandlers | null = null;
const parentOf = (p: string): string => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

/** A thing is being dragged: a redraw now would take it, and its list, out of the page. */
export const isDragging = (): boolean => DR.on;

/** Install the document listeners once; `hs` receives every drop. */
export function initDrag(hs: DragHandlers): void {
  handlers = hs;
}

document.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  const t = e.target as Element;
  const src = t.closest<HTMLElement>("[data-drag]");
  if (!src || t.closest("input, textarea, .btn, .check, .lb-trigger, .seg")) return;
  if (src.dataset.drag === "task" && t.closest(".peek")) return;
  DR.cand = { src, kind: src.dataset.drag ?? "", x: e.clientX, y: e.clientY };
});
document.addEventListener("pointermove", (e) => {
  if (!DR.cand) return;
  if (!DR.on) {
    if (Math.hypot(e.clientX - DR.cand.x, e.clientY - DR.cand.y) < 5) return;
    beginDrag(e);
  }
  DR.px = e.clientX;
  DR.py = e.clientY;
  if (DR.ghost) {
    DR.ghost.style.left = `${e.clientX - DR.off.x}px`;
    DR.ghost.style.top = `${e.clientY - DR.off.y}px`;
  }
  findTarget();
});
document.addEventListener("pointerup", () => {
  if (DR.on) endDrag(true);
  DR.cand = null;
});
document.addEventListener("pointercancel", () => {
  if (DR.on) endDrag(false);
  DR.cand = null;
});
document.addEventListener("keydown", (e) => {
  if (DR.on && e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    endDrag(false);
    DR.cand = null;
  }
}, true);
// The click that ends a drag must not also open the task.
document.addEventListener("click", (e) => {
  if (DR.justEnded) {
    e.preventDefault();
    e.stopPropagation();
  }
}, true);

function beginDrag(e: PointerEvent): void {
  if (!DR.cand) return;
  const { src, kind } = DR.cand;
  const r = src.getBoundingClientRect();
  const ghost = src.cloneNode(true) as HTMLElement;
  ghost.classList.add("drag-ghost");
  ghost.removeAttribute("data-drag");
  Object.assign(ghost.style, { width: `${r.width}px`, left: `${r.left}px`, top: `${r.top}px` });
  document.body.append(ghost);
  src.classList.add("drag-src");
  document.body.classList.add("dragging", kind === "bucket" ? "dragging-bucket" : "dragging-item");
  closePop();
  DR.on = true;
  DR.ghost = ghost;
  DR.off = { x: e.clientX - r.left, y: e.clientY - r.top };
  DR.line = h(src.tagName === "LI" ? "li" : "div", { class: "drop-line", "aria-hidden": "true" });
  DR.target = null;
  DR.hot = null;
  DR.raf = requestAnimationFrame(autoScroll);
}
function clearMarks(): void {
  document.querySelectorAll(".over, .drop-hot").forEach((n) => n.classList.remove("over", "drop-hot"));
}
function findTarget(): void {
  if (!DR.cand || !DR.line) return;
  const { kind, src } = DR.cand;
  const under = document.elementFromPoint(DR.px, DR.py);
  clearMarks();
  DR.target = null;
  if (kind === "bucket") {
    // Onto another bucket: goes inside it. Onto "Top level" or the Tasks column: comes out.
    DR.line.remove();
    DR.line.classList.remove("at-edge", "x", "y");
    const tgt = under?.closest<HTMLElement>("[data-bucket-drop]");
    const from = src.dataset.path ?? "";
    if (!tgt) return;
    const to = tgt.dataset.bucketDrop ?? "";
    if (to === from || to.startsWith(from + "/")) return;
    const r = tgt.getBoundingClientRect();
    // Folder cards stand side by side until a narrow window stacks them.
    const stacked = tgt.matches(".fcard") && r.width > (tgt.parentElement as HTMLElement).clientWidth * 0.75;
    const axis = stacked ? "y" : tgt.dataset.bucketAxis;
    if (tgt.dataset.path && axis) {
      const at = axis === "x" ? (DR.px - r.left) / r.width : (DR.py - r.top) / r.height;
      if (at < 0.25 || at > 0.75) {
        const where: Where = at < 0.5 ? "before" : "after";
        edgeLine(DR.line, tgt, axis, where);
        DR.target = { path: to, where };
        return;
      }
    }
    if (to === parentOf(from) || handlers?.holdsBuckets(to) === false) return;
    tgt.classList.add("drop-hot");
    DR.target = { path: to };
    return;
  }
  if (kind === "habit") {
    DR.line.remove();
    const list = src.parentElement as HTMLElement;
    if (under?.closest('.dnd-list[data-kind="habit"]') !== list) return;
    // Nearest row by height, then by side: with two columns, two rows share a height.
    const far = (n: HTMLElement): [number, number] => {
      const r = n.getBoundingClientRect();
      return [Math.max(r.top - DR.py, DR.py - r.bottom, 0), Math.abs(DR.px - r.left - r.width / 2)];
    };
    const [near] = [...list.querySelectorAll<HTMLElement>(':scope > [data-drag="habit"]')]
      .map((n) => ({ n, d: far(n) })).sort((a, b) => a.d[0] - b.d[0] || a.d[1] - b.d[1]);
    if (!near || near.n === src) return;
    const r = near.n.getBoundingClientRect();
    const two = getComputedStyle(list).gridTemplateColumns.includes(" ");
    const where: Where = (two ? DR.px < r.left + r.width / 2 : DR.py < r.top + r.height / 2) ? "before" : "after";
    if (two) edgeLine(DR.line, near.n, "x", where);
    else near.n[where](DR.line);
    DR.target = { path: near.n.dataset.id, where };
    return;
  }
  const sum = kind === "task" ? under?.closest<HTMLElement>("[data-drop-group]") ?? null : null;
  if (sum !== DR.hot) {
    if (DR.hoverOpen) clearTimeout(DR.hoverOpen);
    DR.hoverOpen = null;
    DR.hot = sum;
  }
  if (sum) {
    // Onto a bucket header (or Done): goes to the end. A closed bucket opens after a short hover.
    DR.line.remove();
    sum.classList.add("drop-hot");
    DR.target = { group: sum.dataset.dropGroup, index: Infinity };
    const fold = sum.parentElement;
    if (fold instanceof HTMLDetailsElement && !fold.open && !DR.hoverOpen) {
      DR.hoverOpen = setTimeout(() => {
        fold.open = true;
        DR.hoverOpen = null;
      }, 550);
    }
    return;
  }
  const list = kind === "task"
    ? under?.closest<HTMLElement>('.dnd-list[data-kind="task"]') ?? under?.closest(".bcol")?.querySelector<HTMLElement>('.dnd-list[data-kind="task"]') ?? null
    : under?.closest<HTMLElement>('.dnd-list[data-kind="step"]') ?? null;
  if (!list || list.dataset.accept === "false" || (kind === "step" && list !== src.parentElement)) {
    DR.line.remove();
    return;
  }
  list.classList.add("over");
  const items = [...list.querySelectorAll<HTMLElement>(`:scope > [data-drag="${kind}"]`)].filter((n) => n !== src);
  let i = items.findIndex((n) => {
    const r = n.getBoundingClientRect();
    return DR.py < r.top + r.height / 2;
  });
  if (i < 0) i = items.length;
  const before = items[i];
  if (before) list.insertBefore(DR.line, before);
  else list.append(DR.line);
  DR.target = kind === "task" ? { group: list.dataset.group, index: i } : { index: i };
}
/** The drop line floated over one edge of a bucket, so nothing shifts under the pointer. */
function edgeLine(line: HTMLElement, tgt: HTMLElement, axis: string, where: Where): void {
  // A head stands for its whole column or section.
  const head = tgt.matches(".bcol-head, .subsec-head");
  const r = (head ? (tgt.parentElement as HTMLElement) : tgt).getBoundingClientRect();
  const after = where === "after";
  line.classList.add("at-edge", axis);
  Object.assign(line.style, axis === "x"
    ? { left: `${(after ? r.right : r.left) - 1}px`, top: `${r.top}px`, width: "", height: `${r.height}px` }
    : { left: `${r.left}px`, top: `${(after ? r.bottom : r.top) - 1}px`, width: `${r.width}px`, height: "" });
  document.body.append(line);
}
function autoScroll(): void {
  if (!DR.on) return;
  const edge = 44;
  let moved = false;
  const near = DR.py < edge ? -1 : DR.py > innerHeight - edge ? 1 : 0;
  // Only scroll when the pointer waits at the edge: passing through it on the way must not.
  if (!near) DR.edgeSince = null;
  else {
    DR.edgeSince ??= performance.now();
    if (performance.now() - DR.edgeSince > 300) {
      const depth = near < 0 ? edge - DR.py : DR.py - innerHeight + edge;
      document.querySelector(".page")?.scrollBy(0, near * Math.max(1, Math.round((depth / edge) * 9)));
      moved = true;
    }
  }
  const boardEl = document.elementFromPoint(DR.px, DR.py)?.closest(".board");
  if (boardEl) {
    const r = boardEl.getBoundingClientRect();
    if (DR.px < r.left + 44) {
      boardEl.scrollLeft -= 8;
      moved = true;
    } else if (DR.px > r.right - 44) {
      boardEl.scrollLeft += 8;
      moved = true;
    }
  }
  // A long column scrolls by itself, so a drag near its top or bottom edge moves it.
  const col = document.elementFromPoint(DR.px, DR.py)?.closest(".bcol, .xview, .habit-list");
  if (col && col.scrollHeight > col.clientHeight) {
    const r = col.getBoundingClientRect();
    const by = DR.py < r.top + 36 ? -7 : DR.py > r.bottom - 36 ? 7 : 0;
    if (by) {
      col.scrollTop += by;
      moved = true;
    }
  }
  if (moved) findTarget();
  DR.raf = requestAnimationFrame(autoScroll);
}
function endDrag(commit: boolean): void {
  cancelAnimationFrame(DR.raf);
  if (DR.hoverOpen) clearTimeout(DR.hoverOpen);
  if (!DR.cand || !DR.ghost) return;
  const { src, kind } = DR.cand;
  const target = DR.target;
  const ghostRect = DR.ghost.getBoundingClientRect();
  DR.ghost.remove();
  DR.line?.remove();
  src.classList.remove("drag-src");
  document.body.classList.remove("dragging", "dragging-bucket", "dragging-item");
  clearMarks();
  DR.on = false;
  DR.hoverOpen = null;
  DR.justEnded = true;
  setTimeout(() => {
    DR.justEnded = false;
    document.dispatchEvent(new Event("dragdone"));
  }, 0);
  if (!commit || !target || !handlers) return;
  if (kind === "bucket") {
    const from = src.dataset.path ?? "";
    if (target.path === undefined) return;
    if (target.where) handlers.reorderBucket(from, target.path, target.where);
    else handlers.commitBucket(from, target.path);
    return;
  }
  if (kind === "habit") {
    if (target.path && target.where) handlers.reorderHabit(src.dataset.id ?? "", target.path, target.where, ghostRect);
    return;
  }
  if (kind === "step") {
    const taskId = (src.parentElement as HTMLElement).dataset.task ?? "";
    handlers.commitStep(taskId, Number(src.dataset.id), target.index ?? 0);
    return;
  }
  // Let the dropped task glide from where the ghost was let go.
  const id = src.dataset.id ?? "";
  flipFrom.set("t:" + id, ghostRect);
  flipOnly.add("t:" + id);
  if (target.group !== undefined) handlers.commitTask(id, target.group, target.index ?? Infinity);
}
