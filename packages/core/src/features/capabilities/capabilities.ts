// Platform and engine capabilities as data (architect §4.5, ADR 0004). The UI hides "none" and disables
// "available but not now"; shared code never branches on the platform name.

import type { EngineCapabilities } from "../../interfaces/document-engine.js";

/** Every feature the UI may show. */
export const VIEWER_FEATURES = [
  "open.word", "open.sheet", "open.slides", "open.password", "open.legacy",
  "view.paged", "view.read-mode", "view.dark-paper", "view.markup", "view.field-codes",
  "search", "outline", "thumbnails", "text-selection", "copy", "links.external",
  "sheet.charts", "sheet.images", "sheet.recalc", "sheet.cond-format",
  "slides.show", "slides.presenter", "slides.transitions", "slides.animations", "slides.media",
  "fonts.system", "fonts.embedded", "print", "export.pdf", "file-watch", "multi-window",
] as const;
/** A feature id. */
export type ViewerFeature = (typeof VIEWER_FEATURES)[number];
/** Support level. */
export type Support = "full" | "partial" | "none";
/** Support per feature on one platform. */
export type PlatformCapabilities = Readonly<Record<ViewerFeature, Support>>;

/** Platform-side support levels as declared by each app (data, per architect §4.5 scope table). */
export type PlatformDeclaration = Partial<Record<ViewerFeature, Support>>;

/** Combines what the platform declares with what the engine can do: a feature is never more than the engine allows. */
export function deriveCapabilities(platform: PlatformDeclaration, engine: EngineCapabilities): PlatformCapabilities {
  const out = {} as Record<ViewerFeature, Support>;
  // Start from the platform's declaration (undeclared = none)
  for (const f of VIEWER_FEATURES) out[f] = platform[f] ?? "none";
  // Engine facts cap the platform answer
  const cap = (f: ViewerFeature, ok: boolean): void => { if (!ok) out[f] = "none"; };
  cap("open.word", engine.word.formats.length > 0);
  cap("open.sheet", engine.sheet.formats.length > 0);
  cap("open.slides", engine.slides.formats.length > 0);
  cap("open.password", engine.word.password || engine.sheet.password || engine.slides.password);
  cap("open.legacy", engine.word.legacy.length + engine.sheet.legacy.length + engine.slides.legacy.length > 0);
  cap("sheet.recalc", engine.sheet.recalc);
  return out;
}

/** True when a feature should be visible at all. */
export function isFeatureVisible(caps: PlatformCapabilities, f: ViewerFeature): boolean {
  return caps[f] !== "none";
}
