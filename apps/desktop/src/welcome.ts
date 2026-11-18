// First run (four steps) and the missing-folder screen.
import { act, invoke, render, show } from "./app.js";
import { h } from "./ui/dom.js";
import { toast } from "./ui/toast.js";
import type { Child } from "./ui/dom.js";
import type { HabitItem, Screen } from "./types.js";
import { TEMPLATES } from "./tiles/habits.js";

type Step = "intro" | "folder" | "signin" | "habits";
const STEPS: Step[] = ["intro", "folder", "signin", "habits"];

/** Kept outside the view so a re-render never sends the walk-through back to step one. */
let welcome: { step: Step; folder: string; autostart: boolean; picked: Set<string>; landed: Screen | null } | null = null;
export const welcomeActive = (): boolean => welcome !== null;

function go(step: Step): void {
  if (!welcome) return;
  welcome.step = step;
  render();
  document.querySelector<HTMLElement>(".welcome h1")?.focus();
}

export function setupView(suggested: string): HTMLElement {
  welcome ??= { step: "intro", folder: suggested, autostart: true, picked: new Set(), landed: null };
  const w = welcome;
  const back = (to: Step) => h("button", { class: "btn", onclick: () => go(to) }, "Back");
  const step = (title: string, ...body: Child[]) =>
    h("main", { class: "welcome" },
      h("section", { class: "tile" },
        h("p", { class: "tile-title" }, `Step ${STEPS.indexOf(w.step) + 1} of ${STEPS.length}`),
        h("h1", { tabindex: "-1" }, title),
        ...body));

  if (w.step === "intro") {
    return step("Welcome to Keel",
      h("p", {}, "Habits, tasks and lock-in focus time, on one screen."),
      h("ul", { class: "points" },
        h("li", {}, "Everything is kept as plain Markdown files in a folder you own."),
        h("li", {}, "No account to make."),
        h("li", {}, "Nothing about you or your files is sent anywhere.")),
      h("div", { class: "actions" }, h("button", { class: "btn accent", onclick: () => go("folder") }, "Get started")));
  }
  if (w.step === "folder") {
    const path = h("code", { class: "path" }, w.folder);
    return step("Pick a folder",
      h("p", {}, "Keel keeps your files here. Pick one that syncs, like OneDrive, and your other PCs see the same habits and tasks, with no server in between."),
      path,
      h("div", { class: "actions" }, h("button", { class: "btn", onclick: async () => {
        const picked = await invoke<string | null>("pick_folder");
        if (picked) path.textContent = w.folder = picked;
      } }, "Choose another folder…")),
      h("p", { class: "muted" }, "Already use Keel on another PC? Pick the same synced folder and your habits come with it."),
      h("div", { class: "actions" }, back("intro"), h("button", { class: "btn accent", onclick: () => go("signin") }, "Next")));
  }
  if (w.step === "signin") {
    return step("Open at sign-in",
      h("p", {}, "Keel can open when you sign in to Windows, so today's habits and tasks are the first thing you see. Closing the window keeps it in the tray."),
      h("div", { class: "set" }, h("span", {}, "Open Keel when I sign in"),
        h("span", { class: "switch" }, h("input", { type: "checkbox", checked: w.autostart, "aria-label": "Open Keel when I sign in", onchange: (e) => (w.autostart = e.target.checked) }), h("i"))),
      h("div", { class: "actions" }, back("folder"), h("button", { class: "btn accent", onclick: () => void openVault() }, "Use this folder")));
  }
  const add = h("button", { class: "btn accent", disabled: w.picked.size === 0, onclick: () => void addHabits(false) }, "Add and open Today");
  return step("First habits",
    h("p", {}, "Optional. Tick one or two to start with; each begins as the smallest version that still counts. You can change them any time."),
    h("div", {}, TEMPLATES.map((t) => h("label", { class: "pick" },
      h("input", { type: "checkbox", checked: w.picked.has(t.name), onchange: (e) => {
        if (e.target.checked) w.picked.add(t.name);
        else w.picked.delete(t.name);
        add.disabled = w.picked.size === 0;
      } }),
      h("span", {}, h("b", {}, t.name), h("br"), h("span", { class: "muted" }, `${t.minimum} · ${t.cue}`))))),
    h("div", { class: "actions" }, back("signin"), add, h("button", { class: "btn ghost", onclick: () => void addHabits(true) }, "Skip")));
}

/** Make the chosen folder the vault; one that already has habits is a vault from another PC, so it opens as it is. */
async function openVault(): Promise<void> {
  const w = welcome;
  if (!w) return;
  try {
    const landed = await invoke<Screen>("use_vault", { path: w.folder, autostart: w.autostart });
    const fresh = landed.screen === "today" && !landed.read_only && (await invoke<HabitItem[]>("habits")).length === 0;
    if (!fresh) {
      welcome = null;
      show(landed);
      return;
    }
    w.landed = landed;
    go("habits");
  } catch (error) {
    toast({ kind: "err", title: String(error) });
  }
}

/** Create the ticked templates as normal habit files, then land on Today. */
async function addHabits(skip: boolean): Promise<void> {
  const w = welcome;
  if (!w?.landed) return;
  let landed = w.landed;
  document.querySelectorAll(".welcome button").forEach((b) => ((b as HTMLButtonElement).disabled = true)); // a second click would create them twice
  try {
    for (const t of skip ? [] : TEMPLATES.filter((x) => w.picked.has(x.name))) {
      landed = await invoke<Screen>("save_habit", { slug: null, name: t.name, identity: t.identity, minimum: t.minimum, cue: t.cue, days: null, time: null });
    }
  } catch (error) {
    toast({ kind: "err", title: String(error) });
  }
  welcome = null;
  show(landed);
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
