// Toasts: a stack (bottom right), a bar at the top, or messages inside the floating pill.
import { h, ic } from "./dom.js";

export interface ToastOpts {
  kind?: "ok" | "info" | "err";
  title: string;
  body?: string;
  undo?: () => void;
  /** A newer toast with the same key replaces this one; `dropToast(key)` takes it away. */
  key?: string;
  action?: { label: string; run: () => void };
}
interface PillItem extends ToastOpts {
  kind: "ok" | "info" | "err";
  secs: number;
}

let cfg = { position: "stack" as "stack" | "pill" | "top", seconds: 5, pill: true };
/** Called by the app whenever a fresh Screen carries new preferences. */
export function configureToasts(position: string, seconds: number, pill: boolean): void {
  cfg = { position: position === "pill" || position === "top" ? position : "stack", seconds, pill };
}

const pillQueue: PillItem[] = [];
let pillBusy: PillItem | null = null;

/** Close the toast with this key: what it said is no longer true. */
export function dropToast(key: string): void {
  document.querySelectorAll<HTMLElement>(".toast").forEach((n) => { if (n.dataset.key === key) n.remove(); });
}

/** The newest toast's undo, for Ctrl+Z while that toast is still up. */
let lastUndo: { node: HTMLElement; run: () => void } | null = null;
document.addEventListener("keydown", (e) => {
  if (e.key.toLowerCase() !== "z" || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return;
  const el = document.activeElement;
  // A text field has its own undo.
  if (el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !["checkbox", "radio"].includes(el.type))) return;
  if (!lastUndo?.node.isConnected) return;
  e.preventDefault();
  const u = lastUndo;
  lastUndo = null;
  u.node.remove();
  u.run();
});

export function toast(t: ToastOpts): void {
  const kind = t.kind ?? "ok";
  // The same error twice says nothing new.
  const key = t.key ?? (kind === "err" ? `err:${t.title}` : "");
  if (key) dropToast(key);
  const secs = kind === "err" ? 0 : cfg.seconds; // errors stay until closed
  if (cfg.position === "pill" && cfg.pill && document.querySelector(".pill")) return pillToast({ ...t, kind, secs });
  const pos = cfg.position === "top" ? "at-top" : "stack"; // not "top": that is the page header's class
  let box = document.querySelector<HTMLElement>(`.toasts.${pos}`);
  document.querySelectorAll(".toasts").forEach((b) => {
    if (b !== box) b.remove();
  });
  if (!box) {
    box = h("section", { class: `toasts ${pos}`, "aria-label": "Notifications" });
    document.body.append(box);
  }
  const leave = (): void => {
    if (n.classList.contains("out")) return;
    n.classList.add("out");
    n.addEventListener("animationend", () => n.remove(), { once: true });
  };
  const n = h("div", { class: `toast ${kind}`, role: kind === "err" ? "alert" : "status" },
    h("span", { class: "ti" }, ic(kind === "err" ? "alert" : kind === "info" ? "info" : "check", 12)),
    h("span", { class: "tt" }, t.title),
    h("button", { class: "btn icon tx", "aria-label": "Dismiss", onclick: leave }, ic("x", 14)),
    t.body && h("span", { class: "tb" }, t.body),
    (t.undo || t.action) && h("div", { class: "ta" },
      t.undo && h("button", { class: "btn sm", onclick: () => { t.undo?.(); leave(); } }, "Undo"),
      t.action && h("button", { class: "btn sm", onclick: () => { t.action?.run(); leave(); } }, t.action.label)));
  if (secs) {
    const d = h("i", { class: "drain", style: `animation-duration:${secs}s` });
    d.addEventListener("animationend", leave);
    n.append(d);
  }
  if (key) n.dataset.key = key;
  if (t.undo) lastUndo = { node: n, run: t.undo };
  if (pos === "at-top") box.append(n);
  else box.prepend(n);
  while (box.children.length > 4) (pos === "at-top" ? box.firstElementChild : box.lastElementChild)?.remove();
}

// A sticky error must not hold back newer messages: the next one replaces it.
function pillToast(t: PillItem): void {
  // A keyed message replaces its older self, waiting or showing.
  const same = t.key ? pillQueue.findIndex((q) => q.key === t.key) : -1;
  if (same >= 0) pillQueue.splice(same, 1);
  const replaces = !!t.key && pillBusy?.key === t.key;
  if (replaces) pillQueue.unshift(t);
  else pillQueue.push(t);
  if (!pillBusy || !pillBusy.secs || replaces) nextPill();
}
/** Module-wide, so a replaced message's clock cannot end the new one. */
let pillTimer: ReturnType<typeof setTimeout> | null = null;
function nextPill(): void {
  if (pillTimer) clearTimeout(pillTimer);
  const pill = document.querySelector<HTMLElement>(".pill");
  const t = pillQueue.shift();
  if (!pill || !t) {
    pillBusy = null;
    pill?.classList.remove("msg", "err");
    return;
  }
  pillBusy = t;
  const msg = pill.querySelector<HTMLElement>(".pmsg");
  if (!msg) return;
  const end = (): void => {
    if (pillTimer) clearTimeout(pillTimer);
    pill.classList.remove("msg", "err");
    setTimeout(nextPill, 260);
  };
  msg.replaceChildren(...[
    h("span", { style: `color:var(--${t.kind === "err" ? "bad" : t.kind === "info" ? "accent" : "ok"});display:inline-flex` }, ic(t.kind === "err" ? "alert" : t.kind === "info" ? "info" : "check", 14)),
    h("span", { class: "mt" }, t.title),
    t.body && h("span", { class: "mb" }, t.body),
    t.undo && h("button", { class: "btn sm", onclick: () => { t.undo?.(); end(); } }, "Undo"),
    t.action && h("button", { class: "btn sm", onclick: () => { t.action?.run(); end(); } }, t.action.label),
    h("button", { class: "btn icon", "aria-label": "Dismiss", onclick: end }, ic("x", 14)),
  ].filter((x): x is HTMLElement => !!x));
  msg.setAttribute("role", t.kind === "err" ? "alert" : "status");
  pill.classList.add("msg");
  pill.classList.toggle("err", t.kind === "err");
  pillTimer = t.secs ? setTimeout(end, t.secs * 1000) : null;
  pill.onmouseenter = () => {
    if (pillTimer) clearTimeout(pillTimer);
  };
  pill.onmouseleave = () => {
    if (t.secs && pillBusy === t) pillTimer = setTimeout(end, 1500);
  };
}
/** After a re-render the pill is a fresh node: show the message that was on it again. */
export function restorePillToast(): void {
  if (!pillBusy) return;
  const t = pillBusy;
  pillBusy = null;
  pillQueue.unshift(t);
  nextPill();
}
