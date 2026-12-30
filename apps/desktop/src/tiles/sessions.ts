// Today's logged sessions: latest or longest first, edit the minutes and label, delete with a confirm.
import { act, render, ui, saveUi, swapRender } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { fmtClock, hm } from "../ui/fmt.js";
import { askAt } from "../ui/confirm.js";
import { toast } from "../ui/toast.js";
import type { FocusEntry, TodayScreen } from "../types.js";
import { startMs } from "./rhythm.js";

/** The session being edited and what is typed so far; transient, so a re-render keeps it. */
let editing: { of: FocusEntry; mins: string; label: string; focused: boolean; err?: string } | null = null;
const same = (a: FocusEntry, b: FocusEntry): boolean => a.minutes === b.minutes && a.label === b.label && a.start === b.start;
/** Lines added or removed on another device shift positions: stay on the same session, or stop. */
function followEdit(log: FocusEntry[]): void {
  if (!editing) return;
  const { of } = editing;
  const now = log.find((e) => e.line_index === of.line_index && same(e, of)) ?? log.find((e) => same(e, of));
  if (now) editing.of = now;
  else editing = null;
}

const key = (e: FocusEntry): { line: number; minutes: number; label: string | null } => ({ line: e.line_index, minutes: e.minutes, label: e.label });

function editRow(s: TodayScreen, e: FocusEntry, d: NonNullable<typeof editing>): HTMLElement {
  const err = h("p", { style: "color:var(--bad);font-size:12.5px;flex-basis:100%", role: "alert", hidden: !d.err }, d.err ?? "");
  const clear = (): void => {
    delete d.err;
    err.hidden = true;
  };
  const mins = h("input", { class: "input num", type: "number", min: 1, max: 600, value: d.mins, "aria-label": "Minutes", oninput: () => { d.mins = mins.value; clear(); } });
  const label = h("input", { class: "input", value: d.label, oninput: () => { d.label = label.value; clear(); }, placeholder: "Label (optional)", "aria-label": "Label", style: "flex:1;min-width:8rem" });
  const cancel = (): void => {
    editing = null;
    render();
  };
  const save = async (): Promise<void> => {
    const v = Number(mins.value);
    if (!Number.isInteger(v) || v < 1 || v > 600) return toast({ kind: "err", title: "Use a whole number of minutes, 1 to 600." });
    // The start stays, so more minutes move the end; Rust checks this again against the file.
    if (e.start && v > e.minutes) {
      const max = Math.max(1, Math.floor((Date.now() - startMs(s.today.date, e.start, s.prefs.day_start)) / 60000));
      if (v > max) {
        d.err = `That would end in the future. Use ${max} ${max === 1 ? "minute" : "minutes"} or less.`;
        err.textContent = d.err;
        err.hidden = false;
        mins.focus();
        return;
      }
    }
    const ok = await act("edit_focus", { ...key(e), start: e.start, newMinutes: v, newLabel: label.value.trim() || null });
    if (ok) {
      editing = null;
      render();
      toast({ kind: "ok", title: "Session updated" });
    }
  };
  const onkeydown = (ev: KeyboardEvent): void => {
    if (ev.key === "Enter") void save();
    else if (ev.key === "Escape") cancel();
  };
  mins.onkeydown = label.onkeydown = onkeydown;
  if (!d.focused) queueMicrotask(() => mins.focus());
  d.focused = true;
  return h("div", { class: "sess", style: "flex-wrap:wrap" }, mins, h("span", { class: "faint" }, "min"), label,
    h("button", { class: "btn accent sm", onclick: () => void save() }, "Save"),
    h("button", { class: "btn ghost sm", onclick: cancel }, "Cancel"),
    err);
}

function row(s: TodayScreen, e: FocusEntry): HTMLElement {
  if (editing?.of === e) return editRow(s, e, editing);
  const writable = !s.read_only;
  const from = e.start ? startMs(s.today.date, e.start, s.prefs.day_start) : null;
  return h("div", { class: "sess", "data-flip": `sess:${e.line_index}` },
    // An end past midnight reads as the next morning's time, never earlier than the start.
    from !== null && [h("span", { class: "t" }, fmtClock.format(from)), h("span", { class: "to" }, "to"), h("span", { class: "t" }, fmtClock.format(from + e.minutes * 60000))],
    h("span", { class: "lbl" }, e.label ?? ""),
    h("div", { class: "tools" },
      h("button", { class: "btn icon", "aria-label": "Edit session", disabled: !writable, onclick: () => { editing = { of: e, mins: String(e.minutes), label: e.label ?? "", focused: false }; render(); } }, ic("edit", 14)),
      h("button", { class: "btn icon", "aria-label": "Delete session", disabled: !writable, onclick: (ev: Event) => askAt(ev.currentTarget as HTMLElement, {
        title: "Delete this session?",
        detail: `${hm(e.minutes)}${e.label ? `, ${e.label}` : ""}. This can't be undone.`,
        confirm: "Delete",
        danger: true,
        onConfirm: async () => {
          if (await act("delete_focus", key(e))) toast({ kind: "ok", title: "Session deleted", body: hm(e.minutes) });
        },
      }) }, ic("trash", 14))),
    h("span", { class: "tag accent dur" }, hm(e.minutes)),
  );
}

export function sessionsTile(s: TodayScreen): HTMLElement {
  const log = [...s.today.focus_log];
  followEdit(log);
  // Sessions without a start sort by their place in the file, which is the order they were logged.
  const at = (e: FocusEntry): number => (e.start ? startMs(s.today.date, e.start, s.prefs.day_start) : 0);
  log.sort((a, b) => (ui.sessSort === "latest" ? at(b) - at(a) || b.line_index - a.line_index : b.minutes - a.minutes || b.line_index - a.line_index));
  return h("section", { class: "tile col-sessions", "aria-label": "Today's sessions" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Today's sessions"),
      h("div", { class: "seg" }, ([["latest", "Latest"], ["longest", "Longest"]] as const).map(([v, l]) =>
        h("button", { "aria-pressed": String(ui.sessSort === v), onclick: () => { ui.sessSort = v; saveUi(); swapRender(".sess-list"); } }, l)))),
    h("div", { class: "sess-list" }, log.length ? log.map((e) => row(s, e)) : h("p", { class: "faint" }, "No sessions yet today.")),
    h("p", { class: "faint sess-note", style: "font-size:11.5px;margin-top:10px" }, "Only today's sessions can be changed; past days stay as they were."));
}
