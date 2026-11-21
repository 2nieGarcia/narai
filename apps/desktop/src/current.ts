// "Now" notepad: the running lock-in, then the next open tasks. Keyboard only: arrows move,
// Enter checks the task off, Escape (or the shortcut again) closes. Drag the header to move it.
import "./theme.js";

interface NextTask {
  text: string;
  bucket: string;
  line: number;
  raw_text: string;
}
interface CurrentView {
  current: string | null;
  locked_in: boolean;
  next: NextTask[];
}

const now = document.getElementById("now")!;
const list = document.getElementById("list")!;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);

let tasks: NextTask[] = [];
let sel = 0;

function paint(): void {
  sel = Math.min(sel, Math.max(tasks.length - 1, 0));
  list.replaceChildren(
    ...(tasks.length
      ? tasks.map((t, i) => {
          const li = document.createElement("li");
          li.setAttribute("role", "option");
          li.setAttribute("aria-selected", String(i === sel));
          li.className = i === sel ? "sel" : "";
          const where = document.createElement("small");
          where.textContent = t.bucket ? t.bucket.replaceAll("/", " › ") : "";
          li.append(`☐ ${t.text}`, where);
          return li;
        })
      : [Object.assign(document.createElement("li"), { className: "empty", textContent: "Nothing open. Nice." })]),
  );
  list.querySelector(".sel")?.scrollIntoView({ block: "nearest" });
}

async function load(): Promise<void> {
  try {
    const v = await invoke<CurrentView>("current_view");
    now.textContent = v.locked_in ? v.current ?? "Locked in" : "No lock-in running";
    now.classList.toggle("idle", !v.locked_in);
    tasks = v.next;
  } catch (err) {
    now.textContent = String(err);
    tasks = [];
  }
  paint();
}

document.addEventListener("keydown", async (e) => {
  if (e.key === "Escape") return void invoke("current_close");
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (tasks.length) sel = (sel + (e.key === "ArrowDown" ? 1 : -1) + tasks.length) % tasks.length;
    return paint();
  }
  const t = tasks[sel];
  if (e.key !== "Enter" || !t) return;
  try {
    // The window reloads on the focus-changed event the command sends.
    await invoke("current_done", { line: t.line, rawText: t.raw_text, bucket: t.bucket || null });
  } catch (err) {
    now.textContent = String(err);
  }
});

window.__TAURI__.event.listen("focus-changed", () => void load());
window.__TAURI__.event.listen("focus-finished", () => void load());

void load();

export {};
