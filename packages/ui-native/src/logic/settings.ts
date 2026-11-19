// What the settings sheet offers and says, without React: the choices per row and the wording of the bundled-fonts page.
import type { AppTheme, PageLayoutMode, PaperTheme } from "@viewdocs/core/domain";
import { t } from "../i18n.js";
import type { FontCredit } from "../screens/host.js";

/** The two app themes, in the order the segmented control shows them. */
export const THEME_CHOICES: readonly AppTheme[] = ["light", "dark"];

/** The page paper choices (Word and PDF pages): white, dark and sepia, as in the More menu. */
export const PAPER_CHOICES: readonly PaperTheme[] = ["light", "dark", "sepia"];

/** The page layouts the device can draw: a column or one page everywhere, a two-page spread only where it fits (a tablet). */
export function layoutChoices(tablet: boolean): readonly PageLayoutMode[] {
  // A phone is too narrow for a spread, and the paged screen would draw it as a column anyway
  if (tablet) return ["continuous", "single", "facing"];
  return ["continuous", "single"];
}

/** The layout the control should show as chosen: the one actually on screen. */
export function shownLayout(layout: PageLayoutMode, tablet: boolean): PageLayoutMode {
  // A spread saved on a tablet is drawn as a column on a phone, so that is the chip to mark (and one the control offers)
  if (layout === "facing" && !tablet) return "continuous";
  return layout;
}

/** The three lines the bundled-fonts page shows for a family. */
export interface FontLines {
  /** What the family is for. */
  readonly role: string;
  /** "4 styles". */
  readonly styles: string;
  /** "Licence OFL-1.1". */
  readonly licence: string;
}

/** Words for one bundled family, from the catalog (the credit holds data only, never text). */
export function describeFont(credit: FontCredit): FontLines {
  // A family that stands in for others names them; a symbol fallback (no substitutes) says what it is for
  const role = credit.substitutes.length > 0
    ? t("mobile.fonts.role-substitute", { names: credit.substitutes.join(", ") })
    : t("mobile.fonts.role-symbols");
  return { role, styles: t("mobile.fonts.styles", { count: credit.styles }), licence: t("mobile.fonts.licence", { licence: credit.licence }) };
}
