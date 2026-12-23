// The count pop-up: a counter's new count after a shortcut press, shown for a few seconds in a
// click-through window. Rust sends one payload per press; each restarts the fade in place.
import "./ui/small.js";

interface Count {
  name: string;
  count?: string;
  unit?: string | null;
  target?: string | null;
  error?: string | null;
}

declare global {
  interface Window {
    __COUNT__?: Count;
  }
}

const box = document.getElementById("cp")!;
const name = document.getElementById("cp-name")!;
const num = document.getElementById("cp-n")!;
const of = document.getElementById("cp-of")!;

function show(c: Count): void {
  box.classList.toggle("err", !!c.error);
  name.textContent = c.error ? (c.name ? `${c.name}: ${c.error}` : c.error) : c.name;
  num.textContent = c.error ? "" : (c.count ?? "");
  of.textContent = c.error ? "" : [c.target ? `of ${c.target}` : "", c.unit ?? ""].filter(Boolean).join(" ");
  // Remove, force a reflow, add: the only way to restart a CSS animation on a rapid press.
  for (const el of [box, num]) el.classList.remove(el === box ? "show" : "pulse");
  void box.offsetWidth;
  box.classList.add("show");
  num.classList.add("pulse");
}

if (window.__COUNT__) show(window.__COUNT__);
window.__TAURI__.event.listen<Count>("count", (e) => show(e.payload));
