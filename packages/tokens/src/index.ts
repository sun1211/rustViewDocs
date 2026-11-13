// Design tokens (convention §5.7, §16): plain data, converted to CSS variables (DOM) or theme objects (React Native).
// Source of truth: docs/design/viewdocs-design-system.html (its `tokens-json` block). Hex values include alpha when 8 digits.

/** Colour tokens for one theme (design system "Colors"). Keys are the CSS custom-property names without `--`. */
export interface ThemeColors {
  readonly topbar: string;
  readonly canvas: string;
  readonly sidebar: string;
  readonly accent: string;
  readonly "on-accent": string;
  readonly "accent-tint": string;
  readonly text: string;
  readonly "text-muted": string;
  readonly border: string;
  readonly "border-strong": string;
  readonly hover: string;
  readonly pressed: string;
  readonly hit: string;
  readonly "hit-current": string;
  readonly "hit-ink": string;
  readonly danger: string;
  readonly success: string;
  readonly page: string;
  readonly "page-ink": string;
  readonly gridline: string;
  readonly scrim: string;
  readonly stage: string;
  readonly "on-stage": string;
  readonly "stage-bar": string;
  readonly tooltip: string;
  readonly "on-tooltip": string;
}

/** Theme colours for the app chrome. Pages stay white in dark mode (the `page` token). */
export const COLORS: { readonly light: ThemeColors; readonly dark: ThemeColors } = {
  light: {
    topbar: "#FFFFFF", canvas: "#F1F3F4", sidebar: "#F8F9FA", accent: "#1A73E8", "on-accent": "#FFFFFF", "accent-tint": "#E8F0FE",
    text: "#202124", "text-muted": "#5F6368", border: "#DADCE0", "border-strong": "#80868B", hover: "#2021240D", pressed: "#20212414",
    hit: "#FFF475", "hit-current": "#FF9632", "hit-ink": "#202124", danger: "#C5221F", success: "#188038", page: "#FFFFFF",
    "page-ink": "#202124", gridline: "#E0E0E0", scrim: "#00000066", stage: "#000000", "on-stage": "#FFFFFF", "stage-bar": "#202124D9",
    tooltip: "#3C4043", "on-tooltip": "#FFFFFF",
  },
  dark: {
    topbar: "#202124", canvas: "#2B2B2B", sidebar: "#292A2D", accent: "#8AB4F8", "on-accent": "#202124", "accent-tint": "#394457",
    text: "#E8EAED", "text-muted": "#9AA0A6", border: "#3C4043", "border-strong": "#9AA0A6", hover: "#E8EAED1A", pressed: "#E8EAED26",
    hit: "#FFF475", "hit-current": "#FF9632", "hit-ink": "#202124", danger: "#F28B82", success: "#81C995", page: "#FFFFFF",
    "page-ink": "#202124", gridline: "#4A4D52", scrim: "#000000A6", stage: "#000000", "on-stage": "#FFFFFF", "stage-bar": "#202124D9",
    tooltip: "#E8EAED", "on-tooltip": "#202124",
  },
};

/** Page paper colours (the colours inside a document are data from the file). `sepia` is an optional reading paper. */
export const PAPER = {
  light: { paper: "#ffffff", ink: "#000000" },
  dark: { paper: "#1e1e1e", ink: "#e6e6e6" },
  sepia: { paper: "#f4ecd8", ink: "#5b4636" },
} as const;

/** Spacing scale in CSS px (8 px grid): `space-1` … `space-6`. */
export const SPACE = { "space-1": 4, "space-2": 8, "space-3": 12, "space-4": 16, "space-5": 24, "space-6": 32 } as const;
/** Corner radius in CSS px; `radius-pill` is a very large value so ends are fully round. */
export const RADIUS = { "radius-sm": 4, "radius-md": 8, "radius-lg": 12, "radius-pill": 999 } as const;
/** The only shadows the design allows: pages and slides, floating menus, dialogs. */
export const SHADOW = {
  "shadow-page": "0 1px 3px #00000033",
  "shadow-popover": "0 4px 16px #00000033",
  "shadow-modal": "0 8px 32px #00000040",
} as const;
/** Fixed sizes in CSS px (bars, sidebar, controls). */
export const SIZE = {
  "topbar-h": 48, "statusbar-h": 28, "sidebar-w": 240, control: 36, icon: 20, "searchbar-h": 44, "cellbar-h": 32, "progress-h": 2,
} as const;
/** Responsive breakpoints in CSS px: full layout from `desktop`, drawer sidebar from `tablet`, phone layout below. */
export const BREAKPOINT = { desktop: 1200, tablet: 768 } as const;
/** Stacking order of overlapping layers. */
export const Z = { sticky: 10, bars: 20, drawer: 30, popover: 40, modal: 50, toast: 60 } as const;
/** Font stacks. The font is not bundled (design system "Type"); Inter is used when installed, else the system font. */
export const FONT = {
  sans: '"Inter", "Segoe UI", "SF Pro Text", system-ui, -apple-system, sans-serif',
  mono: '"SF Mono", "Cascadia Mono", Consolas, ui-monospace, monospace',
} as const;
/** Type styles: size and line height in CSS px plus weight (design system "Typography"). */
export const TYPE = {
  "ui-body": { size: 14, line: 20, weight: 400 },
  "ui-label": { size: 13, line: 20, weight: 500 },
  "ui-small": { size: 12, line: 16, weight: 400 },
  "ui-title": { size: 16, line: 24, weight: 500 },
  "ui-display": { size: 20, line: 28, weight: 500 },
  "ui-mono": { size: 13, line: 20, weight: 400 },
} as const;
/** Gap between pages in the continuous paged viewer, CSS px (`space-4`). */
export const PAGE_GAP = 16;
/** Zoom-independent padding around the page column in the canvas, CSS px (`space-5`). */
export const CANVAS_PADDING = 24;

/** A theme name. */
export type ThemeName = keyof typeof COLORS;
/** A paper name. */
export type PaperName = keyof typeof PAPER;
export * from "./icons.js";
