// What the desktop app supports (architect §4.5 platform scope table, desktop column). Merged with the engine's own
// capabilities by core; the UI hides what is "none".
import type { PlatformDeclaration } from "@viewdocs/core/features";

/** Desktop: everything the UI implements is available; print, PDF export, presenter view and multi-window are not built yet. */
export const DESKTOP_PLATFORM: PlatformDeclaration = {
  "open.word": "full", "open.sheet": "full", "open.slides": "full", "open.password": "full", "open.legacy": "full",
  "view.paged": "full", "view.dark-paper": "full", "view.markup": "full", "view.field-codes": "full",
  "search": "full", "outline": "full", "thumbnails": "full", "text-selection": "full", "copy": "full", "links.external": "full",
  "sheet.charts": "full", "sheet.images": "full", "sheet.recalc": "full", "sheet.cond-format": "full",
  "slides.show": "full", "slides.transitions": "full", "slides.animations": "full", "slides.media": "full",
  "fonts.embedded": "full", "file-watch": "full",
};
