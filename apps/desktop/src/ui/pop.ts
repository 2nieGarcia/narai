// Popovers: the base popover, a themed listbox, an action menu, a month grid and the due-date picker.
import { h, ic, type IconName } from "./dom.js";
import { addDays, fmtDue, fmtMonth, iso, parseIso } from "./fmt.js";
import { motion } from "./motion.js";

interface OpenPop {
  node: HTMLElement;
  onClose?: () => void;
  cleanup: () => void;
}
let openPop: OpenPop | null = null;

export function closePop(): void {
  if (!openPop) return;
  const p = openPop;
  openPop = null;
  p.cleanup();
  if (motion() === "off") p.node.remove();
  else {
    p.node.style.pointerEvents = "none";
    p.node.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(-4px) scale(.98)" }], { duration: 120, easing: "ease-in", fill: "forwards" }).onfinish = () => p.node.remove();
  }
  p.onClose?.();
  const next = afterClose;
  afterClose = null;
  if (next) setTimeout(next, 0); // after the click that closed it has run its action
}
export const isPopOpen = (): boolean => openPop !== null;

let afterClose: (() => void) | null = null;
/** Run `fn` once the open popover has closed. */
export const oncePopClosed = (fn: () => void): void => {
  afterClose = fn;
};

export function popover(anchor: HTMLElement, content: Node, opts: { onKey?: (e: KeyboardEvent) => void; onClose?: () => void } = {}): HTMLElement {
  closePop();
  const node = h("div", { class: "pop" }, content);
  document.body.append(node);
  const r = anchor.getBoundingClientRect();
  // Under the anchor, above it when only that fits, and always whole inside the window.
  const tall = node.offsetHeight;
  const under = r.bottom + 6;
  const over = r.top - 6 - tall;
  const top = under + tall <= innerHeight - 8 ? under : over >= 8 ? over : innerHeight - 8 - tall;
  node.style.top = `${Math.max(8, top)}px`;
  node.style.left = `${Math.max(8, Math.min(r.left, innerWidth - node.offsetWidth - 8))}px`;
  const outside = (e: Event): void => {
    const t = e.target as Node;
    if (!node.contains(t) && !anchor.contains(t)) closePop();
  };
  const key = (e: KeyboardEvent): void => {
    if (e.key === "Escape") {
      e.stopPropagation(); // a popover inside a dialog closes alone
      closePop();
      anchor.focus();
    } else opts.onKey?.(e);
  };
  document.addEventListener("pointerdown", outside, true);
  document.addEventListener("keydown", key, true);
  addEventListener("resize", closePop);
  openPop = {
    node,
    onClose: opts.onClose,
    cleanup: () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", key, true);
      removeEventListener("resize", closePop);
    },
  };
  return node;
}

export interface ListOption<T extends string | number = string> {
  value: T;
  label: string;
  depth?: number;
  hint?: string;
  swatch?: string;
}

/** A themed dropdown: arrows, Enter, Esc, typeahead; a real tree for buckets. */
export function listbox<T extends string | number>(
  options: ListOption<T>[],
  o: { value: T; label: string; onChange: (v: T) => void; iconOnly?: IconName; prefix?: string; disabled?: boolean },
): HTMLButtonElement {
  const sel = options.find((x) => x.value === o.value);
  const trigger = h("button", {
    type: "button",
    class: o.iconOnly ? "btn icon" : "lb-trigger",
    role: "combobox",
    "aria-haspopup": "listbox",
    "aria-expanded": "false",
    "aria-label": sel && !o.iconOnly ? `${o.label}: ${sel.label}` : o.label,
    title: o.iconOnly ? o.label : null,
    disabled: o.disabled,
  }, o.iconOnly ? ic(o.iconOnly) : [o.prefix && h("span", { class: "k" }, o.prefix), h("span", { class: "v" }, sel ? sel.label : "Choose"), ic("chev", 14)]);
  trigger.onclick = () => {
    if (openPop && trigger.getAttribute("aria-expanded") === "true") {
      closePop();
      trigger.setAttribute("aria-expanded", "false");
      return;
    }
    let active = Math.max(0, options.findIndex((x) => x.value === o.value));
    let typed = "";
    let at = 0;
    const list = h("ul", { class: "lb-list", role: "listbox", "aria-label": o.label });
    const pick = (i: number): void => {
      closePop();
      trigger.setAttribute("aria-expanded", "false");
      trigger.focus();
      const opt = options[i];
      if (opt && opt.value !== o.value) o.onChange(opt.value);
    };
    const paint = (): void => {
      list.replaceChildren(...options.map((x, i) => h("li", {
        class: `lb-opt ${i === active ? "active" : ""}`,
        role: "option",
        "aria-selected": String(x.value === o.value),
        style: x.depth && x.depth > 1 ? `padding-left:${9 + (x.depth - 1) * 14}px` : null,
        onpointermove: () => {
          if (active !== i) {
            active = i;
            paint();
          }
        },
        onclick: () => pick(i),
      }, x.depth && x.depth > 1 && h("span", { class: "tree" }, "└"), x.swatch && h("span", { style: `width:12px;height:12px;border-radius:3px;background:${x.swatch}` }), x.label, x.hint && h("span", { class: "faint", style: "font-size:12px" }, x.hint), h("span", { class: "tick" }, ic("check", 14)))));
      list.children[active]?.scrollIntoView({ block: "nearest" });
    };
    paint();
    popover(trigger, list, {
      onKey: (e) => {
        if (e.key === "ArrowDown") { e.preventDefault(); active = (active + 1) % options.length; paint(); }
        else if (e.key === "ArrowUp") { e.preventDefault(); active = (active - 1 + options.length) % options.length; paint(); }
        else if (e.key === "Home") { e.preventDefault(); active = 0; paint(); }
        else if (e.key === "End") { e.preventDefault(); active = options.length - 1; paint(); }
        else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pick(active); }
        else if (e.key === "Tab") closePop();
        else if (e.key.length === 1) {
          typed = Date.now() - at > 700 ? e.key.toLowerCase() : typed + e.key.toLowerCase();
          at = Date.now();
          const hit = options.findIndex((x) => x.label.toLowerCase().startsWith(typed));
          if (hit >= 0) { active = hit; paint(); }
        }
      },
    });
    trigger.setAttribute("aria-expanded", "true");
  };
  return trigger;
}

export interface MenuItem {
  label: string;
  icon: IconName;
  hint?: string;
  run: () => void;
  danger?: boolean;
}
/** An action menu under `anchor`; the first item takes focus. */
export function menu(anchor: HTMLElement, label: string, items: MenuItem[]): void {
  const node = popover(anchor, h("div", { class: "menu", role: "menu", "aria-label": label },
    items.map((i) => h("button", { class: `menu-item ${i.danger ? "danger" : ""}`, role: "menuitem", onclick: () => { closePop(); i.run(); } }, ic(i.icon, 14), i.label, i.hint && h("span", { class: "menu-hint mono" }, i.hint)))));
  node.querySelector("button")?.focus();
}

// ---------- calendar grid ----------
export interface CalOpts {
  today: string;
  /** 1 = Monday first, 0 = Sunday first. */
  weekStart: 0 | 1;
  selected?: string | null;
  mark?: (k: string) => boolean;
  heat?: (k: string) => string;
  extraClass?: (k: string) => string;
  onPick: (k: string) => void;
}
export const weekdayNames = (weekStart: 0 | 1): string[] => (weekStart === 1 ? ["M", "T", "W", "T", "F", "S", "S"] : ["S", "M", "T", "W", "T", "F", "S"]);
export function monthCells(first: Date, weekStart: 0 | 1): Date[] {
  const offset = (first.getDay() - weekStart + 7) % 7;
  const start = addDays(first, -offset);
  return Array.from({ length: 42 }, (_, i) => addDays(start, i));
}
export function calGrid(month: Date, o: CalOpts): HTMLElement {
  return h("div", { class: "cal-grid", role: "grid" },
    weekdayNames(o.weekStart).map((w) => h("span", { class: "wd" }, w)),
    monthCells(month, o.weekStart).map((d) => {
      const k = iso(d);
      const cls = [d.getMonth() !== month.getMonth() && "out", k === o.today && "today", k === o.selected && "sel", o.heat?.(k), o.extraClass?.(k)].filter(Boolean).join(" ");
      return h("button", { type: "button", class: cls, "aria-label": fmtDue.format(d), "aria-pressed": String(k === o.selected), onclick: () => o.onPick(k) }, String(d.getDate()), o.mark?.(k) && h("span", { class: "mk" }));
    }));
}

/** The due-date picker: quick picks plus a themed month. `hasDue` dots the days with something due. */
export function duePicker(
  current: string | null,
  ctx: { today: string; weekStart: 0 | 1; hasDue?: (k: string) => boolean; disabled?: boolean },
  onPick: (k: string) => void,
): HTMLButtonElement {
  const now = parseIso(ctx.today);
  const trigger = h("button", { type: "button", class: "lb-trigger", disabled: ctx.disabled, "aria-label": `Due date: ${current ? fmtDue.format(parseIso(current)) : "none"}` },
    ic("cal", 14), h("span", { class: "v" }, current ? (current === ctx.today ? "Today" : fmtDue.format(parseIso(current))) : "No date"));
  trigger.onclick = () => {
    const base = current ? parseIso(current) : now;
    let month = new Date(base.getFullYear(), base.getMonth(), 1);
    const nextMon = addDays(now, ((8 - now.getDay()) % 7) || 7);
    const sat = addDays(now, (6 - now.getDay() + 7) % 7);
    const done = (k: string): void => {
      closePop();
      onPick(k);
    };
    const body = h("div");
    const paint = (): void => body.replaceChildren(
      h("div", { class: "quick" },
        ([["Today", ctx.today], ["Tomorrow", iso(addDays(now, 1))], ["Weekend", iso(sat)], ["Next week", iso(nextMon)], ["No date", ""]] as const).map(([l, k]) => h("button", { type: "button", onclick: () => done(k) }, l))),
      h("div", { class: "cal" },
        h("div", { class: "cal-head" },
          h("button", { class: "btn icon", type: "button", "aria-label": "Previous month", onclick: () => { month = new Date(month.getFullYear(), month.getMonth() - 1, 1); paint(); } }, ic("left")),
          h("span", {}, fmtMonth.format(month)),
          h("button", { class: "btn icon", type: "button", "aria-label": "Next month", onclick: () => { month = new Date(month.getFullYear(), month.getMonth() + 1, 1); paint(); } }, ic("right"))),
        calGrid(month, { today: ctx.today, weekStart: ctx.weekStart, selected: current, mark: ctx.hasDue, onPick: done })));
    paint();
    popover(trigger, body);
  };
  return trigger;
}
