// Theme objects built from @viewdocs/tokens (convention §16): the colours of one theme plus the shared spacing, radii, sizes and
// type styles as plain numbers. Components read them through `useTheme()`; nothing hard-codes a colour or a size.
import { BRAND_GRADIENT, COLORS, PAPER, RADIUS, SIZE, SPACE, TYPE, TYPE_TRACKING, type PaperName, type ThemeColors, type ThemeName } from "@viewdocs/tokens";

/** The user's theme choice: one of the two themes the product has. */
export type ThemePreference = "light" | "dark";

/** Smallest touch target on a phone (design "Mobile": 44 px). */
export const TOUCH_TARGET = 44;

/** One text style: size and line height in density-independent pixels plus weight. */
export interface TextStyleToken {
  readonly size: number;
  readonly line: number;
  readonly weight: "400" | "500";
  /** Letter spacing in density-independent pixels (the design's em value times the size); 0 for normal spacing. */
  readonly tracking: number;
}

/** Everything a component needs from the design system. */
export interface Theme {
  readonly name: ThemeName;
  readonly colors: ThemeColors;
  /** Spacing scale: `space[1]` = 4 … `space[6]` = 32. */
  readonly space: Readonly<Record<1 | 2 | 3 | 4 | 5 | 6, number>>;
  readonly radius: { readonly xs: number; readonly sm: number; readonly md: number; readonly lg: number; readonly xl: number; readonly pill: number };
  /** The brand gradient (rose, violet, sky) as colours and positions from 0 to 1, for the loading bar. */
  readonly gradient: { readonly colors: readonly string[]; readonly locations: readonly number[] };
  readonly size: { readonly topbar: number; readonly searchbar: number; readonly cellbar: number; readonly icon: number; readonly touch: number };
  readonly text: Readonly<Record<keyof typeof TYPE, TextStyleToken>>;
}

/** The theme to show: the saved choice, or, while none is saved yet (first launch), what the system prefers. */
export function resolveTheme(preference: ThemePreference | undefined, systemPrefersDark: boolean): ThemeName {
  // A saved choice always wins, whatever the system does later
  if (preference !== undefined) return preference;
  // Nothing saved: the system decides (the app then saves this answer, so it is asked only once)
  return systemPrefersDark ? "dark" : "light";
}

/** Builds the theme object for a theme name. */
export function createTheme(name: ThemeName): Theme {
  // 1. Colours differ per theme; everything else is shared
  const colors = COLORS[name];
  // 2. Token names carry the CSS spelling (`space-1`); components use plain numbers
  const text = {} as Record<keyof typeof TYPE, TextStyleToken>;
  for (const key of Object.keys(TYPE) as (keyof typeof TYPE)[]) {
    const s = TYPE[key];
    // The tracking is stored in em by the design; React Native wants density-independent pixels
    text[key] = { size: s.size, line: s.line, weight: s.weight === 500 ? "500" : "400", tracking: (TYPE_TRACKING[key] ?? 0) * s.size };
  }
  return {
    name,
    colors,
    space: { 1: SPACE["space-1"], 2: SPACE["space-2"], 3: SPACE["space-3"], 4: SPACE["space-4"], 5: SPACE["space-5"], 6: SPACE["space-6"] },
    radius: { xs: RADIUS["radius-xs"], sm: RADIUS["radius-sm"], md: RADIUS["radius-md"], lg: RADIUS["radius-lg"], xl: RADIUS["radius-xl"], pill: RADIUS["radius-pill"] },
    // The gradient stops name hue tokens, so the colours follow the theme; positions are percentages in the tokens
    gradient: { colors: BRAND_GRADIENT.stops.map((stop) => colors[stop.hue]), locations: BRAND_GRADIENT.stops.map((stop) => stop.at / 100) },
    size: { topbar: SIZE["topbar-h"], searchbar: SIZE["searchbar-h"], cellbar: SIZE["cellbar-h"], icon: SIZE.icon, touch: TOUCH_TARGET },
    text,
  };
}

/** Paper colours for a paper name (pages stay white in dark mode unless the user picks dark paper). */
export function paperColors(name: PaperName): { readonly paper: string; readonly ink: string } {
  return PAPER[name];
}
