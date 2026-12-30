// Settings: one pane of glass, its groups on the left and the open one on the right. Every change goes through `set_preference` (or `set_autostart`); a refusal
// from Rust becomes an error toast and the pane shows the saved value again.
import { act, invoke, refreshScreen, render, saveUi, ui, view } from "./app.js";
import { layoutChoices } from "./shelf.js";
import { openNotes } from "./notes.js";
import { linkedFolders } from "./tiles/tasks-parts.js";
import { googleSettings } from "./tiles/google.js";
import { PAINTINGS } from "./ui/paintings.js";
import { BACKGROUNDS, lookOf, progressMarks, shapeOf, STYLES, WINDOWS, type StyleId, type WinId } from "./ui/backgrounds.js";
import { h, ic, type Child } from "./ui/dom.js";
import { drawSky } from "./ui/sky.js";
import { dress } from "./ui/dress.js";
import { appearance } from "./theme.js";
import { toast } from "./ui/toast.js";
import { fmtAmt } from "./ui/fmt.js";
import type { TodayScreen } from "./types.js";

export const ACCENTS: [string, string][] = [["painting", "From the painting"], ["#f2602b", "Ember"], ["#f5b301", "Amber"], ["#a3e635", "Lime"], ["#22c55e", "Green"], ["#4c8dff", "Electric"], ["#8b5cf6", "Violet"], ["#f43f5e", "Rose"], ["mono", "Mono"]];
/** The colour of an accent's button. */
export const swatchOf = (accent: string, painting: string): string => {
  const light = document.documentElement.dataset.mode === "light";
  return accent === "painting" ? PAINTINGS[painting as keyof typeof PAINTINGS].accent[light ? 0 : 1] : accent === "mono" ? (light ? "#1a1a19" : "#f2f1ec") : accent;
};
/** The four pictures to choose from, also shown by the welcome. */
export const paintingPicker = (current: string, pick: (id: string) => void): HTMLElement =>
  h("div", { class: "paintings", role: "radiogroup", "aria-label": "Painting" }, Object.entries(PAINTINGS).map(([id, p]) =>
    h("button", { type: "button", role: "radio", "aria-checked": String(current === id), class: `painting-${id}`, onclick: () => pick(id) }, h("i", { "aria-hidden": "true" }), p.label)));

type Update = { status: "current" } | { status: "available"; version: string } | { status: "failed" };
let installed = "";
let update: Update | "checking" | null = null;
void window.__TAURI__.app.getVersion().then((v) => {
  installed = v;
  redrawUpdates();
});

/** Asked only when the button is clicked; never at startup or in the background. */
function checkUpdates(): void {
  update = "checking";
  redrawUpdates();
  invoke<Update>("check_updates")
    .catch((): Update => ({ status: "failed" }))
    .then((answer) => {
      update = answer;
      redrawUpdates();
    });
}
/** Redraw only this part of Settings, so nothing being typed elsewhere is lost. */
function redrawUpdates(): void {
  document.getElementById("updates")?.replaceWith(updatesView());
}
function updatesView(): HTMLElement {
  const answer =
    update === "checking" ? "Checking…"
    : update && update.status === "current" ? "You're up to date."
    : update && update.status === "available" ? `${update.version} is available.`
    : update && update.status === "failed" ? "Couldn't check for updates."
    : "";
  const available = typeof update === "object" && update !== null && update.status === "available";
  return h("div", { id: "updates", class: "set stackd" },
    h("div", { class: "l" },
      h("span", {}, installed ? `Narai ${installed}` : "Narai"),
      h("small", {}, answer || "Only when you click: asks GitHub for the latest version number. Nothing about you or your vault is sent.")),
    h("div", { style: "display:flex;flex-wrap:wrap;gap:6px" },
      h("button", { class: "btn sm", onclick: openNotes }, "What's new"),
      h("button", { class: "btn sm", disabled: update === "checking", onclick: checkUpdates }, "Check for updates"),
      available && h("button", { class: "btn sm accent", onclick: () => void invoke("download_update") }, "Download")));
}

/** Feed addresses are secret, so only the start of each is shown. */
function calendarsView(feeds: string[]): HTMLElement {
  const input = h("input", { class: "input", placeholder: "https://… (iCal feed address)", "aria-label": "Calendar feed address", style: "flex:1;min-width:8rem" });
  const add = async (): Promise<void> => {
    if (input.value.trim() && (await act("calendar_add", { url: input.value }))) input.value = "";
  };
  input.onkeydown = (ev: KeyboardEvent): void => {
    if (ev.key === "Enter") void add();
  };
  return h("div", { class: "set stackd" },
    h("div", { style: "display:flex;gap:6px" }, input, h("button", { class: "btn sm", onclick: () => void add() }, "Add")),
    h("small", {}, "Read-only. Fetched over HTTPS from the address you add; never stored in your vault."),
    feeds.map((url) => h("div", { style: "display:flex;gap:6px;align-items:center" },
      h("code", { class: "path", style: "flex:1" }, url.length > 30 ? `${url.slice(0, 30)}…` : url),
      h("button", { class: "btn sm", onclick: () => void act("calendar_remove", { url }) }, "Remove"))));
}

/** What to paste into an assistant, from Rust: it knows where this program is. */
interface AssistantSetup { claude: string; opencode: string; error: string | null }
let assistant: AssistantSetup | null = null;

function loadAssistant(): void {
  void invoke<AssistantSetup>("assistant_setup").then((setup) => {
    const same = JSON.stringify(setup) === JSON.stringify(assistant);
    assistant = setup;
    if (!same) document.getElementById("assistant-setup")?.replaceWith(assistantSetup());
  });
}

function copyBlock(label: string, text: string): HTMLElement {
  return h("div", { class: "set stackd" },
    h("div", { class: "l" }, h("span", {}, label)),
    h("pre", { class: "copy-block", tabindex: "0" }, text),
    h("div", {}, h("button", { class: "btn sm", "aria-label": `Copy for ${label}`, onclick: () => void navigator.clipboard.writeText(text).then(
      () => toast({ kind: "ok", title: "Copied" }),
      () => toast({ kind: "err", title: "Couldn't copy. Select the text and copy it yourself." })) }, "Copy")));
}

function assistantSetup(): HTMLElement {
  return h("div", { id: "assistant-setup" }, assistant && [
    assistant.error && h("p", { class: "copy-error", role: "alert" }, assistant.error),
    copyBlock("Claude Code: run this once", assistant.claude),
    copyBlock("OpenCode: add this to opencode.json", assistant.opencode),
  ]);
}

/** Keys from a keydown as a global-shortcut string ("Ctrl+Alt+K", "Ctrl+Alt+Equal"), "mods" while only
 *  modifiers are down, or "plain" for a key that needs Ctrl, Alt or Win. The Rust side validates the key name. */
function accelFrom(e: KeyboardEvent): string {
  const c = e.code;
  if (!c || /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/.test(c)) return "mods";
  const key = /^Key[A-Z]$/.test(c) ? c.slice(3) : /^Digit\d$/.test(c) ? c.slice(5) : c;
  // A plain or Shift-only key would steal typing from every app, so Ctrl, Alt or Win must be in it. F-keys may stand alone.
  if (!(e.ctrlKey || e.altKey || e.metaKey) && !/^F\d{1,2}$/.test(key)) return "plain";
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
  return [...mods, key].join("+");
}

/** Click a box, press the new keys. Backspace turns the shortcut off, Escape keeps it. */
export function shortcutInput(action: string, cur: string, label: string, onSet?: () => void): HTMLElement {
  const input = h("input", { class: "input", readonly: true, value: cur || "Off", "aria-label": `${label} shortcut`, "data-shortcut": "", style: "width:9.5rem;text-align:center;cursor:pointer" });
  input.onfocus = (): void => { input.value = "Press keys…"; };
  input.onblur = (): void => { input.value = cur || "Off"; };
  input.onkeydown = (e: KeyboardEvent): void => {
    if (e.key === "Tab") return; // keyboard users can still move on
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return input.blur();
    const accel = e.key === "Backspace" || e.key === "Delete" ? "" : accelFrom(e);
    if (accel === "mods") return;
    if (accel === "plain") {
      input.value = "Add Ctrl, Alt or Win";
      return;
    }
    if (accel !== cur) {
      void act("set_shortcut", { action, accel });
      onSet?.();
    }
    input.blur();
  };
  return input;
}

/** The sizes of the main window in percent, smallest first. Mirrors `TEXT_SIZES` in main.rs. */
export const TEXT_SIZES = [80, 90, 100, 110, 125, 150] as const;

/** Which of the prompt box's choices can be used on this PC. */
interface Providers { claude: boolean; opencode: boolean; api: boolean; key: boolean; test: boolean }
let providers: Providers | null = null;
const PROMPT_NAMES: Record<string, string> = { claude: "Claude Code", opencode: "OpenCode", api: "Anthropic", test: "the test program" };

function loadProviders(chosen: string): void {
  void invoke<Providers>("prompt_providers").then((found) => {
    const same = JSON.stringify(found) === JSON.stringify(providers);
    providers = found;
    if (!same) document.getElementById("prompt-setup")?.replaceWith(promptSetup(chosen));
  });
}

function promptSetup(chosen: string): HTMLElement {
  const p = providers;
  const options: [string, string][] = [["off", "Off"], ["claude", "Claude Code"], ["opencode", "OpenCode"]];
  if (p?.api || chosen === "api") options.push(["api", "Anthropic API key"]);
  if (p?.test) options.push(["test", "Test program"]);
  const found = (yes: boolean) => (yes ? "found" : "not found");
  const status = p && `Claude Code: ${found(p.claude)}. OpenCode: ${found(p.opencode)}.${p.api ? ` API key: ${p.key ? "saved" : "none saved"}.` : ""}`;
  const input = h("input", { class: "input", type: "password", autocomplete: "off", "aria-label": "Anthropic API key", placeholder: p?.key ? "Saved. Paste to replace it" : "Paste your API key", style: "flex:1;min-width:8rem" });
  const change = (cmd: string, args: Record<string, unknown>, done: string): void =>
    void invoke(cmd, args).then(() => {
      input.value = "";
      toast({ kind: "ok", title: done });
      loadProviders(chosen);
    }, (error) => toast({ kind: "err", title: String(error) }));
  const save = (): void => {
    if (input.value.trim()) change("set_api_key", { key: input.value }, "Key saved");
  };
  input.onkeydown = (e: KeyboardEvent): void => {
    if (e.key === "Enter") save();
  };
  return h("div", { id: "prompt-setup" },
    h("div", { class: "set" },
      h("div", { class: "l" }, h("span", {}, "Prompt box"),
        h("small", {}, "Type “gym done, essay due Friday” in a box any app can open. Narai lists the changes, and nothing is written until you apply them."),
        chosen !== "off" && h("small", {}, `Your sentence and today's tasks, habits and counters go to ${PROMPT_NAMES[chosen]}, using your account there.`),
        status && h("small", {}, status)),
      h("select", { class: "input", "aria-label": "Prompt box", onchange: (e) => void act("set_preference", { key: "prompt_provider", value: e.target.value }) },
        options.map(([v, l]) => h("option", { value: v, selected: chosen === v }, l)))),
    p?.api && (chosen === "api" || p.key) && h("div", { class: "set stackd" },
      h("div", { style: "display:flex;gap:6px" }, input,
        h("button", { class: "btn sm", onclick: save }, "Save"),
        p.key && h("button", { class: "btn sm", onclick: () => change("clear_api_key", {}, "Key removed") }, "Remove")),
      h("small", {}, "Kept in the Windows Credential Manager, never in your folder or in Narai's settings file.")));
}

/** Talking to the prompt box (Windows). Stays null where there is none. */
interface SpeechStatus { installed: boolean; downloading: number | null; mb: number }
let speech: SpeechStatus | null = null;
let speechListening = false;
/** The screen Settings was last drawn from. */
let latest: TodayScreen | null = null;

function loadSpeech(): void {
  if (!speechListening) {
    speechListening = true;
    void window.__TAURI__.event.listen("speech-download", loadSpeech);
  }
  void invoke<SpeechStatus>("speech_status").then((found) => {
    const before = speech;
    speech = found;
    if (JSON.stringify(found) === JSON.stringify(before)) return;
    // Only the number moves while downloading, so the focus stays on Cancel.
    const running = typeof before?.downloading === "number" && found.downloading !== null;
    const status = document.querySelector("#speech-setup [role=status]");
    if (running && status) status.textContent = `Downloading: ${found.downloading}%`;
    // The Shortcuts list gains or loses a row, so that one is drawn whole.
    else if (section === "Shortcuts") render();
    else if (latest) document.getElementById("speech-setup")?.replaceWith(speechSetup(latest.prefs.shortcut_speak));
  }, () => undefined);
}

function speechSetup(shortcut: string): HTMLElement {
  const sp = speech;
  const failed = (error: unknown) => toast({ kind: "err", title: String(error) });
  const get = (): void => {
    void invoke<string | null>("speech_download").then((note) => note && toast({ kind: "info", title: note }), failed).finally(() => void refreshScreen());
  };
  const remove = (): void => void invoke("speech_remove").then(() => refreshScreen(), failed);
  return h("div", { id: "speech-setup" }, sp && h("div", { class: "set" },
    h("div", { class: "l" }, h("span", {}, "Speak to the prompt box"),
      h("small", {}, `Hold a shortcut and talk. It runs on this PC, and sound is never saved or sent. ${sp.installed ? "" : `A ${sp.mb} MB download.`}`),
      sp.downloading !== null && h("small", { role: "status" }, `Downloading: ${sp.downloading}%`)),
    h("div", { style: "display:flex;gap:6px;align-items:center" },
      sp.downloading !== null ? h("button", { class: "btn sm", onclick: () => void invoke("speech_cancel_download") }, "Cancel")
      : sp.installed ? [shortcutInput("speak", shortcut, "Speak"), h("button", { class: "btn sm", onclick: remove }, "Remove")]
      : h("button", { class: "btn sm", onclick: get }, "Download"))));
}

const SECTIONS = ["Appearance", "Small windows", "Layout", "Timer", "Notifications", "Staying focused", "Tasks and calendar", "Calendars", "Shortcuts", "Assistants", "Folder and updates"] as const;
type Section = (typeof SECTIONS)[number];
let section: Section = "Appearance";

/** A window's background as it will be drawn, `w` x `h` px. Glass gets the painting behind it, or it would show nothing. */
function thumb(s: TodayScreen, win: WinId, background: string, style: StyleId, w: number, h_: number): HTMLElement {
  const light = document.documentElement.dataset.mode === "light";
  const look = lookOf(background, s.prefs.painting, light, appearance()?.see_through ?? false);
  const cv = h("canvas", { class: "w-bg", "aria-hidden": "true" });
  drawSky(cv, look, shapeOf(style, win, look, 0.4, h_), 30, w, h_);
  return h("span", { class: `thumb painting-${s.prefs.painting}`, style: `width:${w}px;height:${h_}px` }, look.clear && h("i"), cv);
}

/** One style as a small pop-out timer. */
function stylePreview(s: TodayScreen, id: StyleId, background: string): HTMLElement {
  const [w, tall] = [212, 118];
  const light = document.documentElement.dataset.mode === "light";
  const look = lookOf(background, s.prefs.painting, light, appearance()?.see_through ?? false);
  const cv = h("canvas", { class: "w-bg" });
  drawSky(cv, look, shapeOf(id, "timer", look, 0.4, tall), 30, w, tall);
  const box = h("span", { class: `style-box painting-${s.prefs.painting}`, "aria-hidden": "true" },
    look.clear && h("i"),
    h("span", { class: "w w-timer" }, cv, h("span", { class: "w-in" }, progressMarks(),
      h("span", { class: "w-top" }, h("span", { class: "w-clock" }, ["00", "31", "26"].map((n) => h("span", {}, n)))),
      h("span", { class: "w-low" }, h("span", { class: "w-task" }, "Problem set 4")))));
  dress(box, look, id, s.prefs.accent);
  box.style.setProperty("--p", "0.4");
  box.querySelectorAll(".w-marks i").forEach((m, i) => m.classList.toggle("on", i < 24));
  return box;
}

export function settingsPane(s: TodayScreen): Node[] {
  latest = s;
  const p = s.prefs;
  const close = (): void => {
    view.drawer = false;
    render();
  };
  const set = (key: string, value: unknown): void => void act("set_preference", { key, value });
  const seg = <T extends string | number>(cur: T, opts: [T, string][], label: string, pick: (v: T) => void) =>
    h("div", { class: "seg", role: "group", "aria-label": label }, opts.map(([v, l]) => h("button", { "aria-pressed": String(cur === v), onclick: () => pick(v) }, l)));
  const sw = (on: boolean, label: string, pick: (v: boolean) => void) =>
    h("span", { class: "switch" }, h("input", { type: "checkbox", checked: on, "aria-label": label, onchange: (e) => pick(e.target.checked) }), h("i"));
  const num = (key: string, cur: number, min: number, max: number, label: string) =>
    h("input", {
      class: "input num", type: "number", min, max, value: String(cur), "aria-label": label,
      onchange: (e) => {
        const v = Number(e.target.value);
        if (e.target.value.trim() !== "" && Number.isInteger(v) && v >= min && v <= max) set(key, v);
        else {
          toast({ kind: "err", title: `${label}: use ${min} to ${max}.` });
          e.target.value = String(cur);
        }
      },
    });
  const row = (label: string, hint: string | null, control: Node) =>
    h("div", { class: "set" }, h("div", { class: "l" }, h("span", {}, label), hint && h("small", {}, hint)), control);
  const SPOTS: [string, string][] = [["free", "Where I left it"], ["top-left", "Top left"], ["top-center", "Top center"], ["top-right", "Top right"], ["bottom-left", "Bottom left"], ["bottom-center", "Bottom center"], ["bottom-right", "Bottom right"]];
  const SIZES: [80 | 100 | 125 | 150, string][] = [[80, "Small"], [100, "Normal"], [125, "Large"], [150, "Extra large"]];
  const spot = (key: string, cur: string, label: string) =>
    h("select", { class: "input", "aria-label": label, onchange: (e) => set(key, e.target.value) }, SPOTS.map(([v, l]) => h("option", { value: v, selected: cur === v }, l)));
  const unit = (n: Node, u: string) => h("span", { style: "display:flex;gap:6px;align-items:center" }, n, h("span", { class: "faint" }, u));
  const customAccent = !ACCENTS.some(([v]) => v === p.accent);
  const distractionInput = h("input", {
    class: "input", placeholder: "Add a word, press Enter", maxlength: "80", style: "flex:1;height:28px", "aria-label": "Add a distraction word",
    onkeydown: (e) => {
      if (e.key === "Enter" && e.target.value.trim()) set("distractions", [...p.distractions, e.target.value.trim()].join(", "));
    },
  });

  // A picked background stays through a change of style; otherwise each style brings its own.
  const timerPicked = !STYLES.some(([id, , own]) => id === p.window_style && own === s.backgrounds.timer);
  const open: Record<Section, () => Child[]> = {
    Appearance: () => [
          row("Mode", "Applies at once to every Narai window.", seg(p.mode, [["dark", "Dark"], ["light", "Light"], ["system", "System"]], "Mode", (v) => set("mode", v))),
          row("Text size", "Makes everything in this window larger or smaller. Ctrl and plus, minus or 0 work too.", seg(p.text_size, TEXT_SIZES.map((n): [number, string] => [n, `${n}%`]), "Text size", (v) => set("text_size", v))),
          row("Motion", "System follows the Windows animation setting.", seg(p.motion, [["system", "System"], ["full", "Full"], ["subtle", "Subtle"], ["off", "Off"]], "Motion", (v) => set("motion", v))),
          h("div", { class: "set stackd" }, h("span", {}, "Accent"),
            h("div", { class: "swatches", role: "radiogroup", "aria-label": "Accent" },
              ACCENTS.map(([v, l]) => h("button", { class: "sw", role: "radio", "aria-checked": String(p.accent === v), "aria-label": l, title: l, style: `background:${swatchOf(v, p.painting)}`, onclick: () => set("accent", v) })),
              h("label", { class: "sw custom", title: "Custom colour", "aria-checked": String(customAccent) },
                h("input", { type: "color", "aria-label": "Custom accent colour", value: p.accent.startsWith("#") ? p.accent : "#f2602b", onchange: (e) => set("accent", e.target.value.toLowerCase()) })))),
          h("div", { class: "set stackd" }, h("span", {}, "Painting"), paintingPicker(p.painting, (v) => set("painting", v))),
    ],
    "Small windows": () => [
          h("div", { class: "set stackd" }, h("span", {}, "Style"),
            h("div", { class: "styles", role: "radiogroup", "aria-label": "Style of the small windows" }, STYLES.map(([id, name, own]) =>
              h("button", { type: "button", role: "radio", "aria-checked": String(p.window_style === id), "aria-label": name, onclick: () => set("window_style", id) },
                stylePreview(s, id, timerPicked ? s.backgrounds.timer : own), name)))),
          h("h4", {}, "Backgrounds"),
          ...WINDOWS.map(([win, name]) => row(name, null, h("span", { class: "bg-pick" },
            thumb(s, win, s.backgrounds[win], p.window_style, 72, 36),
            h("select", { class: "input", "aria-label": `${name} background`, onchange: (e) => set("window_background", { window: win, background: e.target.value }) },
              BACKGROUNDS.map(([v, l]) => h("option", { value: v, selected: s.backgrounds[win] === v }, l)))))),
          h("h4", {}, "Size and place"),
          row("Floating clock", `A small clock that stays above other windows.${p.shortcut_timer ? ` ${p.shortcut_timer} shows or hides it.` : ""}`, sw(p.floating_timer, "Floating clock", (v) => set("floating_timer", v))),
          row("Floating clock position", "Snaps to a spot when you drop it near one", spot("pill_spot", p.pill_spot, "Floating clock position")),
          row("Floating clock size", null, seg(p.pill_scale, SIZES, "Floating clock size", (v) => set("pill_scale", v))),
          row("Now window position", `The small window with your next tasks and habits.${p.shortcut_now ? ` ${p.shortcut_now} opens it.` : ""}`, spot("now_spot", p.now_spot, "Now window position")),
          row("Now window size", null, seg(p.now_scale, SIZES, "Now window size", (v) => set("now_scale", v))),
          row("Keep the pop-out timer on top", "Above other windows", sw(p.timer_on_top, "Keep the pop-out timer on top", (v) => set("timer_on_top", v))),
    ],
    Layout: () => [
          layoutChoices(s),
    ],
    Timer: () => [
          row("Default mode", "Count up runs open-ended. Count down stops and logs at zero.", seg(p.timer_mode, [["up", "Up"], ["down", "Down"]], "Timer mode", (v) => set("timer_mode", v))),
          row("Count-down length", null, seg(p.default_length, [[15, "15"], [25, "25"], [50, "50"], [90, "90"]], "Default length", (v) => set("default_length", v))),
          row("Daily goal", "Hours of focus you aim for", unit(num("daily_goal_hours", p.daily_goal_hours, 1, 16, "Daily goal"), "h")),
          row("Keep Narai on top", "The main window stays above other windows", sw(p.keel_on_top, "Keep Narai on top", (v) => set("keel_on_top", v))),
    ],
    Notifications: () => [
          row("Show them", "Try each one, then keep the one you like", seg(p.toasts, [["stack", "Bottom right"], ["top", "Top"]], "Notification position", (v) => set("toasts", v))),
          row("Hide after", "Errors stay until you close them", unit(num("toast_seconds", p.toast_seconds, 2, 15, "Seconds"), "s")),
          h("div", { class: "set" }, h("span", {}, "Test"), h("div", { style: "display:flex;gap:6px" },
            h("button", { class: "btn sm", onclick: () => toast({ kind: "ok", title: "Moved to School › Math", body: "Buy printer ink", undo: () => undefined }) }, "Success"),
            h("button", { class: "btn sm", onclick: () => toast({ kind: "info", title: "Sync conflict copy found", body: "tasks (DESKTOP-7Q2).md" }) }, "Info"),
            h("button", { class: "btn sm", onclick: () => toast({ kind: "err", title: "Couldn't save the task", body: "tasks.md changed in another app. Nothing was lost.", action: { label: "Open folder", run: () => void invoke("open_vault") } }) }, "Error"))),
    ],
    "Staying focused": () => [
          row("Ask “still working?” after", "Idle minutes, anywhere on the PC. 0 is off.", num("idle_minutes", p.idle_minutes, 0, 240, "Idle minutes")),
          row("Ask to resume after a pause of", "Minutes. 0 is off.", num("pause_minutes", p.pause_minutes, 0, 120, "Pause minutes")),
          row("Pull me back after", "Seconds in a distraction. 0 is at once.", num("drift_seconds", p.drift_seconds, 0, 600, "Distraction seconds")),
          row("Pause the timer while distracted", null, sw(p.pause_on_drift, "Pause while distracted", (v) => set("pause_on_drift", v))),
          h("div", { class: "set stackd" },
            h("div", { class: "l" }, h("span", {}, "Distractions"),
              h("small", {}, s.drift_available
                ? "Words in a window title. Only checked during a focus session; nothing is saved."
                : "Narai can't notice distractions on Wayland: it doesn't let apps read other windows' titles.")),
            h("div", { class: "chips" },
              p.distractions.map((w, i) => h("span", { class: "chip" }, w, h("button", { "aria-label": `Remove ${w}`, onclick: () => set("distractions", p.distractions.filter((_, j) => j !== i).join(", ")) }, "×"))),
              distractionInput)),
    ],
    "Tasks and calendar": () => [
          row("New tasks are due", "The date picker on a task changes it for one task.", seg(p.default_due, [["none", "No date"], ["today", "Today"]], "Default due", (v) => set("default_due", v))),
          row("Weeks start on", "Calendar and consistency grid", seg(p.week_start, [["mon", "Monday"], ["sun", "Sunday"]], "Week start", (v) => set("week_start", v))),
          row("Day starts at", "Work past midnight? Until this hour, habits, counters and focus time still count for the day before.",
            h("select", { class: "input", "aria-label": "Day starts at", onchange: (e) => set("day_start", Number(e.target.value)) },
              Array.from({ length: 12 }, (_, i) => h("option", { value: String(i), selected: p.day_start === i }, `${String(i).padStart(2, "0")}:00`)))),
          row("Consistency window", null, seg(ui.gridWeeks, [[12, "12w"], [26, "26w"], [52, "1y"]], "Window", (v) => { ui.gridWeeks = v; saveUi(); render(); })),
          row("Lists inside lists", "Inside keeps each project in one column; Own columns lays every list side by side.", seg(ui.boardNest, [["inside", "Inside parent"], ["columns", "Own columns"]], "Lists inside lists on the board", (v) => { ui.boardNest = v; saveUi(); render(); })),
          ...linkedFolders(),
    ],
    Calendars: () => [
          googleSettings(),
          calendarsView(p.calendars),
    ],
    Shortcuts: () => (loadSpeech(), [
          row("Show or hide the floating clock", "Work in any app. Click a box and press the new keys; Backspace turns it off.", shortcutInput("timer", p.shortcut_timer, "Floating clock")),
          row("Pause or resume", null, shortcutInput("pause", p.shortcut_pause, "Pause")),
          row("Quick add a task", null, shortcutInput("quickadd", p.shortcut_quickadd, "Quick add")),
          row("Show or hide Now", null, shortcutInput("now", p.shortcut_now, "Now")),
          row("Open the prompt box", "Only while the prompt box is on, in Assistants.", shortcutInput("prompt", p.shortcut_prompt, "Prompt box")),
          speech?.installed && row("Speak to the prompt box", "Hold to talk, let go to stop.", shortcutInput("speak", p.shortcut_speak, "Speak")),
          ...s.today.counters.flatMap((c) => {
            const keys = p.counter_shortcuts.find((k) => k.counter === c.slug);
            const st = fmtAmt(c.step);
            return [
              row(`${c.name}: add ${st}`, null, shortcutInput("counter+:" + c.slug, keys?.add ?? "", c.name + " add")),
              row(`${c.name}: remove ${st}`, null, shortcutInput("counter-:" + c.slug, keys?.remove ?? "", c.name + " remove")),
            ];
          }),
    ]),
    Assistants: () => {
      // Asked again on each draw: switching it on may have failed.
      if (p.assistants) loadAssistant();
      loadProviders(p.prompt_provider);
      loadSpeech();
      return [
        promptSetup(p.prompt_provider),
        speechSetup(p.shortcut_speak),
        row("Let assistants change Narai", "An assistant on this PC can read today's tasks, habits and counters, change them, and run your timer. It can't delete anything. What it reads goes to the company behind it.",
          sw(p.assistants, "Let assistants change Narai", (v) => set("assistants", v))),
        p.assistants && assistantSetup(),
      ];
    },
    "Folder and updates": () => [
          h("div", { class: "set stackd" }, h("code", { class: "path" }, s.vault),
            h("div", { style: "display:flex;gap:6px" },
              h("button", { class: "btn sm", onclick: () => void invoke("open_vault") }, ic("folder", 14), "Open folder"),
              h("button", { class: "btn sm", onclick: async () => {
                const picked = await invoke<string | null>("pick_folder");
                if (picked) await act("use_vault", { path: picked, autostart: s.autostart });
              } }, "Use another folder…"))),
          row("Open Narai when I sign in", null, sw(s.autostart, "Open at sign-in", (v) => void act("set_autostart", { enabled: v }))),
          row("Close button", "In the tray, shortcuts and the floating clock keep working.", seg(p.close_quits ? "quit" : "tray", [["tray", "Keep in tray"], ["quit", "Quit Narai"]], "Close button", (v) => set("close_quits", v === "quit"))),
          row("Quit Narai now", "A running focus session is logged first.", h("button", { class: "btn sm", onclick: () => void invoke("quit_app") }, "Quit")),
          updatesView(),
          row("Feedback", "Opens a form in your browser with the version and system filled in. Narai itself sends nothing.",
            h("div", { style: "display:flex;flex-wrap:wrap;gap:6px;justify-content:flex-end" }, ([["Send feedback", false], ["Report a bug", true]] as const).map(([name, bug]) =>
              h("button", { class: "btn sm", onclick: () => void invoke("open_feedback", { bug }).catch((e) => toast({ kind: "err", title: String(e) })) }, name)))),
    ],
  };
  const go = (name: Section): void => {
    section = name;
    document.querySelector(".prefs-body")?.scrollTo(0, 0);
    render();
  };

  return [
    h("div", { class: "scrim", onclick: close }),
    h("section", { class: "prefs", role: "dialog", "aria-modal": "true", "aria-labelledby": "prefs-title" },
      h("aside", {},
        h("header", {}, h("h2", { id: "prefs-title" }, "Settings"), h("button", { class: "btn icon", type: "button", "aria-label": "Close settings", onclick: close }, ic("x"))),
        h("nav", { "aria-label": "Settings groups" }, SECTIONS.map((name) =>
          h("button", { type: "button", "aria-current": String(name === section), onclick: () => go(name) }, name)))),
      h("div", { class: "prefs-body", "data-keep": "prefs", tabindex: "-1" }, h("h3", {}, section), ...open[section]())),
  ];
}
