// What the small windows can look like: six styles, thirteen backgrounds, and the colours each brings.
// The same ids are listed in src-tauri/src/main.rs, which stores the choice.
import { h } from "./dom.js";
import { PAINTINGS, paintingOf } from "./paintings.js";
import type { SkyShape } from "./sky.js";

export type WinId = "timer" | "pill" | "now" | "quick" | "drift" | "count";
export const WINDOWS: [WinId, string][] = [["timer", "Pop-out timer"], ["pill", "Pill"], ["now", "Now window"], ["quick", "Quick add"], ["drift", "Drift card"], ["count", "Count pop-up"]];

export type StyleId = "sheet" | "pane" | "horizon" | "studio" | "fall" | "ink";
/** Id, name, and the background it comes with (the same as `STYLES` in main.rs). */
export const STYLES: [StyleId, string, string][] = [
  ["sheet", "Sheet", "follow"], ["pane", "Pane", "snowglass"], ["horizon", "Horizon", "follow"],
  ["studio", "Studio", "lights"], ["fall", "Snowfall", "snow"], ["ink", "Brush", "inkw"],
];

type Five = [string, string, string, string, string];
interface Background {
  label: string;
  /** The branch of the shader that draws it. */
  kind: number;
  snow?: boolean;
  /** The desktop shows through. */
  clear?: boolean;
  /** Always dark, whatever the mode. */
  dark?: boolean;
  /** Colours and tint for light and dark mode; without them the painting's tint is used. */
  colours?: [Five, Five];
  tint?: [string, string];
}
const PLAIN = 9;
const night = (c: Five, tint: string): Pick<Background, "dark" | "colours" | "tint"> => ({ dark: true, colours: [c, c], tint: [tint, tint] });
const EXTRA: Record<string, Background> = {
  glass: { label: "Clear glass", kind: 7, clear: true },
  snowglass: { label: "Snow on glass", kind: 7, clear: true, snow: true },
  frost: { label: "Frosted edge", kind: 8, clear: true },
  stars: { label: "Night sky", kind: 2, ...night(["#0a1130", "#1a2a5c", "#0d1430", "#060918", "#ffffff"], "#0a1026") },
  lights: { label: "Northern lights", kind: 3, ...night(["#061722", "#0b2b38", "#2b9c80", "#4668b8", "#03080d"], "#07161f") },
  inkw: { label: "Ink in water", kind: 5, colours: [["#e9ebed", "#dfe2e5", "#8b9097", "#5f656d", "#ffffff"], ["#14171c", "#1b1f26", "#4a535f", "#66707d", "#ffffff"]], tint: ["#eceef0", "#14171c"] },
  paper: { label: "Paper", kind: 6, colours: [["#eef0f2", "#dfe3e6", "#c6ccd1", "#ffffff", "#ffffff"], ["#1f2328", "#292e34", "#3a4047", "#14171a", "#ffffff"]], tint: ["#f1f3f4", "#1b1f23"] },
  plain: { label: "Plain", kind: PLAIN },
};
export const BACKGROUNDS: [string, string][] = [
  ["follow", "Same as Narai"],
  ...Object.entries(PAINTINGS).map(([id, p]): [string, string] => [id, p.label]),
  ...Object.entries(EXTRA).map(([id, b]): [string, string] => [id, b.label]),
];

/** Everything a window takes from its background. */
export interface Look {
  kind: number;
  colours: string[];
  tint: string;
  amp: number;
  snow: number;
  clear: boolean;
  dark: boolean;
  /** The accent that goes with it, when the accent follows the painting. */
  accent: string;
}

/** `seeThrough`: this system can blur the desktop behind a window. Without it, glass becomes a plain ground. */
export function lookOf(id: string, painting: string, light: boolean, seeThrough: boolean): Look {
  const extra = EXTRA[id];
  const p = extra || id === "follow" ? paintingOf(painting) : paintingOf(id);
  const dark = !!extra?.dark || !light;
  const i = dark ? 1 : 0;
  const tint = extra?.tint?.[i] ?? p.glass[i][0];
  const clear = !!extra?.clear && seeThrough;
  return {
    kind: !extra ? (p.range ? 10 : 0) : extra.clear && !clear ? PLAIN : extra.kind,
    colours: extra ? (extra.colours?.[i] ?? Array<string>(5).fill(clear || !extra.clear ? tint : "#ffffff")) : dark ? p.dark : p.light,
    tint, clear, dark,
    amp: extra ? 0.3 : p.amp,
    snow: (extra ? extra.snow : p.snow) ? 1 : 0,
    accent: p.accent[i],
  };
}

/** How each style lights its picture: where the hills start and how much tint lies over them. */
const SHAPE: Record<StyleId, [number, number]> = { sheet: [0.62, 0], pane: [0.5, 0.1], horizon: [0.3, 0.24], studio: [0.45, 0], fall: [0.3, 0.2], ink: [0.3, 0.35] };

/** `done`: the share of the session behind, 0-1. Horizon's hills and Snowfall's snow grow with it. */
export function shapeOf(style: StyleId, win: WinId, look: Look, done: number, height: number): SkyShape {
  const [horizon, veil] = SHAPE[style];
  const small = win === "pill" || win === "count";
  return {
    horizon: style === "horizon" && win === "timer" ? 0.1 + 0.34 * done : horizon,
    veil: look.kind === 6 || look.kind === PLAIN ? 0 : Math.min(0.8, veil + (!look.dark && veil ? 0.38 : 0) + (small ? 0.3 : 0)),
    snow: win === "timer" ? 1 : 0.4,
    bank: style !== "fall" ? 0 : win === "timer" ? 4 + height * 0.24 * done : small ? 4 : 13,
  };
}

/** Snow, mist, stars and ink move; paper and glass have nothing to move. */
export const moves = (look: Look): boolean => look.snow > 0 || ![6, 7, 8, PLAIN].includes(look.kind);

/** Every way a style can show how far a session is; the CSS keeps the one its style uses. */
export const progressMarks = (): HTMLElement =>
  h("div", { class: "w-prog", "aria-hidden": "true" },
    h("span", { class: "w-ring", html: '<svg viewBox="0 0 100 100"><circle cx="50" cy="50" r="46"/><circle class="arc" cx="50" cy="50" r="46" pathLength="100"/></svg>' }),
    h("b", { class: "w-bar" }),
    h("span", { class: "w-marks" }, Array.from({ length: 60 }, () => h("i"))));
