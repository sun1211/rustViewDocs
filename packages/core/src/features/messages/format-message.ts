// ICU-style message formatting shared by every UI (convention §16): `{name}` placeholders and
// `{count, plural, one {…} other {…}}`. Pure: the catalogs are data the UI package imports, never core.

/** Values a message can interpolate. */
export type MessageParams = Readonly<Record<string, string | number>>;

/** Picks a plural category for a number. */
export type PluralSelect = (count: number) => string;

/** Matches `{count, plural, one {…} other {…}}` with one level of braces inside the branches. */
const PLURAL_PATTERN = /\{(\w+),\s*plural,\s*((?:\w+\s*\{[^{}]*\}\s*)+)\}/g;
/** Matches one `category {text}` branch of a plural. */
const BRANCH_PATTERN = /(\w+)\s*\{([^{}]*)\}/g;

/** English plural rule, used when the runtime has no `Intl.PluralRules` (Hermes builds without Intl). */
function englishPlural(count: number): string {
  return count === 1 ? "one" : "other";
}

/** The plural selector for English: the platform's `Intl.PluralRules` when it exists, else the two-category rule. */
export function createEnglishPluralSelect(): PluralSelect {
  // 1. Prefer the platform: it is the source of truth for categories when more languages arrive
  try {
    const rules = new Intl.PluralRules("en");
    return (count) => rules.select(count);
  } catch {
    // 2. A runtime without Intl.PluralRules (or without Intl at all) falls back to the English rule
    return englishPlural;
  }
}

/** Fills plurals first (they contain `#`), then plain `{name}` placeholders; a missing parameter stays visible as `{name}`. */
export function formatMessage(template: string, params: MessageParams, select: PluralSelect): string {
  // 1. Plurals: choose the branch for the number and replace `#` with it
  const withPlurals = template.replace(PLURAL_PATTERN, (_whole, name: string, branches: string) => {
    // Collect the branches of the plural by category name, then pick the one for this number
    const count = Number(params[name] ?? 0);
    const category = select(count);
    const table = new Map<string, string>();
    for (const m of branches.matchAll(BRANCH_PATTERN)) table.set(m[1] ?? "", m[2] ?? "");
    return (table.get(category) ?? table.get("other") ?? "").replace(/#/g, String(count));
  });
  // 2. Simple placeholders
  return withPlurals.replace(/\{(\w+)\}/g, (whole, name: string) => (name in params ? String(params[name]) : whole));
}
