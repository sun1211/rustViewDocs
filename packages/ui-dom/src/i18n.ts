// `t()`: looks up a message in the English catalogs and fills `{name}` placeholders and ICU plurals (convention §16).
// Document content (file names, sheet names, author) is never passed through here as a key, only as a parameter.
import errors from "@viewdocs/i18n/catalogs/en/errors.json" with { type: "json" };
import search from "@viewdocs/i18n/catalogs/en/search.json" with { type: "json" };
import ui from "@viewdocs/i18n/catalogs/en/ui.json" with { type: "json" };
import viewer from "@viewdocs/i18n/catalogs/en/viewer.json" with { type: "json" };
import warnings from "@viewdocs/i18n/catalogs/en/warnings.json" with { type: "json" };

/** Values a message can interpolate. */
export type MessageParams = Readonly<Record<string, string | number>>;

/** All messages by key; English is the source (more languages add catalogs, never code). */
const MESSAGES: Readonly<Record<string, string>> = { ...errors, ...ui, ...search, ...viewer, ...warnings };

/** Plural categories for English: exactly one is "one", everything else "other". */
const PLURALS = new Intl.PluralRules("en");

/** Matches `{count, plural, one {…} other {…}}` with one level of braces inside the branches. */
const PLURAL_PATTERN = /\{(\w+),\s*plural,\s*((?:\w+\s*\{[^{}]*\}\s*)+)\}/g;
/** Matches one `category {text}` branch of a plural. */
const BRANCH_PATTERN = /(\w+)\s*\{([^{}]*)\}/g;

/** Translates `key`. An unknown key returns the key itself so a missing string is visible, never blank. */
export function t(key: string, params: MessageParams = {}): string {
  const template = MESSAGES[key];
  if (template === undefined) return key;
  return format(template, params);
}

/** True when the catalogs contain `key` (tests use it to find typos). */
export function hasMessage(key: string): boolean {
  return Object.prototype.hasOwnProperty.call(MESSAGES, key);
}

/** All keys, for the catalog consistency test. */
export function messageKeys(): readonly string[] {
  return Object.keys(MESSAGES);
}

/** Fills plurals first (they contain `#`), then plain `{name}` placeholders. */
function format(template: string, params: MessageParams): string {
  // 1. Plurals: choose the branch for the number and replace `#` with it
  const withPlurals = template.replace(PLURAL_PATTERN, (_whole, name: string, branches: string) => {
    // Plural categories decide the branch; `#` stands for the number
    const count = Number(params[name] ?? 0);
    const category = PLURALS.select(count);
    const table = new Map<string, string>();
    for (const m of branches.matchAll(BRANCH_PATTERN)) table.set(m[1] ?? "", m[2] ?? "");
    return (table.get(category) ?? table.get("other") ?? "").replace(/#/g, String(count));
  });
  // 2. Simple placeholders; a missing parameter is left visible as `{name}`
  return withPlurals.replace(/\{(\w+)\}/g, (whole, name: string) => (name in params ? String(params[name]) : whole));
}
