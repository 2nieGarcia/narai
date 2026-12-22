// The one "are you sure?" panel (#57). Next to the button that asked on the dashboard; inline in
// small windows. The buttons say what they do, and focus starts on the safe choice when the
// action can't be undone, so Enter never deletes by accident.
import { h } from "./dom.js";
import { closePop, popover } from "./pop.js";

export interface Ask {
  title: string;
  detail?: string;
  /** The action, named: "Delete", "Log 42m". */
  confirm: string;
  /** Can't be undone: red button, focus on Keep. */
  danger?: boolean;
  cancel?: string;
  onConfirm: () => void;
  onCancel?: () => void;
  /** A quiet third choice on the left, like "Don't log". */
  extra?: { label: string; onClick: () => void };
}

let seq = 0;

/** The panel itself; `done` runs before any button's action (closes the popover, swaps the view back). */
export function askPanel(a: Ask, done: () => void = () => undefined): HTMLElement {
  const id = `ask-${++seq}`;
  const btn = (label: string, cls: string, fn: () => void): HTMLButtonElement =>
    h("button", { class: `btn ${cls}`, onclick: () => { done(); fn(); } }, label);
  const no = btn(a.cancel ?? "Keep", "ghost", a.onCancel ?? (() => undefined));
  const yes = btn(a.confirm, a.danger ? "bad" : "accent", a.onConfirm);
  const panel = h("div", { class: "ask", role: "alertdialog", "aria-labelledby": id },
    h("p", { class: "ask-title", id }, a.title),
    a.detail && h("p", { class: "ask-detail" }, a.detail),
    h("div", { class: "ask-acts" }, a.extra && btn(a.extra.label, "quiet-bad", a.extra.onClick), no, yes));
  // The caller puts the panel in the page in the same task, so it is focusable by then.
  queueMicrotask(() => (a.danger ? no : yes).focus());
  return panel;
}

/** Ask next to `anchor`. Esc or a click outside cancels. */
export function askAt(anchor: HTMLElement, a: Ask): void {
  popover(anchor, askPanel(a, () => {
    closePop();
    anchor.focus(); // the keyboard stays where it was
  }));
}
