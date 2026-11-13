// What the mobile app supports (architect §4.5 platform scope table, Android and iOS columns). Merged with the engine's own
// capabilities by core; the UI hides what is "none" (architect §4.5 UI rule).
import type { PlatformDeclaration } from "@viewdocs/core/features";

/**
 * Mobile: reading, searching and the slide show work; there are no system fonts (the bundled pack is used), no file watching,
 * no windows, no print and no presenter view. Text selection and recalculation are reduced. Slide media waits for a bare
 * workflow player (plan MOB-15).
 */
export const MOBILE_PLATFORM: PlatformDeclaration = {
  "open.word": "full", "open.sheet": "full", "open.slides": "full", "open.password": "full", "open.legacy": "full",
  "view.paged": "full", "view.read-mode": "full", "view.dark-paper": "full", "view.markup": "full", "view.field-codes": "full",
  "search": "full", "outline": "full", "thumbnails": "full", "text-selection": "partial", "copy": "full", "links.external": "full",
  "sheet.charts": "full", "sheet.images": "full", "sheet.recalc": "partial", "sheet.cond-format": "full",
  "slides.show": "full", "slides.transitions": "full", "slides.animations": "full",
  "fonts.embedded": "full",
};
