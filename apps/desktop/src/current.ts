// "Now and next": the running lock-in's label and the first open tasks from the priority buckets.
// Placeholder look. Stays open until Escape.
import "./theme.js";

interface CurrentView {
  current: string | null;
  locked_in: boolean;
  next: { text: string; bucket: string }[];
}

const root = document.getElementById("current")!;

function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return window.__TAURI__.core.invoke<T>(cmd, args);
}

function line(cls: string, text: string): HTMLParagraphElement {
  const p = document.createElement("p");
  p.className = cls;
  p.textContent = text;
  return p;
}

async function load(): Promise<void> {
  const v = await invoke<CurrentView>("current_view");
  const now = v.locked_in ? `Now: ${v.current ?? "(no label)"}` : "No lock-in running";
  root.replaceChildren(
    line("", now),
    line("meta", "Next:"),
    ...(v.next.length > 0
      ? v.next.map((t) => line("", `${t.text} · ${t.bucket || "Tasks"}`))
      : [line("meta", "Nothing open in your priority buckets.")]),
  );
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void invoke("current_close");
});

window.__TAURI__.event.listen("focus-changed", () => void load());
window.__TAURI__.event.listen("focus-finished", () => void load());

void load();

export {};
