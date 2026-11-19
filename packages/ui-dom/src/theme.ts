// Tokens → CSS custom properties (convention §16). Components read `var(--name)`; nothing hard-codes a colour or size.
import { BRAND_GRADIENT, BREAKPOINT, COLORS, FONT, RADIUS, SHADOW, SIZE, SPACE, Z, type ThemeName } from "@viewdocs/tokens";

/** The user's theme choice: follow the system or force one. */
export type ThemePreference = "system" | "light" | "dark";

/** Resolves the preference against the system setting. */
export function resolveTheme(preference: ThemePreference, systemPrefersDark: boolean): ThemeName {
  // "system" follows the OS; the other two are explicit
  if (preference === "system") return systemPrefersDark ? "dark" : "light";
  return preference;
}

/** Every token as a CSS custom property for a theme (colours differ per theme, the rest are shared). */
export function themeVariables(theme: ThemeName): Readonly<Record<string, string>> {
  const vars: Record<string, string> = {};
  // 1. Colours: one variable per token name, e.g. --accent-tint
  for (const [name, value] of Object.entries(COLORS[theme])) vars[`--${name}`] = value;
  // 2. Spacing, radii, shadows: same in both themes
  for (const [name, value] of Object.entries(SPACE)) vars[`--${name}`] = `${value}px`;
  for (const [name, value] of Object.entries(RADIUS)) vars[`--${name}`] = `${value}px`;
  for (const [name, value] of Object.entries(SHADOW)) vars[`--${name}`] = value;
  // 3. Sizes and stacking order
  for (const [name, value] of Object.entries(SIZE)) vars[`--${name}`] = `${value}px`;
  for (const [name, value] of Object.entries(Z)) vars[`--z-${name}`] = String(value);
  for (const [name, value] of Object.entries(BREAKPOINT)) vars[`--bp-${name}`] = `${value}px`;
  // 4. Font stacks
  vars["--font-sans"] = FONT.sans;
  vars["--font-mono"] = FONT.mono;
  // 5. The brand gradient names hue tokens, so it is set with them on the same element and follows the theme
  vars["--brand-gradient"] = `linear-gradient(${BRAND_GRADIENT.angle}deg,${BRAND_GRADIENT.stops.map((stop) => `var(--${stop.hue}) ${stop.at}%`).join(",")})`;
  return vars;
}

/** Writes the variables onto an element (CSSOM, so a strict content-security-policy allows it). */
export function applyTheme(root: HTMLElement, theme: ThemeName): void {
  // Set every variable and mark the theme for CSS that needs to branch on it
  for (const [name, value] of Object.entries(themeVariables(theme))) root.style.setProperty(name, value);
  root.dataset.theme = theme;
}
