// Today's habits, the "All habits" view (edit, archive, restore, delete) and the habit dialog.
import { act, invoke, once, render, view } from "../app.js";
import { checkSvg, h, ic, type Child } from "../ui/dom.js";
import { layoutSegs, requestPulse } from "../ui/motion.js";
import { askAt } from "../ui/confirm.js";
import { dropToast, toast } from "../ui/toast.js";
import type { HabitItem, HabitToday, TodayScreen } from "../types.js";

export const TEMPLATES: { name: string; cue: string; minimum: string; identity: string }[] = [
  { name: "Drink water", cue: "After waking up", minimum: "One glass", identity: "Someone who looks after their body" },
  { name: "Read", cue: "After dinner", minimum: "One page", identity: "Someone who reads every day" },
  { name: "Walk", cue: "After lunch", minimum: "To the end of the street", identity: "Someone who moves every day" },
  { name: "Journal", cue: "Before bed", minimum: "One sentence", identity: "Someone who reflects" },
  { name: "Stretch", cue: "After I sit down to work", minimum: "Thirty seconds", identity: "Someone who looks after their back" },
  { name: "Meditate", cue: "After brushing my teeth", minimum: "One minute", identity: "Someone who stays calm" },
];
const DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] as const;

let mode: "today" | "all" = "today";
let list: HabitItem[] = [];

async function loadList(): Promise<void> {
  try {
    list = await invoke<HabitItem[]>("habits");
  } catch (e) {
    toast({ kind: "err", title: String(e) });
    mode = "today";
  }
}
async function openAll(): Promise<void> {
  mode = "all";
  await loadList();
  render();
}

function setHabit(s: TodayScreen, hb: HabitToday, done: boolean): void {
  requestPulse("h:" + hb.slug);
  const args = (v: boolean) => ({ date: s.today.date, name: hb.name, done: v });
  const key = "habit:" + hb.slug;
  void act("set_habit", args(done)).then((ok) => {
    if (ok && !done) dropToast(key);
    if (ok && done) {
      toast({ key, kind: "ok", title: `${hb.name} done`, body: hb.minimum ? `The minimum counts: ${hb.minimum.toLowerCase()}.` : "", undo: () => void act("set_habit", args(false)) });
    }
  });
}

async function editHabit(slug: string): Promise<void> {
  await loadList();
  const item = list.find((x) => x.slug === slug);
  if (item) openHabitDialog(item);
}

function todayRows(s: TodayScreen): HTMLElement {
  const writable = !s.read_only;
  // Timed habits first, by time; the rest keep file order.
  const rows = [...s.today.habits].sort((a, b) => (a.time ? 0 : 1) - (b.time ? 0 : 1) || (a.time ?? "").localeCompare(b.time ?? ""));
  if (!rows.length) {
    return h("p", { class: "muted" }, "Nothing scheduled today. ", writable && h("button", { class: "btn ghost sm", onclick: () => openHabitDialog(null) }, "Add a habit"));
  }
  const timed = rows.some((hb) => hb.time);
  return h("ul", { class: "list", "data-fit": "1" }, rows.map((hb) => h("li", { class: `row ${hb.done ? "done" : ""}`, "data-flip": "h:" + hb.slug },
    timed && h("span", { class: "time" }, hb.time ?? "any time"),
    h("span", { class: "check round" },
      h("input", { type: "checkbox", checked: hb.done, disabled: !writable, "aria-label": hb.name, onchange: (e) => setHabit(s, hb, e.target.checked) }),
      h("i", { html: checkSvg })),
    h("div", { class: "body" },
      writable ? h("button", { class: "name name-btn", title: "Edit this habit", onclick: () => void editHabit(hb.slug) }, hb.name) : h("span", { class: "name" }, hb.name),
      h("span", { class: "sub" }, hb.minimum && `Min: ${hb.minimum}`, hb.nudge && !hb.done && h("span", { class: "tag warn" }, "Don't miss twice")),
      hb.identity && h("span", { class: "why" }, hb.identity)))));
}

function allRows(writable: boolean): Child[] {
  const row = (hb: HabitItem) => h("li", { class: "row" },
    h("div", { class: "body" },
      h("span", { class: "name" }, hb.name),
      h("span", { class: "sub" }, (hb.days ? hb.days.join(", ") : "Every day") + (hb.time ? ` · ${hb.time}` : "")),
      ),
    h("div", { class: "habit-actions" },
      writable && !hb.archived && h("button", { class: "btn sm", onclick: () => openHabitDialog(hb) }, "Edit"),
      writable && hb.archived && h("button", { class: "btn sm", onclick: async () => { await act("restore_habit", { slug: hb.slug }); await loadList(); render(); } }, "Restore"),
      writable && hb.archived && h("button", {
        class: "btn sm danger",
        onclick: (e: Event) => askAt(e.currentTarget as HTMLElement, {
          title: `Delete ${hb.name}?`,
          detail: `Removes habits/${hb.slug}.md. This can't be undone.`,
          confirm: "Delete",
          danger: true,
          onConfirm: async () => {
            await act("delete_habit", { slug: hb.slug });
            await loadList();
            render();
          },
        }),
      }, "Delete…")));
  const active = list.filter((x) => !x.archived);
  const archived = list.filter((x) => x.archived);
  return [
    active.length ? h("ul", { class: "list" }, active.map(row)) : h("p", { class: "muted" }, "No habits yet."),
    archived.length > 0 && h("details", { class: "fold" },
      h("summary", {}, h("span", { class: "pm" }), "Archived", h("span", { class: "count" }, String(archived.length))),
      h("div", { class: "fold-body" }, h("ul", { class: "list" }, archived.map(row)))),
  ];
}

export function habitsTile(s: TodayScreen): HTMLElement {
  const writable = !s.read_only;
  if (mode === "all") {
    return h("section", { class: "tile col-habits", "aria-label": "Habits" },
      h("div", { class: "tile-head" },
        h("span", { class: "tile-title" }, "All habits"),
        h("div", { class: "habit-actions" },
          writable && h("button", { class: "btn ghost sm", onclick: () => openHabitDialog(null) }, ic("plus", 14), "New"),
          h("button", { class: "btn sm", onclick: () => { mode = "today"; render(); } }, "Done"))),
      h("p", { class: "muted", style: "margin-bottom:8px" }, "Small things, done often, by the person you are becoming."),
      ...allRows(writable));
  }
  const habits = s.today.habits;
  const done = habits.filter((x) => x.done).length;
  return h("section", { class: "tile col-habits", "aria-label": "Habits" },
    h("div", { class: "tile-head" },
      h("span", { class: "tile-title" }, "Habits ", h("span", { class: "mono faint" }, `${done}/${habits.length}`)),
      h("div", { class: "habit-actions" },
        writable && h("button", { class: "btn ghost sm", onclick: () => openHabitDialog(null) }, ic("plus", 14), "New"),
        h("button", { class: "btn ghost sm", onclick: () => void openAll() }, "All habits"))),
    todayRows(s));
}

/** The new-habit / edit-habit dialog. Built once and kept in `view.dialog`, so re-renders don't wipe typing. */
export function openHabitDialog(habit: HabitItem | null): void {
  const days = new Set<string>(habit?.days ?? []);
  let every = !habit?.days;
  const field = (label: string, input: HTMLElement, hint?: string) => h("label", { class: "field" }, h("span", {}, label), input, hint && h("small", {}, hint));
  const name = h("input", { class: "input", placeholder: "e.g., Drink water", value: habit?.name ?? "", "aria-label": "Habit" });
  const min = h("input", { class: "input", placeholder: "e.g., One glass", value: habit?.minimum ?? "" });
  const who = h("input", { class: "input", placeholder: "e.g., Someone who looks after their body", value: habit?.identity ?? "" });
  const cue = h("input", { class: "input", placeholder: "After what? e.g., After waking up" });
  const time = h("input", { class: "input", type: "time", style: "width:9rem", value: habit?.time ?? "" });
  const dayBox = h("div", { class: "daypick", hidden: every }, DAYS.map((d) => h("button", {
    type: "button", "aria-pressed": String(days.has(d)),
    onclick: (e) => {
      if (days.has(d)) days.delete(d);
      else days.add(d);
      e.currentTarget.setAttribute("aria-pressed", String(days.has(d)));
    },
  }, d.slice(0, 2).toUpperCase())));
  const err = h("p", { style: "color:var(--bad);font-size:12.5px;margin-top:10px", role: "alert", hidden: true });
  name.oninput = (): void => { err.hidden = true; };
  const close = (): void => {
    view.dialog = null;
    render();
  };
  const save = (): void => {
    if (!name.value.trim()) {
      err.textContent = "A habit needs a name.";
      err.hidden = false;
      name.focus();
      return;
    }
    if (!every && days.size === 0) {
      err.textContent = "Pick at least one day, or choose Every day.";
      err.hidden = false;
      return;
    }
    void once("save_habit", async () => {
      const ok = await act("save_habit", {
        slug: habit?.slug ?? null,
        name: name.value,
        identity: who.value.trim() || null,
        minimum: min.value.trim() || null,
        cue: habit ? null : cue.value.trim() || null,
        time: time.value || null,
        days: every ? null : DAYS.filter((d) => days.has(d)),
      });
      if (!ok) return;
      view.dialog = null;
      if (mode === "all") await loadList();
      render();
    });
  };
  const archive = (): void => {
    if (!habit) return;
    void once("archive_habit", async () => {
      if (!(await act("archive_habit", { slug: habit.slug }))) return;
      view.dialog = null;
      if (mode === "all") await loadList();
      render();
    });
  };
  const fill = (t: (typeof TEMPLATES)[number]): void => {
    name.value = t.name;
    cue.value = t.cue;
    min.value = t.minimum;
    who.value = t.identity;
  };
  const title = habit ? `Edit ${habit.name}` : "New habit";
  view.dialog = [
    h("div", { class: "scrim", onclick: close }),
    h("div", { class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": title, onkeydown: (e) => {
      if (e.key === "Escape") close();
      if (e.key === "Enter" && e.target instanceof HTMLInputElement) save();
    } },
      h("div", { style: "display:flex;justify-content:space-between;align-items:center" },
        h("h2", { style: "font-size:18px" }, title),
        h("button", { class: "btn icon", "aria-label": "Close", onclick: close }, ic("x"))),
      !habit && h("div", { class: "field" }, h("span", {}, "Start from"),
        h("div", { class: "tpl-chips" }, TEMPLATES.map((t) => h("button", { type: "button", onclick: () => fill(t) }, t.name)))),
      field("Habit", name),
      field("Smallest version that still counts", min),
      field("Who you're becoming (optional)", who, "Shown under the habit on Today as a reminder of why."),
      !habit
        ? h("div", { style: "display:grid;grid-template-columns:1fr auto;gap:12px" }, field("Cue (optional)", cue, "Kept as a note in the habit's file."), field("Time of day", time))
        : field("Time of day", time),
      h("div", { class: "field" }, h("span", {}, "How often"),
        h("div", { class: "seg", style: "align-self:flex-start" }, ([["every", "Every day"], ["some", "Some days"]] as const).map(([v, l]) => h("button", {
          type: "button", "aria-pressed": String((v === "every") === every),
          onclick: (e) => {
            every = v === "every";
            dayBox.hidden = every;
            e.currentTarget.parentNode.querySelectorAll("button").forEach((b: HTMLButtonElement) => b.setAttribute("aria-pressed", String(b === e.currentTarget)));
            layoutSegs();
          },
        }, l))),
        dayBox),
      err,
      h("div", { style: "display:flex;gap:8px;justify-content:flex-end;margin-top:20px" },
        habit && h("button", { class: "btn ghost danger", style: "margin-right:auto", onclick: archive }, "Archive"),
        h("button", { class: "btn ghost", onclick: close }, "Cancel"),
        h("button", { class: "btn accent", onclick: save }, "Save habit"))),
  ];
  render();
  queueMicrotask(() => name.focus());
}
