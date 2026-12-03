// Motion: FLIP moves, scroll reveals, ripples, digit rolls, fold animation, scroll effects.
// Web Animations, no library. The level comes from <html data-motion> (set by theme.ts).
import { h } from "./dom.js";

export type MotionLevel = "full" | "subtle" | "off";
export const motion = (): MotionLevel => (document.documentElement.dataset.motion as MotionLevel | undefined) ?? "full";
export const EASE = "cubic-bezier(.16,1,.3,1)";
export const SPRING = "cubic-bezier(.34,1.56,.64,1)";

interface Snap {
  rect?: DOMRect;
  node?: HTMLElement;
  seg?: { l: number; w: number } | null;
}

/** Where a moved item should fly from instead of its old spot (e.g. the drag ghost). */
export const flipFrom = new Map<string, DOMRect>();
let firstPaint = true;
const FLIP_SEL = "[data-flip], .trow[data-id], .tcard[data-id], summary[data-drop-group]";
const flipKey = (n: HTMLElement): string | null =>
  n.dataset.flip || (n.matches(".trow[data-id], .tcard[data-id]") ? "t:" + n.dataset.id : n.matches("summary[data-drop-group]") ? "s:" + n.dataset.dropGroup : null);

export function flipSnapshot(): Map<string, Snap> {
  const snap = new Map<string, Snap>();
  if (motion() === "off") {
    flipFrom.clear();
    return snap;
  }
  document.querySelectorAll<HTMLElement>(FLIP_SEL).forEach((n) => {
    const k = flipKey(n);
    if (!k || snap.has(k) || n.closest(".drag-ghost, .exit-ghost")) return;
    snap.set(k, { rect: n.getBoundingClientRect(), node: n, seg: n.classList.contains("seg-ind") ? { l: n.offsetLeft, w: n.offsetWidth } : null });
  });
  for (const [k, rect] of flipFrom) snap.set(k, { ...(snap.get(k) ?? {}), rect });
  flipFrom.clear();
  return snap;
}

/** Keys allowed to glide on the next paint: the item the user just moved. Everything else snaps. */
export const flipOnly = new Set<string>();
/** Set by a switch (view, grouping, filter, sort): the next paint crossfades this part instead. */
let swapSel: string | null = null;
/** Ask for the next render to crossfade `sel` instead of flying items around. The caller renders. */
export const requestSwap = (sel: string): void => {
  swapSel = sel;
};

function flipPlay(snap: Map<string, Snap>): void {
  const m = motion();
  const only = new Set(flipOnly);
  flipOnly.clear();
  const swap = swapSel;
  swapSel = null;
  if (m === "off") return;
  const dur = m === "full" ? 420 : 220;
  document.querySelectorAll<HTMLElement>(".seg-ind").forEach((n) => {
    const old = snap.get(n.dataset.flip ?? "");
    if (old?.seg && (old.seg.l !== n.offsetLeft || old.seg.w !== n.offsetWidth)) n.animate([{ left: `${old.seg.l}px`, width: `${old.seg.w}px` }, { left: `${n.offsetLeft}px`, width: `${n.offsetWidth}px` }], { duration: dur, easing: SPRING });
  });
  if (swap) {
    document.querySelectorAll(swap).forEach((n) => n.animate([{ opacity: 0.25, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], { duration: dur, easing: EASE }));
    return;
  }
  if (!snap.size) return;
  const seen = new Set<string>();
  const fresh: HTMLElement[] = [];
  document.querySelectorAll<HTMLElement>(FLIP_SEL).forEach((n) => {
    const k = flipKey(n);
    if (!k || seen.has(k) || n.classList.contains("seg-ind")) return;
    const r = n.getBoundingClientRect();
    if (!r.width) return; // hidden (a closed fold): counts as gone below
    seen.add(k);
    const old = snap.get(k);
    if (old?.rect?.width) {
      if (!only.has(k)) return;
      const dx = old.rect.left - r.left;
      const dy = old.rect.top - r.top;
      if (Math.abs(dx) + Math.abs(dy) > 1) n.animate([{ transform: `translate(${dx}px, ${dy}px)`, boxShadow: "var(--pop)" }, { transform: "none", boxShadow: "none" }], { duration: dur, easing: EASE });
    } else if (!firstPaint && !n.dataset.noenter) fresh.push(n);
  });
  // A segmented highlight is rebuilt every paint and slides above; it never leaves, so it gets no exit ghost.
  const gone = [...snap].filter(([k, v]) => !seen.has(k) && v.node && v.rect?.width && !v.node.classList.contains("seg-ind"));
  // Many arrivals or departures at once is a rearrangement, not an edit: stay still.
  if (fresh.length + gone.length > 6) return;
  fresh.forEach((n) => n.animate([{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], { duration: dur, easing: EASE, fill: "backwards" }));
  for (const [, { rect, node }] of gone) {
    if (!rect || !node) continue;
    const c = node.cloneNode(true) as HTMLElement;
    c.classList.add("exit-ghost");
    c.removeAttribute("data-flip");
    Object.assign(c.style, { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` });
    document.body.append(c);
    const out = node.dataset.exit === "slide" ? "translateX(40px)" : "scale(.97)";
    c.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: out }], { duration: dur * 0.6, easing: "cubic-bezier(.4,0,1,1)", fill: "forwards" }).onfinish = () => c.remove();
  }
}

/** The pressed state of every segmented control, as one sliding highlight. */
export function layoutSegs(): void {
  document.querySelectorAll<HTMLElement>(".seg").forEach((seg) => {
    const on = seg.querySelector<HTMLElement>(":scope > button[aria-pressed='true']");
    let ind = seg.querySelector<HTMLElement>(":scope > .seg-ind");
    if (!on) {
      ind?.remove();
      return;
    }
    if (!ind) {
      ind = h("span", { class: "seg-ind", "aria-hidden": "true" });
      seg.prepend(ind);
    }
    ind.dataset.flip = "seg:" + [...seg.querySelectorAll(":scope > button")].map((b) => b.textContent).join("|");
    ind.style.left = `${on.offsetLeft}px`;
    ind.style.width = `${on.offsetWidth}px`;
  });
}

/** Clock text where only the characters that changed roll in. */
export function setDigits(el: HTMLElement | null, text: string): void {
  if (!el) return;
  if (motion() !== "full") {
    if (el.textContent !== text) el.textContent = text;
    return;
  }
  if (el.childElementCount !== text.length || !el.firstElementChild?.classList.contains("dg")) {
    el.replaceChildren(...[...text].map((c) => h("span", { class: "dg" }, c)));
    return;
  }
  [...text].forEach((c, i) => {
    const d = el.children[i];
    if (!d || d.textContent === c) return;
    d.textContent = c;
    d.animate([{ transform: "translateY(-40%)", opacity: 0.1, filter: "blur(2px)" }, { transform: "none", opacity: 1, filter: "blur(0)" }], { duration: 280, easing: EASE });
  });
}

// Tiles reveal once, as they scroll into view; their numbers, chart and grid play in with them.
const revealed = new Set<string>();
let revealIO: IntersectionObserver | null = null;
function setupReveal(): void {
  const tiles = [...document.querySelectorAll<HTMLElement>("#board .tile")];
  revealIO?.disconnect();
  if (motion() !== "full") {
    tiles.forEach((t) => revealed.add(t.getAttribute("aria-label") ?? ""));
    return;
  }
  let batch = 0;
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      const t = e.target as HTMLElement;
      io.unobserve(t);
      const key = t.getAttribute("aria-label") ?? "";
      if (revealed.has(key)) continue;
      revealed.add(key);
      revealTile(t, batch++ * 90);
    }
    setTimeout(() => (batch = 0), 250);
  }, { threshold: 0.12 });
  revealIO = io;
  tiles.forEach((t) => {
    if (!revealed.has(t.getAttribute("aria-label") ?? "")) {
      t.classList.add("pre");
      io.observe(t);
    }
  });
}
function revealTile(t: HTMLElement, delay: number): void {
  t.classList.remove("pre");
  t.animate([{ opacity: 0, transform: "translateY(32px) scale(.985)", filter: "blur(8px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], { duration: 820, delay, easing: EASE, fill: "backwards" });
  t.querySelectorAll<HTMLElement>("[data-count]").forEach((n) => countUp(n, delay + 200));
  t.querySelector("path.line")?.animate([{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], { duration: 1500, delay: delay + 250, easing: "cubic-bezier(.65,0,.35,1)", fill: "backwards" });
  t.querySelector("path.area")?.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700, delay: delay + 1300, fill: "backwards" });
  t.querySelectorAll(".gh > *").forEach((c, i) => {
    if (c.classList.contains("c")) c.animate([{ opacity: 0, transform: "scale(.2)" }, { opacity: 1, transform: "none" }], { duration: 460, delay: delay + 150 + Math.floor(i / 8) * 16 + (i % 8) * 12, easing: SPRING, fill: "backwards" });
  });
  t.querySelectorAll(".hb > i").forEach((b, i) => b.animate([{ transform: "scaleX(0)" }, { transform: "none" }], { duration: 900, delay: delay + 250 + i * 70, easing: EASE, fill: "backwards" }));
  t.querySelectorAll(".dots i").forEach((d, i) => d.animate([{ transform: "scale(0)" }, { transform: "none" }], { duration: 380, delay: delay + 200 + i * 14, easing: SPRING, fill: "backwards" }));
  t.querySelectorAll(".row, .trow, .sess").forEach((r, i) => {
    if (i < 14) r.animate([{ opacity: 0, transform: "translateY(10px)" }, { opacity: 1, transform: "none" }], { duration: 520, delay: delay + 160 + i * 45, easing: EASE, fill: "backwards" });
  });
}
function countUp(n: HTMLElement, delay: number): void {
  const final = n.textContent ?? "";
  const nums = final.match(/\d+/g);
  if (!nums) return;
  const start = performance.now() + delay;
  n.textContent = final.replace(/\d+/g, "0");
  const step = (now: number): void => {
    const p = Math.min(1, Math.max(0, (now - start) / 1100));
    const e = 1 - Math.pow(1 - p, 4);
    let i = 0;
    n.textContent = final.replace(/\d+/g, () => String(Math.round(Number(nums[i++]) * e)));
    if (p < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

// Press feedback: a ripple from the pointer, and a spring pop on the button the next paint draws.
let lastPress: { key: string; x: number; y: number; at: number } | null = null;
const pressKey = (b: HTMLElement): string => b.getAttribute("aria-label") || (b.textContent ?? "").trim();
document.addEventListener("pointerdown", (e) => {
  if (motion() !== "full" || e.button !== 0) return;
  const b = (e.target as Element).closest<HTMLButtonElement>(".btn, .seg button, .pb, .quick button, .newrow, .menu-item, .addcol, .sw, .bgt, .tname");
  if (!b || b.disabled) return;
  const r = b.getBoundingClientRect();
  lastPress = { key: pressKey(b), x: r.left + r.width / 2, y: r.top + r.height / 2, at: performance.now() };
  if (b.matches(".tname, .sw, .bgt")) return;
  const size = Math.max(r.width, r.height) * 2.4;
  const s = h("span", { class: "ripple", style: `width:${size}px;height:${size}px;left:${e.clientX - r.left - size / 2}px;top:${e.clientY - r.top - size / 2}px` });
  b.append(s);
  s.animate([{ transform: "scale(0)", opacity: 0.28 }, { transform: "scale(1)", opacity: 0 }], { duration: 700, easing: EASE }).onfinish = () => s.remove();
}, true);
function popPressed(): void {
  if (!lastPress || performance.now() - lastPress.at > 800 || motion() !== "full") return;
  const { key, x, y } = lastPress;
  lastPress = null;
  let best: HTMLElement | null = null;
  let bestD = Infinity;
  document.querySelectorAll<HTMLElement>("button").forEach((b) => {
    if (pressKey(b) !== key) return;
    const r = b.getBoundingClientRect();
    const d = Math.hypot(r.left + r.width / 2 - x, r.top + r.height / 2 - y);
    if (d < bestD) {
      best = b;
      bestD = d;
    }
  });
  if (best && bestD < 160) (best as HTMLElement).animate([{ transform: "scale(.93)" }, { transform: "none" }], { duration: 520, easing: SPRING });
}

/** A ticked habit: the box pops, a ring bursts, the strike-through draws across. */
function pulse(row: HTMLElement): void {
  row.querySelector(".check i")?.animate([{ transform: "scale(.5)" }, { transform: "scale(1.2)" }, { transform: "none" }], { duration: 460, easing: EASE });
  if (motion() === "full") {
    const ring = h("span", { class: "burst" });
    row.querySelector(".check")?.append(ring);
    ring.animate([{ transform: "scale(.5)", opacity: 0.7 }, { transform: "scale(2.4)", opacity: 0 }], { duration: 620, easing: EASE }).onfinish = () => ring.remove();
  }
  if (row.classList.contains("done")) row.querySelector(".name")?.animate([{ backgroundSize: "0% 1.5px" }, { backgroundSize: "100% 1.5px" }], { duration: 480, delay: 120, easing: EASE, fill: "backwards" });
}
let pendingPulse: string | null = null;
/** The `data-flip` key of the row to pulse on the next paint. */
export const requestPulse = (key: string): void => {
  pendingPulse = key;
};
let pendingCalDir = 0;
/** Slide the month grid in from this side on the next paint (phase 3 calendar). */
export const requestCalSlide = (dir: number): void => {
  pendingCalDir = dir;
};

// Folds open and close by height instead of snapping.
document.addEventListener("click", (e) => {
  const sum = (e.target as Element).closest<HTMLElement>("details.fold > summary");
  if (!sum || e.defaultPrevented || motion() === "off" || (e.target as Element).closest(".btn, input, .btools")) return;
  const d = sum.parentElement as HTMLDetailsElement;
  const kids = [...d.children].filter((c): c is HTMLElement => c !== sum && c instanceof HTMLElement);
  e.preventDefault();
  if (d.open) {
    if (!kids.length) {
      d.open = false;
      return;
    }
    kids.forEach((c, i) => {
      c.style.overflow = "hidden";
      const a = c.animate([{ height: `${c.offsetHeight}px`, opacity: 1 }, { height: "0px", opacity: 0 }], { duration: 260, easing: EASE });
      if (i === kids.length - 1) {
        a.onfinish = () => {
          kids.forEach((k) => (k.style.overflow = ""));
          d.open = false;
        };
      }
    });
  } else {
    d.open = true;
    kids.forEach((c) => {
      c.style.overflow = "hidden";
      c.animate([{ height: "0px", opacity: 0 }, { height: `${c.offsetHeight}px`, opacity: 1 }], { duration: 380, easing: EASE }).onfinish = () => (c.style.overflow = "");
    });
  }
});

// Scroll: the header turns to glass with a mini clock, and the big clock eases back as it leaves.
let scrollQueued = false;
addEventListener("scroll", () => {
  if (!scrollQueued) {
    scrollQueued = true;
    requestAnimationFrame(onScroll);
  }
}, { passive: true });
export function onScroll(): void {
  scrollQueued = false;
  document.querySelector(".top")?.classList.toggle("stuck", scrollY > 8);
  const hero = document.querySelector<HTMLElement>(".hero");
  const clock = document.getElementById("big-clock");
  if (!hero || !clock) return;
  const r = hero.getBoundingClientRect();
  document.body.classList.toggle("hero-out", r.bottom < 80);
  if (motion() !== "full") {
    clock.style.transform = "";
    clock.style.opacity = "";
    return;
  }
  const p = Math.min(1, Math.max(0, -r.top / (r.height * 0.85)));
  clock.style.transform = `translateY(${p * 28}px) scale(${1 - p * 0.12})`;
  clock.style.opacity = String(1 - p * 0.6);
}

/** The tile the user is working in: the one holding focus or the last press, else the top one on screen. */
let lastTarget: EventTarget | null = null;
document.addEventListener("pointerdown", (e) => (lastTarget = e.target), true);
document.addEventListener("keydown", (e) => (lastTarget = e.target), true);
export interface Anchor {
  key: string;
  top: number;
}
export function pickAnchor(): Anchor | null {
  const near = (n: unknown): HTMLElement | null => (n instanceof Element && n.isConnected ? n.closest<HTMLElement>("#board .tile") : null);
  const t = near(document.activeElement) ?? near(lastTarget) ?? [...document.querySelectorAll<HTMLElement>("#board .tile")].find((x) => x.getBoundingClientRect().bottom > 90);
  return t ? { key: t.getAttribute("aria-label") ?? "", top: t.getBoundingClientRect().top } : null;
}
export function keepAnchor(a: Anchor | null): void {
  if (!a) return;
  const t = document.querySelector(`#board .tile[aria-label="${CSS.escape(a.key)}"]`);
  const d = t ? t.getBoundingClientRect().top - a.top : 0;
  if (Math.abs(d) > 1) scrollBy(0, d);
}

/** Remember the sideways scroll of every board and column view; the returned function puts it back. */
export function keepSideways(): (opts?: { millerEnd?: boolean }) => void {
  const left = [...document.querySelectorAll<HTMLElement>(".board, .miller")].map((n) => n.scrollLeft);
  return (opts) => {
    document.querySelectorAll<HTMLElement>(".board, .miller").forEach((n, i) => {
      if (left[i]) n.scrollLeft = left[i];
    });
    const miller = document.querySelector<HTMLElement>(".miller");
    if (miller && opts?.millerEnd) miller.scrollLeft = miller.scrollWidth;
  };
}

/** Everything that runs after a render has painted. */
export function afterRender(snap: Map<string, Snap>): void {
  flipPlay(snap);
  firstPaint = false;
  const m = motion();
  if (pendingPulse) {
    const row = document.querySelector<HTMLElement>(`[data-flip="${CSS.escape(pendingPulse)}"]`);
    pendingPulse = null;
    if (row && m !== "off") pulse(row);
  }
  if (pendingCalDir) {
    const g = document.querySelector(".month .cal-grid");
    if (g && m !== "off") g.animate([{ opacity: 0, transform: `translateX(${pendingCalDir * 26}px)` }, { opacity: 1, transform: "none" }], { duration: 340, easing: EASE });
    pendingCalDir = 0;
  }
  popPressed();
  setupReveal();
  onScroll();
}
