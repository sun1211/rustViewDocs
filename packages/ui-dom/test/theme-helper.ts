// Helper for the theme test: confirms the stylesheet only uses variables the theme defines (no hard-coded token names).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { themeVariables } from "../src/theme.js";

/** True when every `var(--x)` in the component stylesheet is defined by the theme (or is a local alias). */
export function applyThemeSource(): boolean {
  const css = readFileSync(join(import.meta.dirname, "../src/styles/viewdocs.css"), "utf8");
  const defined = new Set(Object.keys(themeVariables("light")));
  // Variables the stylesheet itself defines (e.g. --ratio) are allowed
  for (const m of css.matchAll(/(--[a-z0-9-]+)\s*:/g)) defined.add(m[1] ?? "");
  const used = [...css.matchAll(/var\((--[a-z0-9-]+)/g)].map((m) => m[1] ?? "");
  return used.every((name) => defined.has(name));
}
