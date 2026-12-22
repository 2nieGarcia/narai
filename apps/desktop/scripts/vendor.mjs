// Copies the Gridstack browser build next to the UI (the app has no bundler).
import { copyFileSync, mkdirSync } from "node:fs";

mkdirSync("ui/vendor", { recursive: true });
for (const f of ["gridstack-all.js", "gridstack-all.js.LICENSE.txt", "gridstack.min.css"]) {
  copyFileSync(`node_modules/gridstack/dist/${f}`, `ui/vendor/${f}`);
}
