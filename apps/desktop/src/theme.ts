// The look of every Narai window: read once on load, then followed live, so a change in
// Settings repaints the main screen, the pop-out timer and the drift card at once.

interface Appearance {
  mode: "system" | "light" | "dark";
  background: string;
  accent: string;
  motion: "system" | "full" | "subtle" | "off";
}

const light = window.matchMedia("(prefers-color-scheme: light)");
const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
let current: Appearance | null = null;

/** Relative luminance (WCAG) of "#rrggbb". */
function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function apply(a: Appearance): void {
  current = a;
  const root = document.documentElement;
  const isLight = a.mode === "system" ? light.matches : a.mode === "light";
  root.dataset.mode = isLight ? "light" : "dark";
  root.dataset.bg = a.background;
  const accent = a.accent === "mono" ? (isLight ? "#1a1a19" : "#f2f1ec") : a.accent;
  root.style.setProperty("--accent", accent);
  root.style.setProperty("--on-accent", luminance(accent) > 0.45 ? "#111111" : "#ffffff");
  root.dataset.motion = a.motion === "system" ? (reduced.matches ? "off" : "full") : a.motion;
}

const redo = () => current && apply(current);
light.addEventListener("change", redo);
reduced.addEventListener("change", redo);

void window.__TAURI__.core.invoke<Appearance>("appearance").then(apply);
void window.__TAURI__.event.listen<Appearance>("appearance-changed", (e) => apply(e.payload));

// A scrollbar thumb shows while its box scrolls and fades 800 ms after (the CSS does the fade).
const fades = new WeakMap<Element, number>();
document.addEventListener("scroll", (e) => {
  const el = e.target instanceof Document ? document.documentElement : e.target;
  if (!(el instanceof Element)) return;
  el.classList.add("scrolling");
  clearTimeout(fades.get(el));
  fades.set(el, window.setTimeout(() => el.classList.remove("scrolling"), 800));
}, true);

export {};
