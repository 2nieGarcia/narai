// The look of every Narai window: read once on load, then followed live, so a change in
// Settings repaints the main screen, the pop-out timer and the drift card at once.

import type { StyleId, WinId } from "./ui/backgrounds.js";
import { paintingOf } from "./ui/paintings.js";

export interface Appearance {
  mode: "system" | "light" | "dark";
  painting: string;
  accent: string;
  motion: "system" | "full" | "subtle" | "off";
  window_style: StyleId;
  /** The background of each small window. */
  backgrounds: Record<WinId, string>;
  /** Windows can be see-through here. */
  see_through: boolean;
}

const light = window.matchMedia("(prefers-color-scheme: light)");
const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
let current: Appearance | null = null;
export const appearance = (): Appearance | null => current;

/** Relative luminance (WCAG) of "#rrggbb". */
function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const contrast = (a: number, b: number): number => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
/** `a` moved `t` of the way to `b`, both "#rrggbb". */
const mix = (a: string, b: string, t: number): string =>
  "#" + [1, 3, 5].map((i) => {
    const x = parseInt(a.slice(i, i + 2), 16);
    return Math.round(x + (parseInt(b.slice(i, i + 2), 16) - x) * t).toString(16).padStart(2, "0");
  }).join("");

/** The accent, darkened or lightened until text in it reads on a tinted card (WCAG 4.5:1). */
function readable(accent: string, light: boolean): string {
  const card = light ? "#ffffff" : "#27344c"; // the lightest dark card
  const under = luminance(mix(card, accent, 0.16));
  const page = luminance(light ? "#d3dbe4" : "#1a2338"); // glass over the hardest part of a painting
  for (let t = 0; t < 1; t += 0.04) {
    const c = mix(accent, light ? "#000000" : "#ffffff", t);
    if (Math.min(contrast(luminance(c), under), contrast(luminance(c), page)) >= 4.5) return c;
  }
  return light ? "#000000" : "#ffffff";
}

/** Set the accent ("#rrggbb" or "mono") and the text colours that go with it on `el`. */
export function setAccent(el: HTMLElement, choice: string, isLight: boolean): void {
  const accent = choice === "mono" ? (isLight ? "#1a1a19" : "#f2f1ec") : choice;
  el.style.setProperty("--accent", accent);
  el.style.setProperty("--accent-text", readable(accent, isLight));
  // White where it reads on a bold label (3:1), dark on the lighter accents.
  el.style.setProperty("--on-accent", contrast(1, luminance(accent)) >= 3 ? "#ffffff" : "#111111");
}

function apply(a: Appearance): void {
  current = a;
  const root = document.documentElement;
  const isLight = a.mode === "system" ? light.matches : a.mode === "light";
  root.dataset.mode = isLight ? "light" : "dark";
  root.dataset.painting = a.painting;
  setAccent(root, a.accent === "painting" ? paintingOf(a.painting).accent[isLight ? 0 : 1] : a.accent, isLight);
  root.dataset.motion = a.motion === "system" ? (reduced.matches ? "off" : "full") : a.motion;
  document.dispatchEvent(new Event("look")); // the painting repaints, on the page that has one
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
