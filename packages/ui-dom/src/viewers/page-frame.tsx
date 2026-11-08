// One page or slide in the paged viewer: bitmap (or tiles at very high zoom), text layer, search marks and link areas.
import { memo, useMemo, type ReactElement } from "react";
import type { FindHit, LinkTarget, RectPt, SizePt } from "@viewdocs/core/domain";
import type { RectCss } from "@viewdocs/core/domain";
import { needsTiles, planBitmap, planTiles } from "@viewdocs/core/features";
import { usePageBitmap, usePageContent, useTileBitmap } from "@viewdocs/react";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { BitmapCanvas } from "./bitmap-canvas.js";
import { TextLayer } from "./text-layer.js";

/** Largest bitmap side the base layer asks for (the host's own limit is enforced again; tiles take over above it). */
export const MAX_BASE_SIDE = 4096;

/** Props of a page frame. Equal props mean no re-render (the frame is memoised). */
export interface PageFrameProps {
  readonly docId: string;
  readonly revision: number;
  readonly index: number;
  readonly rect: RectCss;
  readonly size: SizePt;
  /** Device pixels per point the sharp bitmap is requested at (follows the zoom once it has stopped changing). */
  readonly scale: number;
  /** Device pixels per CSS pixel: bitmaps are shown on whole device pixels. */
  readonly dpr: number;
  /** CSS pixels per point. */
  readonly cssPerPt: number;
  /** Inside the viewport (priority 0, text layer on) rather than just buffered. */
  readonly visible: boolean;
  readonly kind: "word" | "pdf" | "vector" | "design" | "slides";
  readonly hits: readonly (FindHit & { readonly kind: "paged" })[];
  readonly currentHit: FindHit | undefined;
  /** The portion of the page in view, in points (drives tiles). */
  readonly viewPt: RectPt | undefined;
  readonly onLink: (target: LinkTarget) => void;
}

/** Page box with its layers. */
export const PageFrame = memo(function PageFrame(props: PageFrameProps): ReactElement {
  // Layers, bottom to top: bitmap, tiles, text, search marks, links
  // A page shows its label while its bitmap is missing
  // The page box has the page size at the current zoom
  const { docId, revision, index, rect, size, dpr, cssPerPt, visible, kind, hits, currentHit, viewPt, onLink } = props;
  // The scale is planned so the bitmap is a whole number of device pixels, the size the page box has on screen (the layout uses the same plan)
  const scale = planBitmap(size.w, size.h, props.scale).scale;
  // The base bitmap never exceeds MAX_BASE_SIDE; beyond that, tiles of the visible area sharpen it
  const baseScale = Math.min(scale, MAX_BASE_SIDE / Math.max(size.w, size.h));
  const base = usePageBitmap({ docId, revision, index, scale: baseScale, enabled: true, priority: visible ? 0 : 1 });
  const content = usePageContent({ docId, revision, index, enabled: visible, priority: 1 });
  const tiled = needsTiles(size.w, size.h, scale, MAX_BASE_SIDE);
  // Tiles are planned for the part of the page in view only
  const tiles = useMemo(() => (tiled && viewPt && visible ? planTiles(size.w, size.h, viewPt, scale) : []), [tiled, viewPt, visible, size.w, size.h, scale]);
  const label = t(kind === "slides" ? "ui.loading.slide" : "ui.loading.page", { n: index + 1 });
  return (
    <div
      className={getPageBoxClass(base.bitmap === undefined, base.failed)}
      style={{ left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
      data-label={label}
      data-page={index}
      data-testid="page-frame"
    >
      {renderBase(base.bitmap, rect, dpr)}
      {tiles.map((area) => <TileLayer key={`${area.x}:${area.y}`} docId={docId} revision={revision} index={index} scale={scale} area={area} dpr={dpr} />)}
      {renderTextLayer(visible, index, content.value?.runs, cssPerPt)}
      <div className="vd-overlay">
        {hits.map((hit, i) => <div key={i} className={getHitClass(hit === currentHit)} style={rectStyle(hit.rect, cssPerPt)} data-testid={getHitTestId(hit === currentHit)} />)}
        {renderLinks(content.value?.links, cssPerPt, onLink)}
      </div>
    </div>
  );
});

/** The page box shows its label while the bitmap is missing, or the error colour when loading failed. */
function getPageBoxClass(pending: boolean, failed: boolean): string {
  return classNames("vd-pagebox", pending && !failed && "is-pending", failed && "is-failed");
}

/** The base bitmap, once there is one. It is shown 1:1 on device pixels when it is the size of the page box; a stale one from another scale is stretched to the box. */
function renderBase(bitmap: Parameters<typeof BitmapCanvas>[0]["bitmap"] | undefined, rect: RectCss, dpr: number): ReactElement | undefined {
  if (!bitmap) return undefined;
  // The bitmap is the planned size when it covers exactly the device pixels of the box (a bitmap from another zoom does not)
  const exact = Math.abs(bitmap.width - rect.w * dpr) < 0.01 && Math.abs(bitmap.height - rect.h * dpr) < 0.01;
  const pixelRatio = exact ? dpr : undefined;
  return <BitmapCanvas bitmap={bitmap} pixelRatio={pixelRatio} testId="page-canvas" />;
}

/** The text layer, for pages in view with content loaded. */
function renderTextLayer(visible: boolean, index: number, runs: Parameters<typeof TextLayer>[0]["runs"] | undefined, cssPerPt: number): ReactElement | undefined {
  if (!visible || !runs) return undefined;
  return <TextLayer page={index} runs={runs} cssPerPt={cssPerPt} />;
}

/** Search marks: every hit yellow, the current hit orange (design "Color"). */
function getHitClass(current: boolean): string {
  return current ? "cur" : "hit";
}

/** Test id of a hit mark. */
function getHitTestId(current: boolean): string {
  return current ? "search-hit-current" : "search-hit";
}

/** A rectangle in points as an absolutely positioned CSS box. */
function rectStyle(r: RectPt, k: number): { left: number; top: number; width: number; height: number } {
  return { left: r.x * k, top: r.y * k, width: r.w * k, height: r.h * k };
}

/** Link areas over the page; activating one goes through the link policy in core. */
function renderLinks(links: readonly { readonly rect: RectPt; readonly target: LinkTarget }[] | undefined, k: number, onLink: (t: LinkTarget) => void): readonly ReactElement[] | undefined {
  if (!links) return undefined;
  return links.map((link, i) => <LinkArea key={i} rect={link.rect} target={link.target} k={k} onLink={onLink} />);
}

/** One clickable link region. */
function LinkArea({ rect, target, k, onLink }: { readonly rect: RectPt; readonly target: LinkTarget; readonly k: number; readonly onLink: (t: LinkTarget) => void }): ReactElement {
  return <a className="vd-linkarea" role="link" tabIndex={0} aria-label={describeLink(target)} style={rectStyle(rect, k)} onClick={(e) => { e.preventDefault(); onLink(target); }} data-testid="page-link" />;
}

/** A short accessible name for a link; URLs are shown as written, internal targets by kind. */
function describeLink(target: LinkTarget): string {
  if (target.kind === "url") return target.url;
  return target.kind;
}

/** One tile of a very zoomed page, drawn over the base bitmap at its place, on whole device pixels and 1:1. */
function TileLayer({ docId, revision, index, scale, area, dpr }: { readonly docId: string; readonly revision: number; readonly index: number; readonly scale: number; readonly area: RectPt; readonly dpr: number }): ReactElement | undefined {
  // Until the tile arrives the stretched base bitmap stays visible
  // A tile starts on a whole device pixel (tiles are a whole number of device pixels apart) and is as big as its own bitmap
  const tile = useTileBitmap({ docId, revision, index, scale, area, enabled: true, priority: 0 });
  if (!tile.value) return undefined;
  return (
    <div style={{ position: "absolute", left: Math.round(area.x * scale) / dpr, top: Math.round(area.y * scale) / dpr, width: tile.value.width / dpr, height: tile.value.height / dpr }} data-testid="page-tile">
      <BitmapCanvas bitmap={tile.value} pixelRatio={dpr} />
    </div>
  );
}
