// Phase 2 of issue #30: replace the body with the real tile (port from the prototype's tasksTile).
// Keep the section's class and aria-label: the reveal, scroll anchoring and tile CSS key off them.
import { h } from "../ui/dom.js";
import type { TodayScreen } from "../types.js";

export function tasksTile(_s: TodayScreen): HTMLElement {
  return h("section", { class: "tile col-tasks", "aria-label": "Tasks" },
    h("div", { class: "tile-head" }, h("span", { class: "tile-title" }, "Tasks")));
}
