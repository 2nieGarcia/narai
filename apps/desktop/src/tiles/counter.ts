// One dashboard card per counter (water, pages, ...) and the counter dialog. Amounts are thousandths (milli).
import { act, isWritable, once, render, view } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { askAt } from "../ui/confirm.js";
import { closePop, menu, popover } from "../ui/pop.js";
import { toast } from "../ui/toast.js";
import { shortcutInput } from "../settings.js";
import { openPanel } from "../shelf.js";
import type { CounterToday, TodayScreen } from "../types.js";

/** The two boxes that bind this counter's add and remove shortcuts. */
function openKeys(anchor: HTMLElement, s: TodayScreen, c: CounterToday): void {
  const k = s.prefs.counter_shortcuts.find((x) => x.counter === c.slug);
  const amt = `${fmtAmt(c.step)}${c.unit ? " " + c.unit : ""}`;
  const row = (label: string, box: HTMLElement) => h("label", { class: "counter-keys-row" }, h("span", {}, label), box);
  popover(anchor, h("div", { class: "counter-keys-pop" },
    h("strong", {}, "Shortcuts"),
    row(`Add ${amt}`, shortcutInput("counter+:" + c.slug, k?.add ?? "", c.name + " add", closePop)),
    row(`Remove ${amt}`, shortcutInput("counter-:" + c.slug, k?.remove ?? "", c.name + " remove", closePop)),
    h("small", { class: "faint" }, "Click a box, press the keys. Backspace clears.")));
}

/** Named actions behind the card's "more" button, instead of a row of unnamed icons. */
function moreButton(s: TodayScreen, c: CounterToday): HTMLElement {
  const k = s.prefs.counter_shortcuts.find((x) => x.counter === c.slug);
  const more = h("button", { class: "btn icon", "aria-label": `More for ${c.name}`, "aria-haspopup": "menu", title: "Shortcuts and settings", onclick: () => menu(more, c.name, [
    { label: "Shortcuts…", icon: "keyboard", hint: k?.add || k?.remove || "", run: () => openKeys(more, s, c) },
    { label: "Edit counter…", icon: "edit", run: () => openCounterDialog(c) },
  ]) }, ic("dots", 14));
  return more;
}

/** Milli to text: up to 3 decimals, no trailing zeros. */
export const fmtAmt = (milli: number): string => String(Math.round(milli) / 1000);

export function counterTile(s: TodayScreen, c: CounterToday): HTMLElement {
  const ok = isWritable();
  const bump = (delta: number): void => void act("counter_bump", { date: s.today.date, slug: c.slug, delta });
  const unit = c.unit ? ` ${c.unit}` : "";
  const sign = (v: number): string => (v < 0 ? "−" : "+") + fmtAmt(Math.abs(v));
  const btn = (delta: number): HTMLElement => h("button", { class: "btn sm", disabled: !ok, onclick: () => bump(delta) }, sign(delta));
  const typed = h("input", { class: "input counter-in", type: "text", inputmode: "decimal", placeholder: "Add…", disabled: !ok, "aria-label": `Add to ${c.name}`,
    onkeydown: (e: KeyboardEvent) => {
      if (e.key !== "Enter") return;
      const v = (e.currentTarget as HTMLInputElement).value.trim().replace(",", ".").replace("−", "-");
      const n = Number(v);
      if (v && !/^[+-]?\d*\.?\d+$/.test(v)) return toast({ kind: "err", title: "Type a number to add, like 2.5." });
      if (n === 0) return;
      bump(Math.round(n * 1000));
    } });
  const max = Math.max(1, ...c.week);
  return h("section", { class: "tile col-counter", "aria-label": c.name },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, c.name),
      ok && h("button", { class: "btn icon", "aria-label": `Reset ${c.name} to 0`, title: "Reset to 0", disabled: c.count === 0, onclick: (e: MouseEvent) =>
        askAt(e.currentTarget as HTMLElement, {
          title: `Reset ${c.name} to 0?`, detail: "Only today's count. Past days stay as they are.", confirm: "Reset", danger: true,
          // The count floors at 0, so this also clears presses made while the question was open.
          onConfirm: () => bump(-Number.MAX_SAFE_INTEGER),
        }) }, ic("reset", 14)),
      ok && moreButton(s, c)),
    h("div", { class: "counter-val" }, h("span", { class: "counter-n mono" }, fmtAmt(c.count)), h("span", { class: "counter-unit" }, c.target != null ? `of ${fmtAmt(c.target)}${unit}` : unit)),
    c.target != null && h("div", { class: "track" }, h("i", { style: `width:${c.target > 0 ? Math.min(100, (c.count / c.target) * 100) : 0}%` })),
    h("div", { class: "counter-btns" }, btn(-c.step), btn(c.step), c.quick.map((q) => h("span", { class: "counter-q" }, btn(q))), typed),
    h("div", { class: "counter-week", "aria-hidden": "true" }, c.week.map((v, i) =>
      h("i", { class: i === c.week.length - 1 ? "today" : "", style: `height:${Math.max(2, (Math.max(0, v) / max) * 100)}%` }))));
}

const bar = (c: CounterToday): HTMLElement | null =>
  c.target ? h("span", { class: "track" }, h("i", { style: `width:${Math.min(100, (c.count / c.target) * 100)}%` })) : null;

/** Counters as one row at the foot of the sheet: it scrolls sideways, however many there are. */
export function counterStrip(s: TodayScreen): HTMLElement | null {
  if (s.prefs.shelf.counters !== "pin" || !s.today.counters.length) return null;
  const ok = isWritable();
  const bump = (c: CounterToday, delta: number, icon: "minus" | "plus"): HTMLElement => {
    const amt = fmtAmt(c.step);
    return h("button", { class: "btn icon round", type: "button", "data-focus": "ct:" + c.slug, disabled: !ok || (delta < 0 && c.count === 0),
      "aria-label": delta < 0 ? `Take ${amt} from ${c.name}` : `Add ${amt} to ${c.name}`, title: `${delta < 0 ? "Take" : "Add"} ${amt}${c.unit ? " " + c.unit : ""}`,
      onclick: () => void act("counter_bump", { date: s.today.date, slug: c.slug, delta }) }, ic(icon, 14));
  };
  return h("section", { class: "strip", "aria-label": "Counters" },
    h("button", { class: "strip-title", type: "button", "data-opens": "counters", title: "Open Counters", onclick: () => openPanel("counters") }, "Counters"),
    h("div", { class: "strip-row", "data-keep": "strip" }, s.today.counters.map((c) => h("div", { class: "strip-one", "data-flip": "ct:" + c.slug },
      h("button", { class: "strip-name", type: "button", "data-opens": "counter:" + c.slug, title: `Open ${c.name}`, onclick: () => openPanel(`counter:${c.slug}`) }, c.name),
      h("span", { class: "strip-n" }, h("b", {}, fmtAmt(c.count)), c.target !== null && h("small", {}, `/${fmtAmt(c.target)}`)),
      bump(c, -c.step, "minus"),
      bump(c, c.step, "plus"),
      bar(c)))),
    ok && h("button", { class: "btn icon round", type: "button", "aria-label": "New counter", title: "New counter", onclick: () => openCounterDialog(null) }, ic("plus", 14)));
}
/** Every counter with all its buttons: the Counters panel. */
export const counterBoard = (s: TodayScreen): HTMLElement[] => [
  h("div", { class: "counter-board" }, s.today.counters.length ? s.today.counters.map((c) => counterTile(s, c)) : h("p", { class: "muted" }, "No counters yet. Count water, pages, coffee, anything.")),
  ...(isWritable() ? [h("button", { class: "btn sm", type: "button", onclick: () => openCounterDialog(null) }, ic("plus", 14), "New counter")] : []),
];

/** The new-counter / edit-counter dialog. Built once and kept in `view.dialog`, so re-renders don't wipe typing. */
export function openCounterDialog(c: CounterToday | null): void {
  const field = (label: string, input: HTMLElement, hint?: string) => h("label", { class: "field" }, h("span", {}, label), input, hint && h("small", {}, hint));
  const name = h("input", { class: "input", placeholder: "e.g., Water", value: c?.name ?? "", "aria-label": "Counter" });
  const unit = h("input", { class: "input", placeholder: "e.g., ml", value: c?.unit ?? "" });
  const step = h("input", { class: "input", inputmode: "decimal", placeholder: "1", value: c ? fmtAmt(c.step) : "1" });
  const quick = h("input", { class: "input", placeholder: "e.g., 250, 500", value: c?.quick.map(fmtAmt).join(", ") ?? "" });
  const target = h("input", { class: "input", inputmode: "decimal", placeholder: "No limit", value: c?.target != null ? fmtAmt(c.target) : "" });
  const err = h("p", { style: "color:var(--bad);font-size:12.5px;margin-top:10px", role: "alert", hidden: true });
  const close = (): void => {
    view.dialog = null;
    render();
  };
  const save = (): void => {
    if (!name.value.trim()) {
      err.textContent = "A counter needs a name.";
      err.hidden = false;
      name.focus();
      return;
    }
    void once("save_counter", async () => {
      const ok = await act("save_counter", {
        slug: c?.slug ?? null,
        name: name.value,
        unit: unit.value.trim() || null,
        step: step.value.trim() || null,
        quick: quick.value.split(",").map((x) => x.trim()).filter(Boolean),
        target: target.value.trim() || null,
      });
      if (!ok) return;
      view.dialog = null;
      render();
    });
  };
  const del = (e: MouseEvent): void => {
    if (!c) return;
    askAt(e.currentTarget as HTMLElement, {
      title: `Delete ${c.name}?`, detail: "Past days keep their counts in the daily notes.", confirm: "Delete", danger: true,
      onConfirm: () => void once("delete_counter", async () => {
        if (!(await act("delete_counter", { slug: c.slug }))) return;
        view.dialog = null;
        render();
      }),
    });
  };
  const title = c ? `Edit ${c.name}` : "New counter";
  view.dialog = [
    h("div", { class: "scrim", onclick: close }),
    h("div", { class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": title, onkeydown: (e: KeyboardEvent) => { if (e.key === "Escape") close(); } },
      h("div", { style: "display:flex;justify-content:space-between;align-items:center" },
        h("h2", { style: "font-size:18px" }, title),
        h("button", { class: "btn icon", "aria-label": "Close", onclick: close }, ic("x"))),
      field("Name", name),
      h("div", { style: "display:grid;grid-template-columns:1fr 1fr;gap:12px" }, field("Unit (optional)", unit), field("Step", step)),
      field("Quick amounts (optional)", quick, "Comma-separated. Each becomes a button."),
      field("Daily target (optional)", target, "Empty means no limit."),
      err,
      h("div", { style: "display:flex;gap:8px;justify-content:flex-end;margin-top:20px" },
        c && h("button", { class: "btn ghost danger", style: "margin-right:auto", onclick: del }, "Delete"),
        h("button", { class: "btn ghost", onclick: close }, "Cancel"),
        h("button", { class: "btn accent", onclick: save }, "Save counter"))),
  ];
  render();
  queueMicrotask(() => name.focus());
}
