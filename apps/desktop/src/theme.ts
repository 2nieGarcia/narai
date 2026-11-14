// The theme for every Keel window: read once on load, then followed live, so a change in
// Settings repaints the main screen, the pop-out timer and the drift card at once.
// "system" removes the attribute, which leaves style.css's Windows light/dark palette.

function apply(theme: string): void {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}

void window.__TAURI__.core.invoke<string>("theme").then(apply);
void window.__TAURI__.event.listen<string>("theme-changed", (e) => apply(e.payload));

export {};
