// Icons: 20 px line icons, 1.5 px round stroke, `currentColor`, never filled (design system "Iconography").
// The paths are the design system's hand-drawn Lucide-style set, drawn in code (convention §11.7).
import type { ReactElement } from "react";
import type { DocumentKind } from "@viewdocs/core/domain";

/** Icon names used by the app. */
export type IconName =
  | "menu" | "file" | "pdf" | "vector" | "design" | "sheet" | "slides" | "left" | "right" | "up" | "down" | "minus" | "plus" | "search" | "full" | "play" | "more"
  | "close" | "layout" | "status" | "theme" | "info" | "keyboard" | "thumbs" | "list" | "folder" | "upload" | "alert" | "lock"
  | "notes" | "grid" | "check" | "eye" | "eyeoff" | "stop" | "rotate" | "refresh" | "copy";

/** SVG path data per icon. */
const PATHS: Readonly<Record<IconName, string>> = {
  menu: "M4 6h16M4 12h16M4 18h16",
  file: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M9 13h6M9 17h6",
  pdf: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M8.5 17v-4h1.6a1.2 1.2 0 0 1 0 2.4H8.5M13.5 17v-4h.8a2 2 0 0 1 0 4z",
  vector: "M12 3l7 9-7 9-7-9zM12 3v18M5 12h14",
  design: "M4 5a1 1 0 0 1 1-1h6v7H4zM13 4h6a1 1 0 0 1 1 1v3h-7zM13 10h7v9a1 1 0 0 1-1 1h-6zM4 13h7v7H5a1 1 0 0 1-1-1z",
  sheet: "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M3 15h18M9 3v18M15 3v18",
  slides: "M3 4h18M5 4v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V4M12 16v4M8 20h8",
  left: "M15 6l-6 6 6 6", right: "M9 6l6 6-6 6", up: "M6 15l6-6 6 6", down: "M6 9l6 6 6-6",
  minus: "M5 12h14", plus: "M12 5v14M5 12h14",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM21 21l-5-5",
  full: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  play: "M7 4l13 8-13 8z",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  close: "M6 6l12 12M18 6L6 18",
  layout: "M4 4h16v16H4zM12 4v16",
  status: "M3 17h18M5 4h14a2 2 0 0 1 2 2v11H3V6a2 2 0 0 1 2-2z",
  theme: "M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z",
  info: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v6M12 7.5h.01",
  keyboard: "M3 6h18a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1zM6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10",
  thumbs: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  list: "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01",
  folder: "M3 6a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  upload: "M12 16V4M7 9l5-5 5 5M5 20h14",
  alert: "M12 3L2 20h20zM12 10v4M12 17h.01",
  lock: "M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3",
  notes: "M5 4h14a1 1 0 0 1 1 1v11H4V5a1 1 0 0 1 1-1zM8 20h8M12 16v4",
  grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  check: "M5 12l5 5 9-10",
  eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  eyeoff: "M3 3l18 18M10.6 6.2A9.6 9.6 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3 3.6M6.3 7.4C3.7 9.2 2 12 2 12s4 7 10 7a9 9 0 0 0 4-1",
  stop: "M6 6h12v12H6z",
  rotate: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
  refresh: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
  copy: "M9 9h10v11H9zM5 15V4h10",
};

/** Props of an icon. */
export interface IconProps {
  readonly name: IconName;
  /** Size in CSS px; defaults to the 20 px of the design system. */
  readonly size?: number;
}

/** The "more" icon is three dots drawn as circles so they stay round at any size. */
const MORE_DOTS: readonly number[] = [5, 12, 19];

/** A line icon in the current text colour. Decorative: the button around it carries the accessible name. */
export function Icon({ name, size }: IconProps): ReactElement {
  // Icons are decorative (aria-hidden); the control around them has the name
  const style = getIconStyle(size);
  return (
    <svg className="vd-icon" viewBox="0 0 24 24" aria-hidden="true" style={style}>
      {renderGlyph(name)}
    </svg>
  );
}

/** Inline size override, or none for the default. */
function getIconStyle(size: number | undefined): { width: number; height: number } | undefined {
  if (size === undefined) return undefined;
  return { width: size, height: size };
}

/** Dots for "more", a path for everything else. */
function renderGlyph(name: IconName): ReactElement | readonly ReactElement[] {
  // The more icon is three circles; every other glyph is one path
  if (name === "more") {
    return MORE_DOTS.map((x) => <circle key={x} cx={x} cy={12} r={1.6} fill="currentColor" stroke="none" />);
  }
  return <path d={PATHS[name]} />;
}

/** Icon for a document kind (file chip, recents, open-file list). */
export function getKindIcon(kind: DocumentKind): IconName {
  // Each kind has its own glyph; Word is the fallback
  if (kind === "sheet") return "sheet";
  if (kind === "pdf") return "pdf";
  if (kind === "vector") return "vector";
  if (kind === "design") return "design";
  if (kind === "slides") return "slides";
  return "file";
}
