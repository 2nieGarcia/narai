// Phase 3 of issue #30: replace the body with the real tile (port from the prototype's consistencyTile).
// Keep the section's class and aria-label: the reveal, scroll anchoring and tile CSS key off them.
import { h } from "../ui/dom.js";
import type { TodayScreen } from "../types.js";

export function consistencyTile(_s: TodayScreen): HTMLElement {
  return h("section", { class: "tile col-cons", "aria-label": "Consistency" },
    h("div", { class: "tile-head" }, h("span", { class: "tile-title" }, "Consistency")));
}
