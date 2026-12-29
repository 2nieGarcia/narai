// Element builder and icons shared by every screen.

export type Child = Node | string | number | null | false | undefined | Child[];
/** Handlers get `any` so call sites can read `e.target.value` without casts. */
export type Props = {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  [k: `on${string}`]: (e: any) => void;
  [k: string]: unknown;
};

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props?: Props | null, ...kids: Child[]): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v == null || v === false) continue;
    if (k === "class") n.className = String(v);
    else if (k === "style") n.style.cssText = String(v);
    else if (k === "html") n.innerHTML = String(v);
    else if (k.startsWith("on") && typeof v === "function") n.addEventListener(k.slice(2), v as EventListener);
    else if (k in n && !k.startsWith("aria") && k !== "role" && k !== "list") (n as unknown as Record<string, unknown>)[k] = v;
    else n.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of (kids as Child[]).flat(Infinity as 1) as Exclude<Child, Child[]>[]) {
    if (c != null && c !== false && c !== "") n.append(typeof c === "number" ? String(c) : c);
  }
  return n;
}

export const P = {
  check: '<path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  keyboard: '<rect x="1.5" y="3.5" width="13" height="9" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M4 6.5h.01M6.7 6.5h.01M9.3 6.5h.01M12 6.5h.01M4.5 10h7" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>',
  edit: '<path d="M10.5 2.5l3 3L6 13H3v-3z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>',
  trash: '<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"/>',
  move: '<path d="M2.5 5h8M8 2.5L10.5 5 8 7.5M13.5 11h-8M8 8.5L5.5 11 8 13.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
  play: '<path d="M5 3.2v9.6L12.5 8z" fill="currentColor"/>',
  pause: '<path d="M5.5 3.5v9M10.5 3.5v9" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>',
  stop: '<rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor"/>',
  reset: '<path d="M3 8a5 5 0 1 0 1.6-3.7M3 2.5v3h3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>',
  minus: '<path d="M3 8h10" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  popout: '<rect x="1.8" y="3" width="12.4" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.5"/><rect x="7.5" y="7.5" width="4.8" height="3.6" rx="0.8" fill="currentColor"/>',
  layout: '<rect x="2" y="3" width="12" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M2 7.5h12M6.5 7.5V13" stroke="currentColor" stroke-width="1.5"/>',
  plus: '<path d="M8 3v10M3 8h10" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>',
  up: '<path d="M4 10l4-4 4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>',
  eye: '<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><circle cx="8" cy="8" r="2" fill="none" stroke="currentColor" stroke-width="1.5"/>',
  "eye-off": '<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><path d="M2.5 13.5l11-11" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>',
  chev: '<path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>',
  left: '<path d="M10 4L6 8l4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>',
  right: '<path d="M6 4l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>',
  gear: '<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>',
  cal: '<rect x="2.5" y="3.5" width="11" height="10" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M2.5 6.5h11M5.5 2v3M10.5 2v3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>',
  alert: '<path d="M8 4.5v4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="8" cy="11.8" r="1.1" fill="currentColor"/>',
  info: '<circle cx="8" cy="4.6" r="1.1" fill="currentColor"/><path d="M8 7.5v4.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  grip: '<g fill="currentColor"><circle cx="6" cy="3.5" r="1.25"/><circle cx="10" cy="3.5" r="1.25"/><circle cx="6" cy="8" r="1.25"/><circle cx="10" cy="8" r="1.25"/><circle cx="6" cy="12.5" r="1.25"/><circle cx="10" cy="12.5" r="1.25"/></g>',
  dots: '<g fill="currentColor"><circle cx="3.5" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="12.5" cy="8" r="1.4"/></g>',
  folderPlus: '<path d="M2 4.5V12.5h12V5.5H7.5L6 4H2z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/><path d="M8 7.3v3.6M6.2 9.1h3.6" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>',
  filter: '<path d="M2.5 3.5h11L9.3 8.6v4l-2.6 1.2V8.6z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>',
  folderFill: '<path d="M1.5 4.2A1.7 1.7 0 013.2 2.5h3l1.6 1.6h5A1.7 1.7 0 0114.5 5.8v5.5a1.7 1.7 0 01-1.7 1.7H3.2a1.7 1.7 0 01-1.7-1.7z" fill="currentColor"/>',
  link: '<path d="M6.5 9.5l3-3M7.2 4.6l1-1a2.6 2.6 0 013.7 3.7l-1.9 1.9M8.8 11.4l-1 1a2.6 2.6 0 01-3.7-3.7L6 6.8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>',
  folder: '<path d="M2 4.5V12.5h12V5.5H7.5L6 4H2z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>',
} as const;

export type IconName = keyof typeof P;

export const ic = (name: IconName, size = 16): HTMLElement =>
  h("span", { html: `<svg viewBox="0 0 16 16" width="${size}" height="${size}" aria-hidden="true">${P[name]}</svg>`, style: "display:inline-flex" });

/** The check mark inside a checkbox. */
export const checkSvg = `<svg viewBox="0 0 16 16">${P.check}</svg>`;

export const pad = (n: number): string => String(n).padStart(2, "0");
