// Today's habits with their week, the edit list (order, archive, restore, delete), the month view and the habit dialog.
import { act, invoke, once, render, view } from "../app.js";
import { checkSvg, h, ic, type Child } from "../ui/dom.js";
import { layoutSegs, motion, requestPulse } from "../ui/motion.js";
import { addDays, iso, parseIso } from "../ui/fmt.js";
import { openPanel } from "../shelf.js";
import { dayHabits, redrawn } from "./history.js";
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
/** The folded finished habits are shown. */
let showDone = false;
let archivedOpen = false;
/** From this many habits on, rows tighten and finished ones fold away. */
const MANY = 10;

async function loadList(): Promise<void> {
  try {
    list = await invoke<HabitItem[]>("habits");
  } catch (e) {
    toast({ kind: "err", title: String(e) });
    mode = "today";
  }
}
/** Edit mode has its own list: read it again when the screen is refreshed from the files. */
export const refreshList = async (): Promise<void> => { if (mode === "all") await loadList(); };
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
    // A finished habit may fold away under the keyboard: go on to the next open one.
    if (ok && done && document.activeElement === document.body) document.querySelector<HTMLElement>(".col-habits .habit:not(.done) input, .fold-done")?.focus({ preventScroll: true });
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

// ---------- boxes ----------
type Box = "done" | "missed" | "off" | "ahead";
function box(s: TodayScreen, slug: string, day: Date): HTMLElement {
  const k = iso(day);
  const e = k > s.today.date ? null : dayHabits(s, k)?.find((x) => x.slug === slug);
  const kind: Box = k > s.today.date ? "ahead" : !e ? "off" : e.done ? "done" : "missed";
  return h("i", { class: `box ${kind} ${k === s.today.date ? "today" : ""}` });
}
function week(s: TodayScreen, hb: { slug: string; name: string }): HTMLElement {
  const now = parseIso(s.today.date);
  const first = addDays(now, -((now.getDay() - (s.prefs.week_start === "mon" ? 1 : 0) + 7) % 7));
  const boxes = Array.from({ length: 7 }, (_, i) => box(s, hb.slug, addDays(first, i)));
  return redrawn(h("span", { class: "boxes", role: "img", "aria-label": `${hb.name} this week: ${boxes.filter((b) => b.classList.contains("done")).length} done` }, boxes), () => week(s, hb));
}

const tick = (s: TodayScreen, hb: HabitToday): HTMLElement => h("span", { class: "check round" },
  h("input", { type: "checkbox", checked: hb.done, disabled: s.read_only, "aria-label": hb.name, onchange: (e) => setHabit(s, hb, e.target.checked) }),
  h("i", { html: checkSvg }));

function row(s: TodayScreen, hb: HabitToday, many: boolean): HTMLElement {
  const sub = [!many && hb.time, hb.nudge && !hb.done && "Don't miss twice"].filter(Boolean).join(", ");
  const about = [hb.minimum && `Counts from: ${hb.minimum}`, hb.identity].filter(Boolean).join("\n");
  const name = [h("span", { class: "name" }, hb.name), sub && h("small", { class: hb.nudge && !hb.done ? "nudge" : "" }, sub)];
  return h("li", { class: `habit ${hb.done ? "done" : ""}`, "data-flip": "h:" + hb.slug }, tick(s, hb),
    s.read_only ? h("span", { class: "habit-name", title: about }, name) : h("button", { class: "habit-name", type: "button", title: about || "Edit this habit", "aria-label": `Edit ${hb.name}`, onclick: () => void editHabit(hb.slug) }, name),
    week(s, hb));
}

function todayRows(s: TodayScreen): Child[] {
  const habits = s.today.habits;
  if (!habits.length) {
    return [h("p", { class: "muted" }, "Nothing scheduled today. ", !s.read_only && h("button", { class: "btn sm", type: "button", onclick: () => openHabitDialog(null) }, "Add a habit"))];
  }
  const many = habits.length >= MANY;
  const done = habits.filter((x) => x.done);
  const folds = many && s.prefs.shelf.fold && done.length > 0;
  const open = folds ? habits.filter((x) => !x.done) : habits;
  return [
    h("ul", { class: "habit-list", "data-keep": "habits" },
      open.map((hb) => row(s, hb, many)),
      folds && !open.length && h("li", { class: "muted" }, "All done for today."),
      folds && showDone && done.map((hb) => row(s, hb, many))),
    folds && h("button", { class: "fold-done", type: "button", "aria-expanded": String(showDone), onclick: () => {
      showDone = !showDone;
      render();
      const el = document.querySelector<HTMLElement>(".fold-done");
      el?.focus({ preventScroll: true });
      if (showDone) document.querySelector(".habit-list .habit.done")?.scrollIntoView({ block: "center", behavior: motion() === "off" ? "auto" : "smooth" });
    } }, ic(showDone ? "up" : "chev", 14), `${showDone ? "Hide" : "Show"} ${done.length} done`),
  ];
}

/** Every active habit in the user's order: the saved order first, then today's order, then the rest. */
function ordered(s: TodayScreen): HabitItem[] {
  const at = (slug: string, order: string[]): number => (order.includes(slug) ? order.indexOf(slug) : Infinity);
  const todays = s.today.habits.map((x) => x.slug);
  const by = (a: number, b: number): number => (a === b ? 0 : a - b); // Infinity - Infinity is NaN
  return list.filter((x) => !x.archived).sort((a, b) => by(at(a.slug, s.prefs.habit_order), at(b.slug, s.prefs.habit_order)) || by(at(a.slug, todays), at(b.slug, todays)));
}

function editRows(s: TodayScreen): Child[] {
  const act2 = async (cmd: string, slug: string): Promise<boolean> => {
    const ok = await act(cmd, { slug });
    await loadList();
    render();
    return ok;
  };
  const active = ordered(s);
  const archived = list.filter((x) => x.archived);
  const move = (i: number, by: number): void => {
    const slugs = active.map((x) => x.slug);
    const [slug] = slugs.splice(i, 1);
    if (slug) slugs.splice(i + by, 0, slug);
    void act("set_preference", { key: "habit_order", value: slugs }).then(() => {
      // At either end the button used is switched off: go on with the one beside it.
      if (slug && document.activeElement === document.body) focusRow(slug);
    });
  };
  const focusRow = (slug: string | undefined): void => document.querySelector<HTMLElement>(`${slug ? `[data-flip="h:${CSS.escape(slug)}"]` : ".habit.editing"} .habit-tools button:not(:disabled)`)?.focus({ preventScroll: true });
  const days = (hb: HabitItem): string => (hb.days ? hb.days.map((d) => d[0]?.toUpperCase() + d.slice(1)).join(", ") : "Every day") + (hb.time ? ` at ${hb.time}` : "");
  return [
    h("ul", { class: "habit-list", "data-keep": "habits" },
      active.map((hb, i) => h("li", { class: "habit editing", "data-flip": "h:" + hb.slug },
        h("button", { class: "habit-name", type: "button", "aria-label": `Edit ${hb.name}`, onclick: () => void editHabit(hb.slug) }, h("span", { class: "name" }, hb.name), h("small", {}, days(hb))),
        h("span", { class: "habit-tools" },
          h("button", { class: "btn icon", type: "button", "aria-label": `Move ${hb.name} up`, title: "Move up", disabled: i === 0, onclick: () => move(i, -1) }, ic("up", 14)),
          h("button", { class: "btn icon", type: "button", "aria-label": `Move ${hb.name} down`, title: "Move down", disabled: i === active.length - 1, onclick: () => move(i, 1) }, ic("chev", 14)),
          h("button", { class: "btn icon", type: "button", "aria-label": `Archive ${hb.name}`, title: "Archive. Its history stays.", onclick: () => void act2("archive_habit", hb.slug).then((ok) => { if (ok) focusRow((active[i + 1] ?? active[i - 1])?.slug); return ok && toast({ kind: "ok", title: `Archived ${hb.name}`, body: "Its history stays in your folder.", undo: () => void act2("restore_habit", hb.slug) }); }) }, ic("trash", 14))))),
      !active.length && h("li", { class: "muted" }, "No habits yet."),
      archived.length > 0 && h("li", { class: "habit-archived" }, h("details", { class: "fold", open: archivedOpen, ontoggle: (e: Event) => { archivedOpen = (e.currentTarget as HTMLDetailsElement).open; } },
        h("summary", {}, h("span", { class: "pm" }), "Archived", h("span", { class: "count" }, String(archived.length))),
        h("div", { class: "fold-body" }, archived.map((hb) => h("div", { class: "habit editing" },
          h("span", { class: "habit-name" }, h("span", { class: "name" }, hb.name), h("small", {}, days(hb))),
          h("span", { class: "habit-tools" },
            h("button", { class: "btn sm", type: "button", onclick: () => void act2("restore_habit", hb.slug) }, "Restore"),
            h("button", { class: "btn icon", type: "button", "aria-label": `Delete ${hb.name}`, title: "Delete", onclick: (e: Event) => askAt(e.currentTarget as HTMLElement, {
              title: `Delete ${hb.name}?`,
              detail: `Removes habits/${hb.slug}.md. This can't be undone.`,
              confirm: "Delete",
              danger: true,
              onConfirm: () => void act2("delete_habit", hb.slug),
            }) }, ic("trash", 14))))))))),
  ];
}

export function habitsTile(s: TodayScreen): HTMLElement {
  const editing = mode === "all" && !s.read_only;
  const habits = s.today.habits;
  const done = habits.filter((x) => x.done).length;
  return h("section", { class: `col-habits ${habits.length >= MANY ? "many" : ""}`, "aria-label": "Habits" },
    h("header", {},
      h("h2", {}, h("button", { type: "button", "data-opens": "habits", title: "See the whole month", onclick: () => openPanel("habits") }, "Habits")),
      h("span", { class: "track", "aria-hidden": "true" }, h("i", { style: `width:${habits.length ? (done / habits.length) * 100 : 0}%` })),
      h("small", {}, `${done} of ${habits.length}`),
      !s.read_only && h("button", { class: "btn ghost sm", type: "button", "aria-pressed": String(editing), onclick: () => {
        if (!editing) return void openAll();
        mode = "today";
        render();
      } }, editing ? "Done" : "Edit"),
      !s.read_only && h("button", { class: "btn icon round", type: "button", "aria-label": "New habit", title: "New habit", onclick: () => openHabitDialog(null) }, ic("plus", 14))),
    editing ? editRows(s) : todayRows(s));
}

/** Today's habits with every day of this month: the Habits panel. */
export function habitsMonth(s: TodayScreen): HTMLElement {
  const now = parseIso(s.today.date);
  const first = new Date(now.getFullYear(), now.getMonth(), 1);
  const length = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
  const lead = (first.getDay() - (s.prefs.week_start === "mon" ? 1 : 0) + 7) % 7;
  const month = (hb: HabitToday): HTMLElement => {
    const boxes = Array.from({ length }, (_, i) => box(s, hb.slug, addDays(first, i)));
    const kept = boxes.filter((b) => b.classList.contains("done")).length;
    const of = kept + boxes.filter((b) => b.classList.contains("missed")).length;
    return redrawn(h("div", { class: "month-boxes" }, h("div", { class: "boxes", "aria-hidden": "true" }, Array.from({ length: lead }, () => h("i")), boxes), h("small", {}, `${kept} of ${of} days`)), () => month(hb));
  };
  return h("div", { class: "habit-months" }, s.today.habits.length ? s.today.habits.map((hb) => h("div", { class: `habit-month ${hb.done ? "done" : ""}` },
    h("div", { class: "habit" }, tick(s, hb), h("button", { class: "habit-name", type: "button", disabled: s.read_only, "aria-label": `Edit ${hb.name}`, onclick: () => void editHabit(hb.slug) }, h("span", { class: "name" }, hb.name))),
    month(hb),
    hb.minimum && h("small", {}, `Counts from: ${hb.minimum}`),
    hb.identity && h("small", {}, hb.identity))) : h("p", { class: "muted" }, "Nothing scheduled today."));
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
      field("Who you're becoming (optional)", who, "Shown in the month view and when you point at the habit."),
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
