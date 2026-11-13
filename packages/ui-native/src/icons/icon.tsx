// Icons: 20 px line icons, 1.5 px round stroke, in the current colour, never filled (design system "Iconography"). The glyph data is
// shared with ui-dom through @viewdocs/tokens; this file only draws it with react-native-svg.
import type { ReactElement } from "react";
import { Circle, Path, Svg } from "react-native-svg";
import type { DocumentKind } from "@viewdocs/core/domain";
import { ICON_PATHS, type IconName } from "@viewdocs/tokens";

export type { IconName };

/** Props of an icon. */
export interface IconProps {
  readonly name: IconName;
  /** Size in density-independent pixels; defaults to the 20 of the design system. */
  readonly size?: number;
  /** Stroke colour (a theme colour). */
  readonly color: string;
}

/** Where the three dots of "more" sit on the 24-unit grid. */
const MORE_DOTS: readonly number[] = [5, 12, 19];

/** A line icon. Decorative: the control around it carries the accessible name. */
export function Icon({ name, size = 20, color }: IconProps): ReactElement {
  // Hidden from accessibility: the button around the icon has the label
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" accessible={false}>
      {renderGlyph(name, color)}
    </Svg>
  );
}

/** Dots for "more", a path for everything else. */
function renderGlyph(name: IconName, color: string): ReactElement | readonly ReactElement[] {
  // The more icon is three filled circles so the dots stay round at any size; every other glyph is one path
  if (name === "more") {
    return MORE_DOTS.map((x) => <Circle key={x} cx={x} cy={12} r={1.6} fill={color} stroke="none" />);
  }
  return <Path d={ICON_PATHS[name]} />;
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
