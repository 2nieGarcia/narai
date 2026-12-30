// The prompt box: type one sentence, read the list of changes, Enter applies them. Nothing is
// written before the list has been shown; Rust keeps the list and this page sends back only its id.
import "./ui/small.js";
import { h } from "./ui/dom.js";

interface Line { text: string; problem: boolean; undoable: boolean }
type View =
  | { state: "list"; id: number; lines: Line[]; changed: boolean }
  | { state: "question"; question: string }
  | { state: "done"; id: number; summary: string; notes: string[]; undo: boolean }
  | { state: "cancelled" };

const text = document.getElementById("text") as HTMLInputElement;
const body = document.getElementById("body") as HTMLElement;
const acts = document.getElementById("acts") as HTMLElement;
const keys = document.getElementById("keys") as HTMLElement;
const mic = document.getElementById("mic") as HTMLElement;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const close = () => window.__TAURI__.window.getCurrentWindow().close();

/** What was typed and what was asked about it, while a question is open. */
let earlier: [string, string][] = [];
/** The sentence in flight, or the one the open question is about. */
let said = "";
let thinking = false;
/** Counts requests, so an answer that comes after a cancel is dropped. */
let asked = 0;
/** Set by Rust only: whether the microphone is open, or what it heard is being written out. */
let speech: "idle" | "listening" | "working" = "idle";
let heardUpTo = 0;
/** When the list appeared: a key pressed for something else must not apply it. */
let shown = 0;
let listed = false;

function paint(what: (Node | string)[], buttons: HTMLElement[], hint: string): void {
  listed = false;
  body.replaceChildren(...what);
  acts.replaceChildren(...buttons);
  keys.textContent = hint;
}
const button = (label: string, run: () => void, main = false) =>
  h("button", { type: "button", class: main ? "w-btn main" : "w-btn", onclick: run }, label);
const line = (words: string, cls = "") => h("p", { class: cls }, words);

function typing(): void {
  paint([], [], "Enter to read it, Esc to close");
  text.readOnly = false;
  text.focus();
}

function failed(error: unknown): void {
  typing();
  body.replaceChildren(h("p", { class: "pb-bad", role: "alert" }, String(error)));
}

function cancel(): void {
  asked++;
  thinking = false;
  void invoke("prompt_cancel");
  text.value = said;
  typing();
}

async function ask(): Promise<void> {
  const sentence = text.value.trim();
  if (!sentence || thinking || speech !== "idle") return;
  const mine = ++asked;
  const before = earlier;
  said = sentence;
  thinking = true;
  text.readOnly = true;
  // Focus stays in the field, so a second Enter does not press Cancel.
  paint([line("Reading it…")], [button("Cancel", cancel)], "Esc to cancel");
  try {
    const view = await invoke<View>("prompt_ask", { sentence, earlier: before });
    if (mine !== asked) return;
    thinking = false;
    show(view);
  } catch (error) {
    if (mine !== asked) return;
    thinking = false;
    failed(error);
  }
}

function show(view: View): void {
  text.readOnly = false;
  if (view.state === "cancelled") return typing();
  if (view.state === "question") {
    earlier = [...earlier, [said, view.question]];
    text.value = "";
    text.placeholder = "Your answer";
    paint([line(view.question)], [], "Enter to answer, Esc to close");
    return text.focus();
  }
  earlier = [];
  text.placeholder = "gym done, essay due Friday";
  if (view.state === "list") return showList(view);
  text.value = "";
  const undo = button("Undo", () => {
    undo.disabled = true;
    invoke<string>("prompt_undo", { id: view.id }).then((told) => paint([line(told)], [], "Esc to close"), failed);
  });
  paint([line(view.summary), ...view.notes.map((n) => line(n, "pb-note"))], view.undo ? [undo] : [], "Esc to close");
  text.focus();
}

function showList(view: View & { state: "list" }): void {
  const blocked = view.lines.some((l) => l.problem);
  // Lines further down count only once they have been on screen.
  const more = (): boolean => body.scrollTop + body.clientHeight < body.scrollHeight - 4;
  const apply = button("Apply", () => {
    if (more()) return void body.scrollBy({ top: body.clientHeight - 24 });
    apply.disabled = true;
    invoke<View>("prompt_apply", { id: view.id }).then(show, failed);
  }, true);
  apply.disabled = blocked;
  const edit = button("Edit", () => {
    text.value = said;
    typing();
  });
  paint(
    [
      ...(view.changed ? [line("Your files changed, so nothing was run. Here are the changes now.", "pb-bad")] : []),
      h("ul", {}, view.lines.map((l) => h("li", { class: l.problem ? "pb-bad" : "" },
        l.problem ? `Can't do this: ${l.text}` : l.undoable ? l.text : `${l.text} (no undo)`))),
    ],
    [apply, edit],
    blocked ? "Change what you typed, Esc to close" : "Enter to apply, Esc to close",
  );
  const label = (): void => {
    apply.textContent = more() ? "Show the rest" : "Apply";
    if (!blocked) keys.textContent = more() ? `${view.lines.length} changes, Enter to see the rest` : "Enter to apply, Esc to close";
  };
  body.scrollTop = 0;
  body.onscroll = (): void => { if (listed) label(); };
  label();
  listed = true;
  shown = performance.now();
  text.value = said;
  (blocked ? edit : apply).focus();
}

interface Speech { seq: number; state: "idle" | "listening" | "working" | "text" | "error"; text: string }

/** Speech goes into the field to be corrected; it is never sent from here. */
function heard(s: Speech): void {
  if (s.seq <= heardUpTo) return;
  heardUpTo = s.seq;
  speech = s.state === "listening" || s.state === "working" ? s.state : "idle";
  text.readOnly = speech !== "idle" || thinking;
  const stop = (): void => void invoke("speech_cancel");
  if (s.state === "listening") mic.replaceChildren(h("p", {}, h("span", { class: "pb-mic", "aria-hidden": "true" }), "Listening… let go to stop"));
  else if (s.state === "working") mic.replaceChildren(line("Turning it into words…"), button("Cancel", stop));
  else if (s.state === "error") mic.replaceChildren(h("p", { class: "pb-bad", role: "alert" }, s.text));
  else mic.replaceChildren();
  if (s.state !== "text") return;
  // New words replace the sentence a list was made from, and close the list, as typing does.
  if (listed) {
    text.value = "";
    typing();
  }
  text.value = [text.value.trim(), s.text].filter(Boolean).join(" ").slice(0, text.maxLength);
  text.focus();
  text.setSelectionRange(text.value.length, text.value.length);
}

// Capture: before a focused button takes the key.
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    e.preventDefault();
    if (speech !== "idle") return void invoke("speech_cancel");
    return thinking ? cancel() : void close();
  }
  // Nothing is sent or applied while the microphone is open or the words are on their way.
  if (speech !== "idle" && e.key === "Enter" && !mic.contains(e.target as Node)) {
    e.preventDefault();
    e.stopPropagation();
  }
  if ((e.key === "Enter" || e.key === " ") && (e.repeat || (listed && performance.now() - shown < 300))) {
    e.preventDefault();
    e.stopPropagation();
  }
}, true);
// A list for other words than the ones in the field must not be applied.
text.addEventListener("input", () => {
  mic.replaceChildren();
  if (listed) typing();
});
text.addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  if (listed) (acts.firstElementChild as HTMLButtonElement | null)?.click();
  else void ask();
});

typing();
// Fails where there is no speech (Linux).
void window.__TAURI__.event.listen<Speech>("speech", (e) => heard(e.payload));
void invoke<Speech>("speech_state").then(heard, () => undefined);
