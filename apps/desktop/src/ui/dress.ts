import { setAccent } from "../theme.js";
import type { Look, StyleId } from "./backgrounds.js";

/** Put a look's colours on `el`: a small window's <html>, or a preview in Settings. */
export function dress(el: HTMLElement, l: Look, s: StyleId, accent: string): void {
  el.classList.add("skin");
  el.dataset.style = s;
  el.dataset.mode = l.dark ? "dark" : "light";
  el.toggleAttribute("data-clear", l.clear);
  el.style.setProperty("--tint", l.tint);
  el.style.setProperty("--haze", l.colours[1] ?? l.tint);
  setAccent(el, accent === "painting" ? l.accent : accent, !l.dark);
}
