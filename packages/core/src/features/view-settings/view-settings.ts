// Defaults and pure updates for view preferences (WordCraft `RenderOptions`/`LayoutOptions` subset).

import type { ViewSettings } from "../../domain/models.js";
import type { WordView } from "../../domain/word.js";
import { clampZoom } from "../paged-view/zoom.js";

/** Defaults used on first run and for invalid stored values. `appTheme` is left out on purpose: no theme is chosen until the UI makes the first choice from the system. */
export const DEFAULT_VIEW_SETTINGS: ViewSettings = {
  zoom: 1, layout: "continuous", paper: "light", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false,
  showSidebar: true, showStatusBar: true,
};

/** Applies a patch; zoom is clamped so stored garbage cannot break layout. */
export function updateViewSettings(s: ViewSettings, patch: Partial<ViewSettings>): ViewSettings {
  const next = { ...s, ...patch };
  return { ...next, zoom: clampZoom(next.zoom) };
}

/** The engine view for a Word document derived from the preferences. */
export function wordViewFrom(s: ViewSettings, mode: WordView["mode"] = "print"): WordView {
  return { mode, markup: s.showMarkup, fieldCodes: s.showFieldCodes, paper: s.paper };
}
