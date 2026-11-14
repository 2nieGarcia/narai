// The drift card: a small window on top of the distraction. Rust fills in the text and closes the
// card once the user answers, here or in the main window.
import "./theme.js";

declare global {
  interface Window {
    __DRIFT__?: string;
  }
}

const text = document.getElementById("text");
const back = document.getElementById("back");
if (text) text.textContent = window.__DRIFT__ ?? "You drifted. Back to work?";
back?.addEventListener("click", () => {
  void window.__TAURI__.core.invoke("focus_dismiss");
});
back?.focus();
