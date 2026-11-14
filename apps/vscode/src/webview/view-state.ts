// The view state of a tab (plan VS2-03 step 5): page or slide, zoom and sheet, saved with `vscode.setState`, so a restored webview (a window
// reload) starts where it was. Pure helpers here; `ViewStateSync` (in `index.tsx`) connects them to the app's document UI store.
import type { FitMode } from "@viewdocs/react";

/** What is saved. Plain, small and validated on the way back in (the state belongs to the page, but a stale or hand-edited one must not break it). */
export interface SavedView {
  readonly page: number;
  readonly zoom: number;
  readonly fit: FitMode;
  readonly sheet: number;
}

/** Fit modes the saved state may name. */
const FIT_MODES: readonly string[] = ["width", "page", "none"];

/** A saved view from whatever `getState` returned, or `undefined` if it is not one. */
export function parseSavedView(value: unknown): SavedView | undefined {
  // 1. An object with the four fields, each of the right type and in range
  if (typeof value !== "object" || !value) return undefined;
  const v = value as Record<string, unknown>;
  const page = v.page;
  const zoom = v.zoom;
  const sheet = v.sheet;
  // Page and sheet are indices (whole, not negative); the zoom is a positive finite number; the fit mode is one the app knows
  if (typeof page !== "number" || !Number.isInteger(page) || page < 0) return undefined;
  if (typeof sheet !== "number" || !Number.isInteger(sheet) || sheet < 0) return undefined;
  if (typeof zoom !== "number" || !Number.isFinite(zoom) || zoom <= 0) return undefined;
  if (typeof v.fit !== "string" || !FIT_MODES.includes(v.fit)) return undefined;
  return { page, zoom, fit: v.fit as FitMode, sheet };
}
