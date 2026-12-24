// The look shared by the six small windows: colours, style and moving background. Each page has one
// `.w` with a `canvas.w-bg`, and names itself with data-win on <html>.
import { appearance } from "../theme.js";
import { lookOf, moves, shapeOf, type Look, type StyleId, type WinId } from "./backgrounds.js";
import { dress } from "./dress.js";
import { drawSky } from "./sky.js";

const root = document.documentElement;
const win = root.dataset.win as WinId;
const canvas = document.querySelector<HTMLCanvasElement>("canvas.w-bg")!;
let look: Look | null = null;
let style: StyleId = "sheet";
let done = 0;
let time = 30;
let drawn = -1;

function draw(): void {
  if (!look) return;
  drawn = done;
  drawSky(canvas, look, shapeOf(style, win, look, done, canvas.clientHeight), time);
}

/** How much of the session is behind, 0-1. Redraws only when the picture would visibly change. */
export function progress(p: number): void {
  done = p;
  if (Math.abs(p - drawn) > 0.004) draw();
}

document.addEventListener("look", () => {
  const a = appearance();
  if (!a) return;
  look = lookOf(a.backgrounds[win] ?? "follow", a.painting, root.dataset.mode === "light", a.see_through);
  style = a.window_style;
  dress(root, look, style, a.accent);
  draw();
  play();
});
new ResizeObserver(draw).observe(canvas);
document.addEventListener("sky-lost", draw);

// The picture moves only while the window is in use or under the mouse: the pill and the timer are
// on screen all day, and a still picture costs the graphics card nothing.
let hover = false;
let running = false;
let last = 0;
const live = (): boolean => !!look && moves(look) && root.dataset.motion === "full" && !document.hidden && (hover || document.hasFocus());
function loop(ts: number): void {
  running = live();
  if (!running) return;
  requestAnimationFrame(loop);
  if (ts - last < 11.5) return; // 55 to 80 frames a second on any screen
  time += Math.min(0.1, (ts - last) / 1000);
  last = ts;
  draw();
}
function play(): void {
  if (running || !live()) return;
  running = true;
  last = performance.now();
  requestAnimationFrame(loop);
}
root.addEventListener("pointerenter", () => { hover = true; play(); });
root.addEventListener("pointerleave", () => { hover = false; });
addEventListener("focus", play);
document.addEventListener("visibilitychange", play);
