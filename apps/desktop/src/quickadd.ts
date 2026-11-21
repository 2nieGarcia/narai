// Quick-add window: type a task, pick a bucket, Enter. Escape closes it.
import "./theme.js";

const text = document.getElementById("text") as HTMLInputElement;
const select = document.getElementById("bucket") as HTMLSelectElement;
const invoke = <T>(cmd: string, args?: Record<string, unknown>) => window.__TAURI__.core.invoke<T>(cmd, args);
const close = () => window.__TAURI__.window.getCurrentWindow().close();

void invoke<{ last_bucket: string; buckets: string[] }>("quickadd_state").then((s) => {
  for (const b of ["", ...s.buckets]) select.add(new Option(b || "Tasks", b));
  // A bucket deleted since last time falls back to the root "Tasks".
  select.value = s.buckets.includes(s.last_bucket) ? s.last_bucket : "";
  text.focus();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void close();
});
let saving = false;
text.addEventListener("keydown", async (e) => {
  if (e.key !== "Enter" || saving || !text.value.trim()) return;
  saving = true;
  text.setCustomValidity("");
  try {
    await invoke("add_task", { text: text.value.trim(), due: null, bucket: select.value || null });
    await invoke("quickadd_done", { bucket: select.value });
  } catch (err) {
    // Keep what was typed; show why it failed.
    text.title = String(err);
    text.setCustomValidity(String(err));
    text.reportValidity();
  } finally {
    saving = false;
  }
});
