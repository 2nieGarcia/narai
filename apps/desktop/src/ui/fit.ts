// Dashboard cards never scroll (#55): a list shows the rows that fit plus a "+N more" button that opens
// the card in a pop-out, and the consistency grid shrinks its cells. The tasks card is left alone.
import { render, view } from "../app.js";
import type { CardId } from "../types.js";

const TILES = '#board .grid-stack-item:not([gs-id="tasks"]) > .grid-stack-item-content > .tile';
let watcher: ResizeObserver | null = null;
let queued = 0;

const px = (v: string): number => parseFloat(v) || 0;

function fitList(tile: HTMLElement, list: HTMLElement): void {
  const kids = [...list.children].filter((k): k is HTMLElement => k instanceof HTMLElement);
  const over = (): boolean => tile.scrollHeight > tile.clientHeight + 1;
  let shown = kids.length;
  while (over() && shown > 0) kids[--shown]?.classList.add("fit-hid");
  if (shown === kids.length) return;
  const id = tile.closest<HTMLElement>("[gs-id]")?.getAttribute("gs-id") as CardId | null;
  const more = document.createElement(list.tagName === "UL" ? "li" : "div");
  const btn = document.createElement("button");
  btn.className = "btn ghost sm fit-more";
  btn.onclick = () => {
    view.expand = id;
    render();
  };
  more.className = "fit-more-row";
  more.append(btn);
  list.append(more);
  // The button needs room too: give up rows until it fits.
  btn.textContent = `+${kids.length - shown} more`;
  while (over() && shown > 0) {
    kids[--shown]?.classList.add("fit-hid");
    btn.textContent = `+${kids.length - shown} more`;
  }
}

/** Pick the largest cell size at which every week fits the card's width and height (4 to 24 px). */
function fitCells(tile: HTMLElement): void {
  const gh = tile.querySelector<HTMLElement>(".gh");
  if (!gh) return;
  const weeks = Number(gh.dataset.weeks) || 12;
  const gap = 3;
  gh.style.setProperty("--cell", "4px"); // measure the rest of the card with the smallest grid
  const cs = getComputedStyle(tile);
  const t = tile.getBoundingClientRect();
  const g = gh.getBoundingClientRect();
  const shown = [...tile.children].filter((c) => c.getClientRects().length); // a display:none child has no box
  const last = shown[shown.length - 1]?.getBoundingClientRect().bottom ?? g.bottom;
  const below = Math.max(0, last - g.bottom);
  const freeH = t.height - (g.top - t.top) - below - px(cs.paddingBottom) - px(cs.borderBottomWidth);
  const freeW = tile.clientWidth - px(cs.paddingLeft) - px(cs.paddingRight);
  const labelW = [...gh.querySelectorAll<HTMLElement>(".dlabel")].reduce((m, e) => Math.max(m, e.offsetWidth), 0);
  const byH = (freeH - 16 - gap * 7) / 7;
  const byW = (freeW - labelW - gap * weeks) / weeks;
  const cell = Math.max(4, Math.min(24, Math.floor(Math.min(byH, byW))));
  gh.style.setProperty("--cell", `${cell}px`);
}

/** Fit every dashboard card (but tasks) to its size. Idempotent: it undoes its own work first. */
export function fitCards(): void {
  for (const tile of document.querySelectorAll<HTMLElement>(TILES)) {
    tile.querySelectorAll(".fit-more-row").forEach((n) => n.remove());
    tile.querySelectorAll(".fit-hid").forEach((n) => n.classList.remove("fit-hid"));
    const list = tile.querySelector<HTMLElement>("[data-fit]");
    if (list) fitList(tile, list);
    fitCells(tile);
  }
}

/** Refit when a card changes size. render() replaces the DOM, so call this after each render. */
export function watchCards(): void {
  watcher?.disconnect();
  watcher = new ResizeObserver(() => {
    cancelAnimationFrame(queued);
    queued = requestAnimationFrame(fitCards);
  });
  document.querySelectorAll(TILES).forEach((t) => watcher?.observe(t));
}
