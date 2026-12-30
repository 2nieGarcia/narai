// Toasts: a stack (bottom right) or a bar at the top.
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
let cfg = { position: "stack" as "stack" | "top", seconds: 5 };
/** Called by the app whenever a fresh Screen carries new preferences. */
export function configureToasts(position: string, seconds: number): void {
  cfg = { position: position === "top" ? position : "stack", seconds };
}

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

