// Paper themes (WordCraft `render` dark/sepia paper): colour mapping applied while rasterising pages.

import type { PaperTheme } from "@viewdocs/core";

/** Paper and ink colours per theme. */
export const PAPER_COLORS: Readonly<Record<PaperTheme, { readonly paper: string; readonly ink: string }>> = {
  light: { paper: "#ffffff", ink: "#000000" },
  dark: { paper: "#1e1e1e", ink: "#e6e6e6" },
  sepia: { paper: "#f4ecd8", ink: "#5b4636" },
};

/** Maps a document colour for the paper theme (images are never remapped). */
export function mapColor(hex: string, paper: PaperTheme): string {
  if (paper === "light") return hex;
  const h = hex.replace("#", "");
  const r = parseInt(h.slice(0, 2), 16) / 255, g = parseInt(h.slice(2, 4), 16) / 255, b = parseInt(h.slice(4, 6), 16) / 255;
  const alpha = h.length >= 8 ? h.slice(6, 8) : "";
  if (![r, g, b].every(Number.isFinite)) return hex;
  const l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  if (paper === "sepia") {
    // Near-white → paper, near-black → ink, everything else unchanged
    if (l > 0.92) return PAPER_COLORS.sepia.paper + alpha;
    if (l < 0.15) return PAPER_COLORS.sepia.ink + alpha;
    return hex;
  }
  // Dark: invert lightness while keeping hue, so black text becomes light and white fills become dark
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
  const k = (1 - mx - mn);
  const to = (v: number): string => Math.round(Math.min(1, Math.max(0, v + k)) * 255).toString(16).padStart(2, "0");
  return `#${to(r)}${to(g)}${to(b)}${alpha}`;
}
