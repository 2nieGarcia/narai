// First run (eight steps) and the missing-folder screen.
import { act, invoke, render, show } from "./app.js";
import { h } from "./ui/dom.js";
import { toast } from "./ui/toast.js";
import { ACCENTS } from "./settings.js";
import type { Child } from "./ui/dom.js";
import type { HabitItem, Screen } from "./types.js";
import { TEMPLATES } from "./tiles/habits.js";

type Step = "intro" | "folder" | "look" | "day" | "focus" | "reach" | "habits" | "ready";
const STEPS: { id: Step; label: string }[] = [
  { id: "intro", label: "Hello" },
  { id: "folder", label: "Folder" },
  { id: "look", label: "Look" },
  { id: "day", label: "Your day" },
  { id: "focus", label: "Focus guard" },
  { id: "reach", label: "Within reach" },
  { id: "habits", label: "First habits" },
  { id: "ready", label: "Ready" },
];
const DRIFT_APPS = ["youtube", "reddit", "instagram", "tiktok", "netflix", "discord", "steam", "facebook"];

type WelcomeState = {
  step: Step;
  folder: string;
  autostart: boolean;
  picked: Set<string>;
  task: string;
  landed: Screen | null;
  busy: boolean;
};

/** Kept outside the view so a re-render never sends the walk-through back to step one. */
let welcome: WelcomeState | null = null;
export const welcomeActive = (): boolean => welcome !== null;

const stepIndex = (step: Step): number => STEPS.findIndex((x) => x.id === step);
const capitalised = (word: string): string => word.charAt(0).toUpperCase() + word.slice(1);

function go(step: Step): void {
  if (!welcome || welcome.busy) return;
  welcome.step = step;
  render();
  document.querySelector<HTMLElement>(".wel-main h1")?.focus();
}

function back(): void {
  if (!welcome) return;
  const previous = STEPS[stepIndex(welcome.step) - 1];
  if (previous) go(previous.id);
}

function next(): void {
  if (!welcome || welcome.busy) return;
  if (welcome.step === "folder") return void openVault();
  if (welcome.step === "ready") return void finish();
  const following = STEPS[stepIndex(welcome.step) + 1];
  if (following) go(following.id);
}

document.addEventListener("keydown", (e) => {
  const w = welcome;
  if (!w || w.busy || !document.querySelector(".wel")) return;
  if (e.altKey && e.key === "ArrowLeft") {
    if (stepIndex(w.step) > 0) {
      e.preventDefault();
      back();
    }
    return;
  }
  if (e.key !== "Enter") return;
  const target = e.target;
  if (target instanceof Element && target.closest("button, input[type='checkbox']")) return;
  e.preventDefault();
  next();
});

function prefRow(label: string, control: Node): HTMLElement {
  return h("div", { class: "wel-row" }, h("span", {}, label), control);
}

function seg<T extends string | number | boolean>(cur: T, opts: [T, string][], label: string, key: string): HTMLElement {
  return h("div", { class: "seg", role: "group", "aria-label": label }, opts.map(([v, labelText]) =>
    h("button", { "aria-pressed": String(cur === v), "aria-label": `${label}: ${labelText}`, onclick: () => void pref(key, v) }, labelText)));
}

function switchRow(on: boolean, label: string, hint: string, pick: (value: boolean) => void): HTMLElement {
  return h("label", { class: "set wel-set" },
    h("span", { class: "l" }, h("span", {}, label), h("small", {}, hint)),
    h("span", { class: "switch" },
      h("input", { type: "checkbox", checked: on, "aria-label": label, onchange: (e) => pick(e.target.checked) }),
      h("i")));
}

function heading(title: string, lead: string): Child[] {
  return [h("h1", { tabindex: "-1" }, title), h("p", { class: "wel-lead" }, lead)];
}

function introView(): Child[] {
  return [
    ...heading("Welcome to Keel", "Habits, tasks and lock-in focus time on one screen. Two minutes to set up; everything here can change later."),
    h("div", { class: "wel-promises" },
      h("div", { class: "wel-promise" }, h("b", {}, "Your files"), h("span", {}, "Plain Markdown in a folder you pick. Open them in any editor.")),
      h("div", { class: "wel-promise" }, h("b", {}, "No account"), h("span", {}, "Nothing to sign up for. No subscription.")),
      h("div", { class: "wel-promise" }, h("b", {}, "Stays on your PC"), h("span", {}, "No telemetry. No server between your devices."))),
    h("div", { class: "wel-file" },
      "# 2026-12-03\n\n## Habits\n- [x] Read ", h("em", {}, "· one page"),
      "\n- [ ] Walk\n\n## Focus\n- 50m — 09:12 · ", h("em", {}, "Physics")),
  ];
}

function folderView(w: WelcomeState): Child[] {
  const path = h("code", {}, w.folder);
  return [
    ...heading("Where should Keel keep your files?", "Pick a folder that syncs, like OneDrive, and your other PCs see the same habits and tasks. This is the only step you can't skip."),
    h("div", { class: "wel-path" }, path, h("button", { class: "btn", disabled: w.busy, onclick: async () => {
      if (w.busy) return;
      const picked = await invoke<string | null>("pick_folder");
      if (picked && !w.busy) path.textContent = w.folder = picked;
    } }, "Choose…")),
    h("p", { class: "wel-note" }, "Already use Keel on another PC? Pick the same synced folder: your habits and tasks open as they are, and the rest of this setup is skipped."),
  ];
}

function lookView(w: WelcomeState): Child[] {
  const s = w.landed;
  if (s?.screen !== "today") return [];
  const p = s.prefs;
  return [
    ...heading("Make it yours", "This window repaints as you pick."),
    h("div", { class: "wel-rows" },
      prefRow("Mode", seg(p.mode, [["system", "Match Windows"], ["dark", "Dark"], ["light", "Light"]], "Mode", "mode")),
      prefRow("Accent", h("div", { class: "swatches", role: "radiogroup", "aria-label": "Accent" },
        ACCENTS.map(([value, label]) => h("button", {
          class: "sw", role: "radio", "aria-checked": String(p.accent === value), "aria-label": label, title: label,
          style: `background:${value === "mono" ? "linear-gradient(135deg,var(--text) 50%,var(--card) 50%)" : value}`,
          onclick: () => void pref("accent", value),
        })))),
      prefRow("Motion", seg(p.motion, [["system", "Match Windows"], ["full", "Full"], ["subtle", "Subtle"], ["off", "Off"]], "Motion", "motion"))),
    h("div", { class: "wel-preview" },
      h("div", {}, h("span", { class: "wel-clock" }, "24:59"), h("br"), "Lock-in · Physics"),
      h("div", {}, "Today's focus", h("div", { class: "wel-meter" }, h("i")))),
  ];
}

function dayView(w: WelcomeState): Child[] {
  const s = w.landed;
  if (s?.screen !== "today") return [];
  const p = s.prefs;
  return [
    ...heading("Shape your day", "Sets the calendar, the focus goal meter and the lock-in timer."),
    h("div", { class: "wel-rows" },
      prefRow("Week starts on", seg(p.week_start, [["mon", "Monday"], ["sun", "Sunday"]], "Week starts on", "week_start")),
      prefRow("Daily focus goal", seg(p.daily_goal_hours, [[1, "1 h"], [2, "2 h"], [3, "3 h"], [4, "4 h"], [6, "6 h"]], "Daily focus goal", "daily_goal_hours")),
      prefRow("Lock-in length", seg(p.default_length, [[25, "25 min"], [50, "50 min"], [90, "90 min"]], "Lock-in length", "default_length")),
      prefRow("Timer", seg(p.timer_mode, [["down", "Count down"], ["up", "Count up"]], "Timer", "timer_mode"))),
  ];
}

function focusView(w: WelcomeState): Child[] {
  const s = w.landed;
  if (s?.screen !== "today") return [];
  const p = s.prefs;
  const selected = p.distractions.map((app) => app.trim().toLowerCase()).filter(Boolean);
  const apps = [...new Set([...DRIFT_APPS, ...selected])];
  const chips = h("div", { class: "chips wel-chips" }, apps.map((app) =>
    h("button", {
      class: "chip", "aria-pressed": String(selected.includes(app)), "aria-label": `${capitalised(app)} distraction`,
      onclick: () => {
        const list = selected.includes(app) ? selected.filter((x) => x !== app) : [...selected, app];
        void pref("distractions", list.join(", "));
      },
    }, capitalised(app))));
  return [
    ...heading("Stay on track", "During a lock-in, Keel notices when the window in front is a distraction and shows a small card. It never takes focus from what you're doing. Window titles are read on this PC only."),
    h("div", { class: "wel-rows" },
      switchRow(p.distractions.length > 0, "Watch for drift", "Only during a lock-in. Window titles are read on this PC and never stored.", (on) =>
        void pref("distractions", on ? "youtube, reddit, instagram" : "")),
      p.distractions.length > 0 && prefRow("Distractions", chips),
      prefRow("When I drift", seg(p.pause_on_drift, [[false, "Show the card"], [true, "Card + pause timer"]], "When I drift", "pause_on_drift")),
      prefRow("Pause when idle for", seg(p.idle_minutes, [[2, "2 min"], [5, "5 min"], [10, "10 min"]], "Pause when idle for", "idle_minutes"))),
  ];
}

function keycaps(shortcut: string): HTMLElement {
  return h("span", { class: "wel-keycaps" }, shortcut
    ? shortcut.split("+").map((key) => h("kbd", {}, key))
    : h("kbd", {}, "Off"));
}

function reachView(w: WelcomeState): Child[] {
  const s = w.landed;
  if (s?.screen !== "today") return [];
  const p = s.prefs;
  const shortcuts: [string, string][] = [
    ["Show the timer pill", p.shortcut_timer],
    ["Pause / resume", p.shortcut_pause],
    ["Quick-add a task", p.shortcut_quickadd],
    ["What's next", p.shortcut_now],
  ];
  return [
    ...heading("Always within reach", "These work from any app."),
    h("div", { class: "wel-keys" }, shortcuts.map(([label, shortcut]) =>
      h("div", { class: "wel-key" }, h("span", {}, label), keycaps(shortcut)))),
    h("p", { class: "wel-help" }, "Change them any time in Settings → Shortcuts."),
    h("div", { class: "wel-rows" },
      switchRow(p.floating_timer, "Floating timer pill", "A small timer that stays over other windows during a lock-in.", (on) => void pref("floating_timer", on)),
      switchRow(s.autostart, "Open Keel when I sign in", "Today's habits and tasks are the first thing you see. Closing keeps it in the tray.", (on) => void setAutostart(on))),
  ];
}

function habitsView(w: WelcomeState): Child[] {
  return [
    ...heading("Start small", "Optional. Each habit starts as the smallest version that still counts."),
    h("div", { class: "wel-habits" }, TEMPLATES.map((t) => h("label", { class: "wel-habit" },
      h("input", { type: "checkbox", checked: w.picked.has(t.name), onchange: (e) => {
        if (e.target.checked) w.picked.add(t.name);
        else w.picked.delete(t.name);
      } }),
      h("span", {}, t.name, h("small", {}, `${t.minimum} · ${t.cue}`))))),
    h("input", {
      class: "input wel-task", type: "text", placeholder: "And one task for today? (optional)", "aria-label": "And one task for today? (optional)",
      value: w.task, oninput: (e) => { w.task = e.target.value; },
    }),
  ];
}

function summaryRow(label: string, value: string): Child[] {
  return [h("span", {}, label), h("b", {}, value)];
}

function readyView(w: WelcomeState): Child[] {
  const s = w.landed;
  if (s?.screen !== "today") return [];
  const p = s.prefs;
  const folder = w.folder.split(/[\\/]/).filter(Boolean).slice(-2).join("\\");
  const drift = p.distractions.length
    ? `${p.pause_on_drift ? "Card + pause" : "Card"} · ${p.distractions.length} apps`
    : "Off";
  return [
    ...heading("You're set", "All of this lives in Settings. Your files are in the folder below, readable without Keel."),
    h("div", { class: "wel-summary" },
      summaryRow("Folder", folder),
      summaryRow("Look", `${p.mode === "system" ? "Match Windows" : p.mode}, ${ACCENTS.find(([v]) => v === p.accent)?.[1] ?? "custom accent"}`),
      summaryRow("Focus goal", `${p.daily_goal_hours} h a day · ${p.default_length} min lock-ins`),
      summaryRow("Drift", drift),
      summaryRow("Pill · sign-in", `${p.floating_timer ? "On" : "Off"} · ${s.autostart ? "On" : "Off"}`),
      summaryRow("Habits", w.picked.size ? [...w.picked].join(", ") : "None yet"),
      summaryRow("Task", w.task.trim() || "None yet")),
  ];
}

export function setupView(suggested: string): HTMLElement {
  welcome ??= { step: "intro", folder: suggested, autostart: true, picked: new Set(), task: "", landed: null, busy: false };
  const w = welcome;
  const current = stepIndex(w.step);
  const content = w.step === "intro" ? introView()
    : w.step === "folder" ? folderView(w)
    : w.step === "look" ? lookView(w)
    : w.step === "day" ? dayView(w)
    : w.step === "focus" ? focusView(w)
    : w.step === "reach" ? reachView(w)
    : w.step === "habits" ? habitsView(w)
    : readyView(w);
  const primaryLabel = w.step === "intro" ? "Get started" : w.step === "folder" ? "Use this folder" : w.step === "ready" ? "Open Today" : "Next";

  return h("main", { class: "welcome wel" },
    h("nav", { class: "wel-rail", "aria-label": "Welcome steps" },
      h("div", { class: "wel-brand" }, h("b", {}, "Keel"), h("span", {}, "Habits, tasks and focus time, in plain text.")),
      STEPS.map((step, i) => h("button", {
        class: i < current ? "done" : i === current ? "now" : "",
        disabled: i > current || w.busy,
        "aria-current": i === current ? "step" : null,
        onclick: () => go(step.id),
      }, h("span", { class: "n" }, i < current ? "✓" : i + 1), step.label)),
      h("div", { class: "wel-foot" }, `Step ${current + 1} of ${STEPS.length}`)),
    h("section", { class: "wel-main" },
      h("p", { class: "tile-title wel-step" }, `Step ${current + 1} of ${STEPS.length}`),
      content,
      h("div", { class: "wel-grow" }),
      h("div", { class: "actions wel-actions" },
        current > 0 && h("button", { class: "btn", disabled: w.busy, onclick: back }, "Back"),
        current >= 2 && w.step !== "ready" && h("button", { class: "btn ghost", disabled: w.busy, onclick: () => go("ready") }, "Use defaults and open"),
        h("span", { class: "wel-action-spacer" }),
        h("span", { class: "wel-hint" }, h("kbd", {}, "Enter")),
        h("button", { class: "btn accent", disabled: w.busy, onclick: next }, primaryLabel))));
}

/** Save one preference and repaint both the saved state and the live theme. */
async function pref(key: string, value: unknown): Promise<void> {
  const w = welcome;
  if (!w?.landed || w.busy) return;
  w.busy = true;
  try {
    w.landed = await invoke<Screen>("set_preference", { key, value });
  } catch (error) {
    toast({ kind: "err", title: String(error) });
  } finally {
    w.busy = false;
    render();
  }
}

async function setAutostart(enabled: boolean): Promise<void> {
  const w = welcome;
  if (!w?.landed || w.busy) return;
  w.busy = true;
  try {
    w.landed = await invoke<Screen>("set_autostart", { enabled });
    w.autostart = enabled;
  } catch (error) {
    toast({ kind: "err", title: String(error) });
  } finally {
    w.busy = false;
    render();
  }
}

/** Make the chosen folder the vault; one that already has habits is a vault from another PC, so it opens as it is. */
async function openVault(): Promise<void> {
  const w = welcome;
  if (!w || w.busy) return;
  w.busy = true;
  render();
  try {
    const landed = await invoke<Screen>("use_vault", { path: w.folder, autostart: w.autostart });
    const fresh = landed.screen === "today" && !landed.read_only && (await invoke<HabitItem[]>("habits")).length === 0;
    if (!fresh) {
      welcome = null;
      show(landed);
      return;
    }
    w.landed = landed;
    w.busy = false;
    go("look");
  } catch (error) {
    w.busy = false;
    render();
    toast({ kind: "err", title: String(error) });
  }
}

/** Create the ticked templates and optional task, then land on Today. */
async function finish(): Promise<void> {
  const w = welcome;
  if (!w?.landed || w.busy) return;
  w.busy = true;
  let lastScreen = w.landed;
  document.querySelectorAll(".welcome button").forEach((b) => ((b as HTMLButtonElement).disabled = true)); // a second click would create them twice
  try {
    for (const t of TEMPLATES.filter((x) => w.picked.has(x.name))) {
      lastScreen = await invoke<Screen>("save_habit", { slug: null, name: t.name, identity: t.identity, minimum: t.minimum, cue: t.cue, days: null, time: null });
    }
    if (w.task.trim()) lastScreen = await invoke<Screen>("add_task", { text: w.task.trim(), due: null, bucket: null });
  } catch (error) {
    toast({ kind: "err", title: String(error) });
  }
  welcome = null;
  show(lastScreen);
}

export function missingView(vault: string, reason: string): HTMLElement {
  return h("main", { class: "welcome" },
    h("section", { class: "tile" },
      h("h1", {}, "Can't find your Keel folder"),
      h("p", {}, "If it lives in OneDrive or another synced folder, sync may still be starting. Nothing has been changed."),
      h("code", { class: "path" }, vault),
      h("p", { class: "muted" }, reason),
      h("div", { class: "actions" },
        h("button", { class: "btn accent", onclick: () => void act("screen") }, "Try again"),
        h("button", { class: "btn", onclick: async () => {
          const picked = await invoke<string | null>("pick_folder");
          if (picked) await act("use_vault", { path: picked, autostart: true });
        } }, "Choose another folder…"))));
}
