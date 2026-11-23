// Today's logged sessions: latest or longest first, edit the minutes and label, delete with a confirm.
import { act, render, ui, saveUi, swapRender } from "../app.js";
import { h, ic } from "../ui/dom.js";
import { fmtClock, hm } from "../ui/fmt.js";
import { toast } from "../ui/toast.js";
import type { FocusEntry, TodayScreen } from "../types.js";
import { startMs } from "./rhythm.js";

/** Line index of the session being edited / asked about; transient, so a re-render keeps it. */
let editLine: number | null = null;
let delLine: number | null = null;

const key = (e: FocusEntry): { line: number; minutes: number; label: string | null } => ({ line: e.line_index, minutes: e.minutes, label: e.label });

function editRow(e: FocusEntry): HTMLElement {
  const mins = h("input", { class: "input num", type: "number", min: 1, max: 600, value: String(e.minutes), "aria-label": "Minutes" });
  const label = h("input", { class: "input", value: e.label ?? "", placeholder: "Label (optional)", "aria-label": "Label", style: "flex:1;min-width:8rem" });
  const cancel = (): void => {
    editLine = null;
    render();
  };
  const save = async (): Promise<void> => {
    const v = Number(mins.value);
    if (!Number.isInteger(v) || v < 1 || v > 600) return toast({ kind: "err", title: "Use a whole number of minutes, 1 to 600." });
    const ok = await act("edit_focus", { ...key(e), newMinutes: v, newLabel: label.value.trim() || null });
    if (ok) {
      editLine = null;
      render();
      toast({ kind: "ok", title: "Session updated" });
    }
  };
  const onkeydown = (ev: KeyboardEvent): void => {
    if (ev.key === "Enter") void save();
    else if (ev.key === "Escape") cancel();
  };
  mins.onkeydown = label.onkeydown = onkeydown;
  queueMicrotask(() => mins.focus());
  return h("div", { class: "sess", style: "flex-wrap:wrap" }, mins, h("span", { class: "faint" }, "min"), label,
    h("button", { class: "btn accent sm", onclick: () => void save() }, "Save"),
    h("button", { class: "btn ghost sm", onclick: cancel }, "Cancel"));
}

function row(s: TodayScreen, e: FocusEntry): HTMLElement {
  if (editLine === e.line_index) return editRow(e);
  const writable = !s.read_only;
  const asking = delLine === e.line_index;
  const from = e.start ? startMs(s.today.date, e.start) : null;
  return h("div", { class: "sess", "data-flip": `sess:${e.line_index}`, style: asking ? "flex-wrap:wrap" : "" },
    // An end past midnight reads as the next morning's time, never earlier than the start.
    from !== null && [h("span", { class: "t" }, fmtClock.format(from)), h("span", { class: "to" }, "to"), h("span", { class: "t" }, fmtClock.format(from + e.minutes * 60000))],
    h("span", { class: "lbl" }, e.label ?? ""),
    h("div", { class: "tools" },
      h("button", { class: "btn icon", "aria-label": "Edit session", disabled: !writable, onclick: () => { editLine = e.line_index; delLine = null; render(); } }, ic("edit", 14)),
      h("button", { class: "btn icon", "aria-label": "Delete session", disabled: !writable, onclick: () => { delLine = e.line_index; editLine = null; render(); } }, ic("trash", 14))),
    h("span", { class: "tag accent dur" }, hm(e.minutes)),
    asking && h("div", { class: "confirm", role: "alert", style: "flex-basis:100%" },
      h("span", { style: "flex:1" }, "Delete this session?"),
      h("button", {
        class: "btn sm yes",
        onclick: async () => {
          const ok = await act("delete_focus", key(e));
          delLine = null;
          if (ok) toast({ kind: "ok", title: "Session deleted", body: hm(e.minutes) });
          render();
        },
      }, "Delete"),
      h("button", { class: "btn sm", onclick: () => { delLine = null; render(); } }, "Keep")));
}

export function sessionsTile(s: TodayScreen): HTMLElement {
  const log = [...s.today.focus_log];
  // Sessions without a start sort by their place in the file, which is the order they were logged.
  log.sort((a, b) => (ui.sessSort === "latest" ? (b.start ?? "").localeCompare(a.start ?? "") || b.line_index - a.line_index : b.minutes - a.minutes || b.line_index - a.line_index));
  return h("section", { class: "tile col-sessions", "aria-label": "Today's sessions" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Today's sessions"),
      h("div", { class: "seg" }, ([["latest", "Latest"], ["longest", "Longest"]] as const).map(([v, l]) =>
        h("button", { "aria-pressed": String(ui.sessSort === v), onclick: () => { ui.sessSort = v; saveUi(); swapRender(".sess-list"); } }, l)))),
    h("div", { class: "sess-list", "data-fit": "1" }, log.length ? log.map((e) => row(s, e)) : h("p", { class: "faint" }, "No sessions yet today.")),
    h("p", { class: "faint sess-note", style: "font-size:11.5px;margin-top:10px" }, "Only today's sessions can be changed; past days stay as they were."));
}
