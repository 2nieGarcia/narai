// One-level-at-a-time bucket picker shared by the dashboard and the now window (#51).
// Values: null = no bucket, "" = root Tasks, "A/B" = nested bucket.
import { h } from "./dom.js";

export const bucketLabel = (b: string | null): string => (b === null ? "No bucket" : b === "" ? "Tasks" : b.replaceAll("/", " › "));

export interface BucketTreeOptions {
  anchor: HTMLElement;
  /** Bucket paths without the root; the root "Tasks" row is always added. */
  buckets: string[];
  current: string | null;
  allowNone: boolean;
  onPick: (bucket: string | null) => void;
  onClose?: () => void;
}

const parentOf = (b: string): string => (b.includes("/") ? b.slice(0, b.lastIndexOf("/")) : "");
let closeOpen: (() => void) | null = null;
/** The anchor of the picker that just closed: mousedown on it closes, so its click must not reopen. */
let lastClose = { anchor: null as HTMLElement | null, at: 0 };

export function openBucketTree(o: BucketTreeOptions): void {
  if (lastClose.anchor === o.anchor && performance.now() - lastClose.at < 250) return;
  closeOpen?.();
  const previous = document.activeElement as HTMLElement | null;
  const kids = (level: string): string[] => o.buckets.filter((b) => b !== "" && parentOf(b) === level);
  const hasKids = (v: string | null): boolean => !!v && kids(v).length > 0;
  let level = o.current ? parentOf(o.current) : "";
  let rows: (string | null)[] = [];
  const at = (i: number): string | null => rows[i] ?? null;
  let idx = 0;
  const build = (): void => {
    rows = level === "" ? [...(o.allowNone ? [null] : []), "", ...kids("")] : kids(level);
  };
  build();
  idx = Math.max(0, rows.indexOf(o.current));

  const pop = h("div", { class: "bt-pop", role: "listbox", tabindex: "-1", "aria-label": "Bucket" });
  const name = (v: string | null): string => (v === null ? "None" : v === "" ? "Tasks" : v.slice(v.lastIndexOf("/") + 1));

  let closed = false;
  function close(): void {
    // remove() fires focusout, which calls close() again before the node is gone.
    if (closed) return;
    closed = true;
    closeOpen = null;
    document.removeEventListener("mousedown", outside, true);
    pop.remove();
    previous?.focus();
    o.onClose?.();
  }
  function pick(v: string | null): void {
    close();
    o.onPick(v);
  }
  function into(i: number): void {
    const v = at(i);
    if (!hasKids(v)) return;
    level = v as string;
    build();
    idx = 0;
    draw();
  }
  function out(): void {
    if (level === "") return;
    const old = level;
    level = parentOf(old);
    build();
    idx = Math.max(0, rows.indexOf(old));
    draw();
  }
  function draw(): void {
    pop.replaceChildren(
      ...(level !== "" ? [h("div", { class: "bt-back", onclick: out }, `‹ ${bucketLabel(level)}`)] : []),
      ...rows.map((v, i) => h("div", {
        class: `bt-opt${i === idx ? " active" : ""}`, role: "option", "aria-selected": String(i === idx),
        onclick: () => pick(v),
      },
        h("span", { class: "bt-tick" }, v === o.current ? "✓" : ""),
        h("span", {}, name(v)),
        hasKids(v) && h("span", { class: "bt-go", title: "Open", onclick: (e: Event) => { e.stopPropagation(); into(i); } }, "›"))));
    pop.querySelector(".active")?.scrollIntoView({ block: "nearest" });
  }
  function outside(e: Event): void {
    if (pop.contains(e.target as Node)) return;
    lastClose = { anchor: o.anchor, at: performance.now() };
    close();
  }

  pop.addEventListener("keydown", (e) => {
    const k = e.key;
    if (k === "ArrowDown" || k === "ArrowUp") idx = (idx + (k === "ArrowDown" ? 1 : -1) + rows.length) % rows.length;
    else if (k === "ArrowRight") into(idx);
    else if (k === "ArrowLeft") out();
    else if (k === "Enter") return pick(at(idx)), e.preventDefault(), e.stopPropagation();
    // Tab closes too: left alone it moves focus out and the open picker stops hearing keys.
    else if (k === "Escape" || k === "Tab") return close(), e.preventDefault(), e.stopPropagation();
    else return;
    e.preventDefault();
    e.stopPropagation();
    draw();
  });

  // Focus leaving the picker (a click elsewhere, another window) closes it, so it never sits open deaf.
  pop.addEventListener("focusout", (e) => {
    if (!pop.contains(e.relatedTarget as Node | null)) close();
  });

  draw();
  document.body.append(pop);
  // Under the anchor, flipped above when there is no room, and kept inside the window.
  const a = o.anchor.getBoundingClientRect();
  const r = pop.getBoundingClientRect();
  const below = a.bottom + 4 + r.height <= innerHeight || a.top < r.height + 4;
  pop.style.left = `${Math.max(4, Math.min(a.left, innerWidth - r.width - 4))}px`;
  pop.style.top = `${Math.max(4, below ? a.bottom + 4 : a.top - r.height - 4)}px`;
  closeOpen = close;
  document.addEventListener("mousedown", outside, true);
  pop.focus();
}
