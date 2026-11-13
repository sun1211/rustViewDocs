// Theme objects built from @viewdocs/tokens (convention §16): the colours of one theme plus the shared spacing, radii, sizes and
// type styles as plain numbers. Components read them through `useTheme()`; nothing hard-codes a colour or a size.
import { COLORS, PAPER, RADIUS, SIZE, SPACE, TYPE, type PaperName, type ThemeColors, type ThemeName } from "@viewdocs/tokens";

/** The user's theme choice: follow the system or force one. */
export type ThemePreference = "system" | "light" | "dark";

/** Smallest touch target on a phone (design "Mobile": 44 px). */
export const TOUCH_TARGET = 44;

/** One text style: size and line height in density-independent pixels plus weight. */
export interface TextStyleToken {
  readonly size: number;
  readonly line: number;
  readonly weight: "400" | "500";
}

/** Everything a component needs from the design system. */
export interface Theme {
  readonly name: ThemeName;
  readonly colors: ThemeColors;
  /** Spacing scale: `space[1]` = 4 … `space[6]` = 32. */
  readonly space: Readonly<Record<1 | 2 | 3 | 4 | 5 | 6, number>>;
  readonly radius: { readonly sm: number; readonly md: number; readonly lg: number; readonly pill: number };
  readonly size: { readonly topbar: number; readonly searchbar: number; readonly cellbar: number; readonly icon: number; readonly touch: number };
  readonly text: Readonly<Record<keyof typeof TYPE, TextStyleToken>>;
}

/** Resolves the preference against the system setting. */
export function resolveTheme(preference: ThemePreference, systemPrefersDark: boolean): ThemeName {
  // "system" follows the OS; the other two are explicit
  if (preference === "system") return systemPrefersDark ? "dark" : "light";
  return preference;
}

/** Builds the theme object for a theme name. */
export function createTheme(name: ThemeName): Theme {
  // 1. Colours differ per theme; everything else is shared
  const colors = COLORS[name];
  // 2. Token names carry the CSS spelling (`space-1`); components use plain numbers
  const text = {} as Record<keyof typeof TYPE, TextStyleToken>;
  for (const key of Object.keys(TYPE) as (keyof typeof TYPE)[]) {
    const s = TYPE[key];
    text[key] = { size: s.size, line: s.line, weight: s.weight === 500 ? "500" : "400" };
  }
  return {
    name,
    colors,
    space: { 1: SPACE["space-1"], 2: SPACE["space-2"], 3: SPACE["space-3"], 4: SPACE["space-4"], 5: SPACE["space-5"], 6: SPACE["space-6"] },
    radius: { sm: RADIUS["radius-sm"], md: RADIUS["radius-md"], lg: RADIUS["radius-lg"], pill: RADIUS["radius-pill"] },
    size: { topbar: SIZE["topbar-h"], searchbar: SIZE["searchbar-h"], cellbar: SIZE["cellbar-h"], icon: SIZE.icon, touch: TOUCH_TARGET },
    text,
  };
}

/** Paper colours for a paper name (pages stay white in dark mode unless the user picks dark paper). */
export function paperColors(name: PaperName): { readonly paper: string; readonly ink: string } {
  return PAPER[name];
}
