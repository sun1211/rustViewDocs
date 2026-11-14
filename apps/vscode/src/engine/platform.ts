// Ported from apps/desktop/src/engine/platform.ts @ b1fba68; keep behaviour in step.
// What the VS Code extension supports (architect §4.5 platform scope table). Merged with the engine's own capabilities by core;
// the UI hides what is "none".
import type { PlatformDeclaration } from "@viewdocs/core/features";

/**
 * A webview shows everything the desktop renderer does. Slide media plays from blob URLs (the page's policy has `media-src blob:`),
 * full screen goes through the host (zen mode), and the file watch comes from VS Code's workspace watcher. Print, PDF export,
 * presenter view and multi-window are not built, as on desktop.
 */
export const VSCODE_PLATFORM: PlatformDeclaration = {
  "open.word": "full", "open.sheet": "full", "open.slides": "full", "open.password": "full", "open.legacy": "full",
  "view.paged": "full", "view.dark-paper": "full", "view.markup": "full", "view.field-codes": "full",
  "search": "full", "outline": "full", "thumbnails": "full", "text-selection": "full", "copy": "full", "links.external": "full",
  "sheet.charts": "full", "sheet.images": "full", "sheet.recalc": "full", "sheet.cond-format": "full",
  "slides.show": "full", "slides.transitions": "full", "slides.animations": "full", "slides.media": "full",
  "fonts.embedded": "full", "file-watch": "full",
};
