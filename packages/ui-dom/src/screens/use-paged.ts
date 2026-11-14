// Navigation and zoom state shared by the Word and Slides screens (the paged documents).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { PageLayoutMode, SizePt } from "@viewdocs/core/domain";
import { clampZoom, layoutPages, nextZoomStep, previousZoomStep, type PagedLayout } from "@viewdocs/core/features";
import { usePageSizes, type DocumentUi, type FitMode } from "@viewdocs/react";
import { PAGE_GAP } from "@viewdocs/tokens";
import { useDevicePixelRatio } from "../dom-hooks.js";
import { fitReferencePage, zoomForFit } from "../logic/fit.js";
import { clampIndex } from "../logic/pager.js";
import type { ScrollRequest } from "../viewers/paged-viewer.js";
import { useScreenServices } from "./screen-context.js";

/** Inputs of the hook. */
export interface PagedInput {
  readonly docId: string;
  readonly revision: number;
  readonly ui: DocumentUi;
  readonly patch: (patch: Partial<DocumentUi>) => void;
  /** Layout mode: Word follows the saved preference, slides are always one at a time. */
  readonly mode: PageLayoutMode;
}

/** Everything the screen and the viewer need. */
export interface PagedState {
  readonly sizes: readonly SizePt[] | undefined;
  readonly count: number;
  readonly zoom: number;
  readonly layout: PagedLayout | undefined;
  readonly scrollRequest: ScrollRequest | undefined;
  readonly viewport: { readonly width: number; readonly height: number };
  readonly onViewportSize: (size: { readonly width: number; readonly height: number }) => void;
  readonly onCurrentChange: (page: number) => void;
  readonly goTo: (index: number, options?: { readonly smooth?: boolean; readonly offsetCss?: number }) => void;
  readonly setZoom: (zoom: number) => void;
  readonly zoomIn: () => void;
  readonly zoomOut: () => void;
  readonly zoomBy: (factor: number) => void;
  readonly setFit: (fit: FitMode) => void;
}

/** Sizes, effective zoom, layout and navigation of a paged document. */
export function usePaged({ docId, revision, ui, patch, mode }: PagedInput): PagedState {
  const sizes = usePageSizes(docId, revision).value;
  // Pages take whole device pixels, so their bitmaps can be shown 1:1 (a bitmap that is resampled by the browser is blurred)
  const dpr = useDevicePixelRatio();
  const [viewport, setViewport] = useState({ width: 0, height: 0 });
  const [scrollRequest, setScrollRequest] = useState<ScrollRequest | undefined>(undefined);
  const nonce = useRef(0);
  const count = sizes?.length ?? 0;
  // The effective zoom: fit modes derive it from the current page (or spread) and the viewport, otherwise the user's value
  const reference = sizes ? fitReferencePage(ui.fit, sizes, ui.current, mode) : undefined;
  const zoom = zoomForFit(ui.fit, ui.zoom, reference, viewport, mode === "facing" ? PAGE_GAP : 0);
  const layout = useMemo(
    () => (sizes ? layoutPages(sizes, { zoom, gapCss: PAGE_GAP, viewportWidthCss: viewport.width, mode, current: ui.current, devicePixelRatio: dpr }) : undefined),
    [sizes, zoom, viewport.width, mode, ui.current, dpr],
  );

  // Viewport size updates are ignored when unchanged so the layout is not recomputed for nothing
  const onViewportSize = useCallback((size: { readonly width: number; readonly height: number }) => {
    setViewport((old) => (old.width === size.width && old.height === size.height ? old : size));
  }, []);

  const goTo = useCallback((index: number, options?: { readonly smooth?: boolean; readonly offsetCss?: number }) => {
    // Clamp first: an index from the page box or a link may be out of range
    const page = clampIndex(index, count);
    patch({ current: page });
    // One page at a time: the layout itself changes with `current`; otherwise ask the viewer to scroll
    if (mode === "single") return;
    nonce.current += 1;
    setScrollRequest({ page, nonce: nonce.current, smooth: options?.smooth, offsetCss: options?.offsetCss });
  }, [count, mode, patch]);

  // A host that restored a saved view starts the document on the page it names: one scroll once the page sizes are known (other hosts: no change)
  const { host } = useScreenServices();
  const restoredScroll = useRef(false);
  const restorePage = host.restorePage;
  useEffect(() => {
    // The viewport must be measured first: a fit zoom computed from no width would place the page, and the layout would then grow under it
    if (restoredScroll.current || restorePage === undefined || sizes === undefined || viewport.width === 0) return;
    restoredScroll.current = true;
    // Single-page mode shows `current` by itself; a first page needs no scroll
    if (mode !== "single" && restorePage > 0) goTo(restorePage);
  }, [restorePage, sizes, mode, goTo, viewport.width]);

  // Page changes caused by scrolling update the pager without asking the viewer to scroll again
  const onCurrentChange = useCallback((page: number) => { if (mode !== "single") patch({ current: page }); }, [mode, patch]);
  const setZoom = useCallback((value: number) => { patch({ zoom: clampZoom(value), fit: "none" }); }, [patch]);
  const zoomIn = useCallback(() => { patch({ zoom: clampZoom(nextZoomStep(zoom)), fit: "none" }); }, [patch, zoom]);
  const zoomOut = useCallback(() => { patch({ zoom: clampZoom(previousZoomStep(zoom)), fit: "none" }); }, [patch, zoom]);
  const zoomBy = useCallback((factor: number) => { patch({ zoom: clampZoom(zoom * factor), fit: "none" }); }, [patch, zoom]);
  const setFit = useCallback((fit: FitMode) => { patch({ fit }); }, [patch]);
  return { sizes, count, zoom, layout, scrollRequest, viewport, onViewportSize, onCurrentChange, goTo, setZoom, zoomIn, zoomOut, zoomBy, setFit };
}
