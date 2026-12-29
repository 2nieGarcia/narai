// Narai's screen. All logic lives in Rust; this entry point wires events to the render loop in
// app.ts. Every command answers with a fresh screen.
import "./theme.js";
import { fetchScreen, invoke, refreshScreen, show, view } from "./app.js";
import { onFocusFinished, onTimerClosed } from "./tiles/hero.js";
import { initNotes } from "./notes.js";
import { onHabitTicked } from "./tiles/habits.js";
import { initHistory } from "./tiles/history.js";
import { startGlass } from "./ui/glass.js";
import { toast } from "./ui/toast.js";
import { welcomeActive } from "./welcome.js";
import type { HabitTicked, Screen } from "./types.js";

/** Re-read the files, unless that would throw away something the user is typing. */
function refresh(): void {
  // The welcome is not file-backed yet, and a refresh would leave it, e.g. after the folder picker closes.
  if (welcomeActive() || view.dialog || view.drawer) return;
  const active = document.activeElement;
  // Never redraw under someone typing: any field with focus and a value (text, number, time).
  if ((active instanceof HTMLInputElement && active.type !== "checkbox" && active.type !== "radio" && active.value) || active instanceof HTMLTextAreaElement) return;
  refreshScreen();
}

startGlass();
initHistory();
initNotes();
window.addEventListener("focus", refresh);
const listen = <T>(name: string, fn: (e: { payload: T }) => void) => window.__TAURI__.event.listen<T>(name, fn);
void listen<{ minutes: number; discarded: boolean; waiting: boolean; error: string | null }>("focus-finished", (e) => onFocusFinished(e.payload));
// A shortcut pressed during the welcome (step 6 teaches them) must not swap it for Today.
void listen<unknown>("focus-changed", () => void (welcomeActive() || refreshScreen()));
void listen<HabitTicked>("habit-ticked", (e) => onHabitTicked(e.payload));
void listen<unknown>("timer-closed", () => onTimerClosed());
void listen<string>("focus-error", (e) => {
  toast({ kind: "err", title: e.payload });
  void fetchScreen();
});
void listen<string>("shortcut-failed", (e) => toast({ kind: "err", title: e.payload }));
// One toast for a run of changes, listing the latest five.
let did: string[] = [];
void listen<{ text: string }>("assistant-did", (e) => {
  if (!document.querySelector('.toast[data-key="assistant"], .pill.msg')) did = [];
  did = [...did, e.payload.text].slice(-5);
  toast({ kind: "info", title: "Assistant", body: did.join("\n"), key: "assistant" });
});
// What the prompt box applied, with its one Undo.
void listen<{ id: number; title: string; undo: boolean }>("prompt-did", (e) => {
  const { id, title, undo } = e.payload;
  const back = (): void => void invoke<string>("prompt_undo", { id }).then(
    (said) => toast({ kind: "info", title: said, key: "prompt" }),
    (error) => toast({ kind: "err", title: String(error) }));
  toast({ kind: "ok", title, key: "prompt", undo: undo ? back : undefined });
});
// shortcut: no file watcher; the view can be up to 60 s stale, writes stay correct regardless.
setInterval(() => document.visibilityState === "visible" && refresh(), 60_000);

invoke<Screen>("screen").then((screen) => {
  show(screen);
  requestAnimationFrame(() => void invoke("ready"));
}, (e) => toast({ kind: "err", title: String(e) }));
