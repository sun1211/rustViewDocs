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
  /** The one primary button of a view (near-black in light, near-white in dark). */
  readonly action: string;
  readonly "on-action": string;
  /** Text on the brand gradient: dark in both themes (white on the pastel stops is below 4.5:1). */
  readonly "on-brand": string;
  /** Hues of the brand gradient and the format colours (Word sky, Excel mint, PowerPoint amber, PDF rose). */
  readonly "hue-sky": string;
  readonly "hue-mint": string;
  readonly "hue-amber": string;
  readonly "hue-rose": string;
  readonly "hue-violet": string;
}

/** Theme colours for the app chrome. Pages stay white in dark mode (the `page` token). */
export const COLORS: { readonly light: ThemeColors; readonly dark: ThemeColors } = {
  light: {
    topbar: "#FFFFFF", canvas: "#F2F3F8", sidebar: "#F7F8FB", accent: "#2559E8", "on-accent": "#FFFFFF", "accent-tint": "#E9EFFF",
    text: "#12141C", "text-muted": "#596075", border: "#E4E6EE", "border-strong": "#868DA2", hover: "#12141C0D", pressed: "#12141C14",
    hit: "#FFF475", "hit-current": "#FF9632", "hit-ink": "#12141C", danger: "#C62828", success: "#15803D", page: "#FFFFFF",
    "page-ink": "#12141C", gridline: "#E3E5EB", scrim: "#0B0D1266", stage: "#000000", "on-stage": "#FFFFFF", "stage-bar": "#12141CD9",
    tooltip: "#1B1E29", "on-tooltip": "#FFFFFF", action: "#12141C", "on-action": "#FFFFFF", "on-brand": "#12141C",
    "hue-sky": "#5BC8FF", "hue-mint": "#34D399", "hue-amber": "#FFB45A", "hue-rose": "#FF7EC0", "hue-violet": "#A476FF",
  },
  dark: {
    topbar: "#171A22", canvas: "#0D0F14", sidebar: "#12151C", accent: "#7DA2FF", "on-accent": "#0D0F14", "accent-tint": "#1D2745",
    text: "#ECEEF5", "text-muted": "#A3A9BC", border: "#272B38", "border-strong": "#6C7389", hover: "#ECEEF51A", pressed: "#ECEEF526",
    hit: "#FFF475", "hit-current": "#FF9632", "hit-ink": "#12141C", danger: "#FF8A80", success: "#5FD39A", page: "#FFFFFF",
    "page-ink": "#12141C", gridline: "#3A3F4C", scrim: "#000000A6", stage: "#000000", "on-stage": "#FFFFFF", "stage-bar": "#12141CD9",
    tooltip: "#ECEEF5", "on-tooltip": "#12141C", action: "#ECEEF5", "on-action": "#12141C", "on-brand": "#12141C",
    "hue-sky": "#3DB4F2", "hue-mint": "#2FC48A", "hue-amber": "#F5A441", "hue-rose": "#F26BB2", "hue-violet": "#9468F5",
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
/**
 * Corner radius in CSS px; it grows with the size of the object: `xs` hit marks and page corners, `sm` inputs and menu items,
 * `md` buttons and menus, `lg` floating panels and cards, `xl` modals, bottom sheet and drop zone. `radius-pill` is a very large
 * value so ends are fully round (document tabs, sheet tabs, badges, search field).
 */
export const RADIUS = { "radius-xs": 4, "radius-sm": 8, "radius-md": 12, "radius-lg": 20, "radius-xl": 28, "radius-pill": 999 } as const;
/** The shadows the design allows: floating panels, pages and slides, menus and toasts, dialogs. */
export const SHADOW = {
  "shadow-card": "0 1px 2px #12141C0A, 0 6px 20px #12141C0F",
  "shadow-page": "0 1px 2px #12141C14, 0 4px 14px #12141C14",
  "shadow-popover": "0 8px 28px #12141C26",
  "shadow-modal": "0 20px 60px #12141C40",
} as const;
/** Fixed sizes in CSS px (bars, sidebar, controls). The top bar floats: it sits 8 px from the window edge on top of this height. */
export const SIZE = {
  "topbar-h": 52, "statusbar-h": 28, "sidebar-w": 240, control: 40, icon: 20, "searchbar-h": 48, "cellbar-h": 32, "progress-h": 4,
} as const;
/**
 * The brand gradient (rose → violet → sky): it marks the document you are in (the active document tab) and progress (the loading
 * bar). Never a button or a text background. Stops name colour tokens so the gradient follows the theme.
 */
export const BRAND_GRADIENT = {
  angle: 110,
  stops: [{ hue: "hue-rose", at: 0 }, { hue: "hue-violet", at: 45 }, { hue: "hue-sky", at: 100 }],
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
  "ui-display": { size: 24, line: 32, weight: 400 },
  "ui-mono": { size: 13, line: 20, weight: 400 },
} as const;
/** Letter spacing in em for the styles that are tracked tighter than normal (`ui-display`: -0.01em, big text is light and tight). */
export const TYPE_TRACKING: Readonly<Partial<Record<keyof typeof TYPE, number>>> = { "ui-display": -0.01 };
/** Gap between pages in the continuous paged viewer, CSS px (`space-4`). */
export const PAGE_GAP = 16;
/** Zoom-independent padding around the page column in the canvas, CSS px (`space-5`). */
export const CANVAS_PADDING = 24;

/** A theme name. */
export type ThemeName = keyof typeof COLORS;
/** A paper name. */
export type PaperName = keyof typeof PAPER;
export * from "./icons.js";
