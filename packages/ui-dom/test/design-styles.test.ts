// The app stylesheet against the design system's own stylesheet (F-UI-17): every `.vd-*` rule of the design sheet exists in `viewdocs.css` with every one of its
// declarations. The app may add declarations the design leaves out (layout and positioning the placeholders do not need); it may never lack one, so the look
// the design shows (tabs, toasts, confirm dialogs, bars, menus) cannot drift unnoticed.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/** Rules by selector (with its `@media` or `@supports` prefix) and the declarations they set, as `property:value` without spaces. */
type RuleMap = Map<string, Set<string>>;

/** Parses a stylesheet: nested blocks of `@media` and `@supports` prefix their rules; `@keyframes` count as one rule; comments are ignored. */
function parseRules(css: string, prefix = "", into: RuleMap = new Map()): RuleMap {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, "");
  let i = 0;
  // Read one `head { body }` block at a time, matching braces so nested at-rules work
  while (i < text.length) {
    const open = text.indexOf("{", i);
    if (open < 0) break;
    let depth = 1;
    let close = open + 1;
    for (; close < text.length && depth > 0; close++) depth += text[close] === "{" ? 1 : text[close] === "}" ? -1 : 0;
    // The head is the selector list or the at-rule; the body is what the braces hold
    const head = text.slice(i, open).trim();
    const body = text.slice(open + 1, close - 1);
    // At-rules with rules inside recurse; keyframes are kept whole; every other head is a comma-separated selector list
    if (head.startsWith("@media") || head.startsWith("@supports")) parseRules(body, `${prefix}${head} `, into);
    else if (head.startsWith("@keyframes")) into.set(`${prefix}${head}`, new Set([body.replace(/\s+/g, "")]));
    else for (const selector of head.split(",")) addDeclarations(into, `${prefix}${selector.trim().replace(/\s+/g, " ")}`, body);
    i = close;
  }
  return into;
}

/** Adds the declarations of a rule body to a selector (a selector set in several places is the union of them). */
function addDeclarations(into: RuleMap, key: string, body: string): void {
  // Declarations are split at `;` and stripped of spaces so spelling does not matter
  const set = into.get(key) ?? new Set<string>();
  for (const part of body.split(";")) if (part.trim() !== "") set.add(part.replace(/\s+/g, ""));
  into.set(key, set);
}

describe("the app stylesheet follows the design system", () => {
  it("[F-UI-17] contains every .vd-* rule of the design sheet with all of its declarations", () => {
    // 1. The design file holds its stylesheet in one <style> block; the app's is a plain file
    const html = readFileSync(join(import.meta.dirname, "../../../docs/design/viewdocs-design-system.html"), "utf8");
    const designCss = /<style[^>]*>([\s\S]*?)<\/style>/.exec(html)?.[1] ?? "";
    const design = parseRules(designCss);
    const app = parseRules(readFileSync(join(import.meta.dirname, "../src/styles/viewdocs.css"), "utf8"));
    // 2. Only the component rules count (the design page's own layout classes are not part of the app)
    const wanted = [...design.keys()].filter((key) => key.includes(".vd-"));
    expect(wanted.length, "the design sheet was read").toBeGreaterThan(150);
    // 3. Each design rule is in the app, and no declaration of it is missing
    const missingRules = wanted.filter((key) => !app.has(key));
    const missingDeclarations = wanted.filter((key) => app.has(key)).flatMap((key) => [...(design.get(key) ?? [])].filter((d) => !app.get(key)?.has(d)).map((d) => `${key} { ${d} }`));
    expect(missingRules, "rules the design has and the app lacks").toEqual([]);
    expect(missingDeclarations, "declarations the design has and the app lacks").toEqual([]);
  });

  it("[F-UI-17] the three newer components are in the design sheet and in the app: document tabs, notification toast, confirm dialog", () => {
    // The rules that make each one what it is: the tab strip and tab, the toast with its countdown bar, the dialog badge and subject box
    const design = parseRules(/<style[^>]*>([\s\S]*?)<\/style>/.exec(readFileSync(join(import.meta.dirname, "../../../docs/design/viewdocs-design-system.html"), "utf8"))?.[1] ?? "");
    const app = parseRules(readFileSync(join(import.meta.dirname, "../src/styles/viewdocs.css"), "utf8"));
    for (const selector of [".vd-tabstrip", ".vd-doctab", ".vd-doctab.is-active", ".vd-toast", ".vd-toast__bar", ".vd-modal__badge", ".vd-modal__detail"]) {
      expect(design.has(selector), `${selector} in the design`).toBe(true);
      expect(app.has(selector), `${selector} in the app`).toBe(true);
    }
  });
});
