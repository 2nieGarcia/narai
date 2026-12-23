// Copies the bundled fonts next to the UI (the app has no bundler and never loads anything from the web).
import { copyFileSync, mkdirSync } from "node:fs";

mkdirSync("ui/vendor", { recursive: true });
const onest = "node_modules/@fontsource-variable/onest";
const mincho = "node_modules/@fontsource/shippori-mincho-b1";
for (const [from, to] of [
  [`${onest}/files/onest-latin-wght-normal.woff2`, "onest-latin.woff2"],
  [`${onest}/files/onest-latin-ext-wght-normal.woff2`, "onest-latin-ext.woff2"],
  [`${onest}/files/onest-cyrillic-wght-normal.woff2`, "onest-cyrillic.woff2"],
  [`${onest}/LICENSE`, "onest-LICENSE.txt"],
  [`${mincho}/files/shippori-mincho-b1-latin-600-normal.woff2`, "mincho-latin.woff2"],
  [`${mincho}/LICENSE`, "mincho-LICENSE.txt"],
]) copyFileSync(from, `ui/vendor/${to}`);
