import { parseTheme, type Theme } from "../slides/theme.js";

/** Office default colour scheme, used for charts without a theme of their own. */
export const slidesThemeDefault = (): Theme => parseTheme(undefined, undefined);
