// `t()`: looks up a message in the English catalogs and fills `{name}` placeholders and ICU plurals (convention §16). Same
// catalogs and the same formatter (core's `formatMessage`) as ui-dom. Document content is only ever a parameter, never a key.
import { createEnglishPluralSelect, formatMessage, type MessageParams } from "@viewdocs/core/features";
import mobile from "@viewdocs/i18n/catalogs/en/mobile.json" with { type: "json" };
import errors from "@viewdocs/i18n/catalogs/en/errors.json" with { type: "json" };
import search from "@viewdocs/i18n/catalogs/en/search.json" with { type: "json" };
import ui from "@viewdocs/i18n/catalogs/en/ui.json" with { type: "json" };
import viewer from "@viewdocs/i18n/catalogs/en/viewer.json" with { type: "json" };
import warnings from "@viewdocs/i18n/catalogs/en/warnings.json" with { type: "json" };

export type { MessageParams };

/** All messages by key; English is the source (more languages add catalogs, never code). */
const MESSAGES: Readonly<Record<string, string>> = { ...errors, ...ui, ...search, ...viewer, ...warnings, ...mobile };

/** Plural categories for English. */
const SELECT = createEnglishPluralSelect();

/** Translates `key`. An unknown key returns the key itself so a missing string is visible, never blank. */
export function t(key: string, params: MessageParams = {}): string {
  const template = MESSAGES[key];
  if (template === undefined) return key;
  return formatMessage(template, params, SELECT);
}

/** All keys, for the catalog consistency test. */
export function messageKeys(): readonly string[] {
  return Object.keys(MESSAGES);
}
