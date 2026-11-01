// Design tokens (convention §5.7, §16): plain data, converted to CSS variables (DOM) or theme objects (React Native).

/** Theme colours for the app chrome. */
export const COLORS = {
  light: { background: "#ffffff", surface: "#f5f6f8", border: "#d9dce1", text: "#1d2128", textMuted: "#5d6573", accent: "#2f6fde", danger: "#c62828", selection: "#2f6fde40", searchHit: "#ffd54f80" },
  dark: { background: "#16181d", surface: "#1f2229", border: "#353a45", text: "#e7e9ee", textMuted: "#9aa3b2", accent: "#6d9cff", danger: "#ef5350", selection: "#6d9cff50", searchHit: "#ffd54f60" },
} as const;

/** Page paper colours (the colours inside a document are data from the file). */
export const PAPER = {
  light: { paper: "#ffffff", ink: "#000000" },
  dark: { paper: "#1e1e1e", ink: "#e6e6e6" },
  sepia: { paper: "#f4ecd8", ink: "#5b4636" },
} as const;

/** Spacing scale in CSS px. */
export const SPACING = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24, xxl: 32 } as const;
/** Corner radius in CSS px. */
export const RADIUS = { sm: 4, md: 8, lg: 12 } as const;
/** Type scale (font size, line height) in CSS px. */
export const TYPE = { caption: [12, 16], body: [14, 20], title: [18, 24], heading: [24, 32] } as const;
/** Gap between pages in the paged viewer, CSS px. */
export const PAGE_GAP = 16;

/** A theme name. */
export type ThemeName = keyof typeof COLORS;
/** A paper name. */
export type PaperName = keyof typeof PAPER;
