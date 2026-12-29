// Today's habits with their week, the edit list (order, archive, restore, delete), the month view and the habit dialog.
import { act, invoke, once, render, today, view } from "../app.js";
import { checkSvg, h, ic, type Child } from "../ui/dom.js";
import { flipFrom, flipOnly, layoutSegs, motion, requestPulse } from "../ui/motion.js";
import type { Where } from "../ui/drag.js";
import { addDays, fmtAmt, fmtDue, iso, parseIso } from "../ui/fmt.js";
import { isPopOpen, listbox, type ListOption } from "../ui/pop.js";
import { openPanel } from "../shelf.js";
import { dayHabits, redrawn } from "./history.js";
import { askAt } from "../ui/confirm.js";
import { dropToast, toast } from "../ui/toast.js";
import type { GoalForm, HabitGoal, HabitItem, HabitTicked, HabitToday, TodayScreen } from "../types.js";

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

async function loadList(): Promise<boolean> {
  try {
    list = await invoke<HabitItem[]>("habits");
    return true;
  } catch (e) {
    toast({ kind: "err", title: String(e) });
    mode = "today";
    return false;
  }
}
/** Edit mode has its own list: read it again when the screen is refreshed from the files. */
export const refreshList = async (): Promise<void> => { if (mode === "all") await loadList(); };
const saveOrder = (slugs: string[]): Promise<boolean> => act("set_preference", { key: "habit_order", value: slugs });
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

/** A habit reached its target and Rust ticked it. */
export function onHabitTicked(t: HabitTicked): void {
  requestPulse("h:" + t.slug);
  const here = t.date === today()?.today.date;
  toast({ key: "habit:" + t.slug, kind: "ok", title: `${t.name} done`,
    body: here ? "You reached its target." : `You reached its target on ${fmtDue.format(parseIso(t.date))}.`,
    undo: here ? () => void act("set_habit", { date: t.date, name: t.name, done: false }) : undefined });
}

const progress = (g: HabitGoal): string => {
  const unit = g.minutes ? "min" : g.unit;
  return `${fmtAmt(g.count)} of ${fmtAmt(g.target)}${unit ? " " + unit : ""}`;
};

/** Take from or add to a habit's progress. */
function goalButtons(s: TodayScreen, hb: HabitToday, g: HabitGoal): HTMLElement {
  const amt = `${fmtAmt(g.step)}${g.minutes ? " min" : g.unit ? " " + g.unit : ""}`;
  const bump = (delta: number, icon: "minus" | "plus"): HTMLElement => {
    const label = delta < 0 ? `Take ${amt} from ${hb.name}` : `Add ${amt} to ${hb.name}`;
    return h("button", { class: "btn icon round", type: "button", "data-focus": "hb:" + hb.slug, disabled: delta < 0 && g.count === 0, "aria-label": label, title: label,
      onclick: () => void act("habit_bump", { date: s.today.date, slug: hb.slug, delta }) }, ic(icon, 12));
  };
  return h("span", { class: "goal-btns" }, bump(-g.step, "minus"), bump(g.step, "plus"));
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
  const goal = s.read_only ? null : hb.goal;
  const nudge = hb.nudge && !hb.done && "Don't miss twice";
  // Progress and the nudge do not fit on one line: the nudge moves to the tooltip.
  const sub = [!many && hb.time, hb.goal ? progress(hb.goal) : nudge].filter(Boolean).join(", ");
  const about = [hb.goal && nudge, hb.minimum && `Counts from: ${hb.minimum}`, hb.identity].filter(Boolean).join("\n");
  const name = [h("span", { class: "name" }, hb.name), sub && h("small", { class: hb.nudge && !hb.done ? "nudge" : "" }, sub)];
  return h("li", { class: `habit ${hb.done ? "done" : ""} ${goal ? "goal" : ""}`, "data-flip": "h:" + hb.slug, "data-drag": s.read_only ? null : "habit", "data-id": hb.slug }, tick(s, hb),
    s.read_only ? h("span", { class: "habit-name", title: about }, name) : h("button", { class: "habit-name", type: "button", title: about || "Edit this habit", "aria-label": `Edit ${hb.name}`, onclick: () => void editHabit(hb.slug) }, name),
    goal && goalButtons(s, hb, goal),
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
    h("ul", { class: "habit-list dnd-list", "data-kind": "habit", "data-keep": "habits" },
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

/** A drop in today's or the edit list: `from` goes right before or after `to`. */
export async function reorderHabit(from: string, to: string, where: Where, at: DOMRect): Promise<void> {
  const put = (order: string[]): string[] => {
    const next = order.filter((x) => x !== from);
    next.splice(next.indexOf(to) + (where === "after" ? 1 : 0), 0, from);
    return next;
  };
  const shown = [...document.querySelectorAll<HTMLElement>('.col-habits [data-drag="habit"]')].map((n) => n.dataset.id ?? "");
  if (put(shown).every((x, i) => x === shown[i])) return;
  const s = today();
  if (!s || !(await loadList())) return;
  // Every active habit, so the ones not due today keep their place.
  const full = ordered(s).map((x) => x.slug);
  if (!full.includes(from) || !full.includes(to)) return;
  flipFrom.set("h:" + from, at);
  flipOnly.add("h:" + from);
  await saveOrder(put(full));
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
    void saveOrder(slugs).then(() => {
      // At either end the button used is switched off: go on with the one beside it.
      if (slug && document.activeElement === document.body) focusRow(slug);
    });
  };
  const focusRow = (slug: string | undefined): void => document.querySelector<HTMLElement>(`${slug ? `[data-flip="h:${CSS.escape(slug)}"]` : ".habit.editing"} .habit-tools button:not(:disabled)`)?.focus({ preventScroll: true });
  const days = (hb: HabitItem): string => (hb.days ? hb.days.map((d) => d[0]?.toUpperCase() + d.slice(1)).join(", ") : "Every day") + (hb.time ? ` at ${hb.time}` : "");
  return [
    h("ul", { class: "habit-list dnd-list", "data-kind": "habit", "data-keep": "habits" },
      active.map((hb, i) => h("li", { class: "habit editing", "data-flip": "h:" + hb.slug, "data-drag": "habit", "data-id": hb.slug },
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
    hb.goal && h("small", {}, progress(hb.goal)),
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
  const cue = h("input", { class: "input", placeholder: "After what? e.g., After waking up", value: habit?.cue ?? "" });
  const time = h("input", { class: "input", type: "time", style: "width:9rem", value: habit?.time ?? "" });
  const dayBox = h("div", { class: "daypick", hidden: every }, DAYS.map((d) => h("button", {
    type: "button", "aria-pressed": String(days.has(d)),
    onclick: (e) => {
      if (days.has(d)) days.delete(d);
      else days.add(d);
      e.currentTarget.setAttribute("aria-pressed", String(days.has(d)));
    },
  }, d.slice(0, 2).toUpperCase())));
  const counters = today()?.today.counters ?? [];
  const buckets = today()?.today.buckets.filter((b) => b !== "") ?? [];
  let kind: "none" | "count" | "time" = habit?.target == null ? "none" : habit.bucket ? "time" : "count";
  let counter = habit?.counter ?? "";
  // shortcut: matches by name only, so a goal naming a counter by an alias shows "(missing)" though it works.
  const known = counters.find((c) => c.name.toLowerCase() === counter.trim().toLowerCase());
  if (known) counter = known.name;
  let bucket = habit?.bucket ?? "Tasks";
  const amount = h("input", { class: "input", inputmode: "decimal", placeholder: "e.g., 3", value: kind === "count" ? habit?.target ?? "" : "" });
  const unit = h("input", { class: "input", placeholder: "e.g., problems", value: habit?.unit ?? "" });
  const minutes = h("input", { class: "input", inputmode: "numeric", placeholder: "e.g., 30", value: kind === "time" ? habit?.target ?? "" : "" });
  const pick = (label: string, options: ListOption[], value: string, onPick: (v: string) => void, hint?: string): HTMLElement => {
    const trigger = listbox(options, { label, value, onChange: (v) => {
      onPick(v);
      const next = pick(label, options, v, onPick, hint);
      trigger.parentElement?.replaceWith(next);
      next.querySelector("button")?.focus();
    } });
    return h("div", { class: "field" }, h("span", {}, label), trigger, hint && h("small", {}, hint));
  };
  const unitField = field("Unit (optional)", unit);
  unitField.hidden = !!counter;
  const counterOptions: ListOption[] = [{ value: "", label: "None" }, ...counters.map((c) => ({ value: c.name, label: c.name }))];
  if (counter && !known) counterOptions.push({ value: counter, label: `${counter} (missing)` });
  const bucketOptions: ListOption[] = [{ value: "Tasks", label: "Tasks" }, ...buckets.map((b) => ({ value: b, label: b.split("/").pop() ?? b, depth: b.split("/").length }))];
  if (bucket !== "Tasks" && !buckets.includes(bucket)) bucketOptions.push({ value: bucket, label: `${bucket} (missing)` });
  const countBox = h("div", { hidden: kind !== "count" },
    h("div", { style: "display:grid;grid-template-columns:1fr 1fr;gap:12px" }, field("Amount", amount), unitField),
    counterOptions.length > 1 && pick("Follow a counter", counterOptions, counter, (v) => { counter = v; unitField.hidden = !!v; }));
  const timeBox = h("div", { hidden: kind !== "time" }, field("Minutes", minutes),
    pick("Bucket", bucketOptions, bucket, (v) => { bucket = v; }, "Focus sessions on this bucket count towards it."));
  const target = h("div", { class: "field" }, h("span", {}, "Target (optional)"),
    h("div", { class: "seg", role: "group", "aria-label": "Target", style: "align-self:flex-start" }, ([["none", "None"], ["count", "Count"], ["time", "Time"]] as const).map(([v, l]) => h("button", {
      type: "button", "aria-pressed": String(v === kind),
      onclick: (e) => {
        kind = v;
        err.hidden = true;
        countBox.hidden = v !== "count";
        timeBox.hidden = v !== "time";
        e.currentTarget.parentNode.querySelectorAll("button").forEach((b: HTMLButtonElement) => b.setAttribute("aria-pressed", String(b === e.currentTarget)));
        layoutSegs();
      },
    }, l))),
    countBox, timeBox);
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
    const goal: GoalForm = { target: null, unit: null, counter: null, bucket: null };
    if (kind !== "none") {
      const box = kind === "time" ? minutes : amount;
      const v = box.value.trim();
      const n = Number(v);
      const wrong = !/^\d+(\.\d+)?$/.test(v) || n < 0.0005 ? "Use a number above 0."
        : kind === "time" && (!Number.isInteger(n) || n > 1440) ? "Use whole minutes, at most 1440." : "";
      if (wrong) {
        err.textContent = wrong;
        err.hidden = false;
        box.focus();
        return;
      }
      goal.target = v;
      if (kind === "time") goal.bucket = bucket;
      else if (counter) goal.counter = counter;
      else goal.unit = unit.value.trim() || null;
    }
    void once("save_habit", async () => {
      const ok = await act("save_habit", {
        slug: habit?.slug ?? null,
        name: name.value,
        identity: who.value.trim() || null,
        minimum: min.value.trim() || null,
        cue: cue.value.trim() || null,
        time: time.value || null,
        days: every ? null : DAYS.filter((d) => days.has(d)),
        goal,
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
      if (e.key === "Enter" && e.target instanceof HTMLInputElement && !e.defaultPrevented && !isPopOpen()) save();
    } },
      h("div", { style: "display:flex;justify-content:space-between;align-items:center" },
        h("h2", { style: "font-size:18px" }, title),
        h("button", { class: "btn icon", "aria-label": "Close", onclick: close }, ic("x"))),
      !habit && h("div", { class: "field" }, h("span", {}, "Start from"),
        h("div", { class: "tpl-chips" }, TEMPLATES.map((t) => h("button", { type: "button", onclick: () => fill(t) }, t.name)))),
      field("Habit", name),
      field("Smallest version that still counts", min),
      target,
      field("Who you're becoming (optional)", who, "Shown in the month view and when you point at the habit."),
      h("div", { style: "display:grid;grid-template-columns:1fr auto;gap:12px" }, field("Cue (optional)", cue, "Kept as a note in the habit's file."), field("Time of day", time)),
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
