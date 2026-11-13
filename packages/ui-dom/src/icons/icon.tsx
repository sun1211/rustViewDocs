// Icons: 20 px line icons, 1.5 px round stroke, `currentColor`, never filled (design system "Iconography").
// The paths are the design system's hand-drawn Lucide-style set, drawn in code (convention §11.7).
import type { ReactElement } from "react";
import type { DocumentKind } from "@viewdocs/core/domain";
import { ICON_PATHS, type IconName } from "@viewdocs/tokens";

/** Icon names used by the app (defined with the glyph data in @viewdocs/tokens so ui-native draws the same set). */
export type { IconName };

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
  return <path d={ICON_PATHS[name]} />;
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
