// One page or slide in the paged viewer: bitmap (or tiles at very high zoom), search marks and link areas.
import { memo, useMemo, type ReactElement } from "react";
import { Pressable, StyleSheet, View } from "react-native";
import type { FindHit, LinkTarget, RectCss, RectPt, SizePt } from "@viewdocs/core/domain";
import { needsTiles, planBitmap, planTiles } from "@viewdocs/core/features";
import { usePageBitmap, usePageContent, useTileBitmap } from "@viewdocs/react";
import { t } from "../i18n.js";
import { AppText } from "../components/app-text.js";
import { useTheme } from "../theme/theme-context.js";
import { BitmapView } from "./bitmap-view.js";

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
  /** Device pixels per density-independent pixel: bitmaps are shown on whole device pixels. */
  readonly dpr: number;
  /** Density-independent pixels per point. */
  readonly cssPerPt: number;
  /** Inside the viewport (priority 0, links on) rather than just buffered. */
  readonly visible: boolean;
  readonly kind: "word" | "pdf" | "vector" | "design" | "slides";
  readonly hits: readonly (FindHit & { readonly kind: "paged" })[];
  readonly currentHit: FindHit | undefined;
  /** The portion of the page in view, in points (drives tiles). */
  readonly viewPt: RectPt | undefined;
  readonly onLink: (target: LinkTarget) => void;
}

/** Page box with its layers: bitmap, tiles, search marks, links. */
export const PageFrame = memo(function PageFrame(props: PageFrameProps): ReactElement {
  const { docId, revision, index, rect, size, dpr, cssPerPt, visible, kind, hits, currentHit, viewPt, onLink } = props;
  const theme = useTheme();
  // 1. The scale is planned so the bitmap is a whole number of device pixels, the size the page box has on screen
  const scale = planBitmap(size.w, size.h, props.scale).scale;
  // 2. The base bitmap never exceeds MAX_BASE_SIDE; beyond that, tiles of the visible area sharpen it
  const baseScale = Math.min(scale, MAX_BASE_SIDE / Math.max(size.w, size.h));
  const base = usePageBitmap({ docId, revision, index, scale: baseScale, enabled: true, priority: visible ? 0 : 1 });
  const content = usePageContent({ docId, revision, index, enabled: visible, priority: 1 });
  // 3. Tiles are planned for the part of the page in view only
  const tiled = needsTiles(size.w, size.h, scale, MAX_BASE_SIDE);
  const tiles = useMemo(() => (tiled && viewPt && visible ? planTiles(size.w, size.h, viewPt, scale) : []), [tiled, viewPt, visible, size.w, size.h, scale]);
  const label = t(kind === "slides" ? "ui.loading.slide" : "ui.loading.page", { n: index + 1 });
  return (
    <View
      style={[styles.box, { left: rect.x, top: rect.y, width: rect.w, height: rect.h, backgroundColor: theme.colors.page }]}
      accessible
      accessibilityLabel={getPageLabel(kind, index)}
      testID="page-frame"
    >
      {renderBase(base.bitmap, rect, label, theme.colors["text-muted"])}
      {tiles.map((area) => <TileLayer key={`${area.x}:${area.y}`} docId={docId} revision={revision} index={index} scale={scale} area={area} dpr={dpr} />)}
      <View style={StyleSheet.absoluteFill} pointerEvents="box-none">
        {hits.map((hit, i) => <HitMark key={i} rect={hit.rect} k={cssPerPt} current={hit === currentHit} hit={theme.colors.hit} hitCurrent={theme.colors["hit-current"]} />)}
        {renderLinks(content.value?.links, cssPerPt, onLink)}
      </View>
    </View>
  );
});

/** The base bitmap once there is one; a stale one from another scale is stretched to the box. Before that, the page label. */
function renderBase(bitmap: Parameters<typeof BitmapView>[0]["bitmap"] | undefined, rect: RectCss, label: string, muted: string): ReactElement {
  // While the bitmap is missing the page shows its label; once it arrives the label is gone
  // A stale bitmap from another zoom is stretched to the box until the sharp one arrives
  if (!bitmap) {
    return (
      <View style={styles.label} testID="page-loading">
        <AppText variant="ui-small" style={{ color: muted }}>{label}</AppText>
      </View>
    );
  }
  return <BitmapView bitmap={bitmap} widthDp={rect.w} heightDp={rect.h} testID="page-canvas" />;
}

/** One search mark: every hit yellow, the current hit orange (design "Color"). */
function HitMark({ rect, k, current, hit, hitCurrent }: { readonly rect: RectPt; readonly k: number; readonly current: boolean; readonly hit: string; readonly hitCurrent: string }): ReactElement {
  // Marks are positioned in points scaled by the zoom, so they follow the page at any zoom
  // A mark ignores touches so it never blocks a link under it
  return (
    <View
      pointerEvents="none"
      style={getHitStyle(rect, k, getHitColor(current, hit, hitCurrent))}
      testID={getHitTestId(current)}
    />
  );
}

/** The accessible name of a page frame. */
function getPageLabel(kind: PageFrameProps["kind"], index: number): string {
  if (kind === "slides") return t("mobile.a11y.slide-image", { slide: index + 1 });
  return t("mobile.a11y.page-image", { page: index + 1 });
}

/** Yellow for every hit, orange for the current one. */
function getHitColor(current: boolean, hit: string, hitCurrent: string): string {
  if (current) return hitCurrent;
  return hit;
}

/** Position and colour of one search mark. */
function getHitStyle(rect: RectPt, k: number, color: string): { position: "absolute"; left: number; top: number; width: number; height: number; backgroundColor: string; opacity: number } {
  return { position: "absolute", left: rect.x * k, top: rect.y * k, width: rect.w * k, height: rect.h * k, backgroundColor: color, opacity: 0.45 };
}

/** Test id of a hit mark. */
function getHitTestId(current: boolean): string {
  if (current) return "search-hit-current";
  return "search-hit";
}

/** Link areas over the page; activating one goes through the link policy in core. */
function renderLinks(links: readonly { readonly rect: RectPt; readonly target: LinkTarget }[] | undefined, k: number, onLink: (t: LinkTarget) => void): readonly ReactElement[] | undefined {
  if (!links) return undefined;
  return links.map((link, i) => <LinkArea key={i} rect={link.rect} target={link.target} k={k} onLink={onLink} />);
}

/** One tappable link region (at least a hand-sized target, centred on the text). */
function LinkArea({ rect, target, k, onLink }: { readonly rect: RectPt; readonly target: LinkTarget; readonly k: number; readonly onLink: (t: LinkTarget) => void }): ReactElement {
  // Pressing it hands the target to core, which decides between navigating, asking and blocking
  // The link area is as big as the text it covers; hitSlop makes it a comfortable target for a finger
  return (
    <Pressable
      accessibilityRole="link"
      accessibilityLabel={describeLink(target)}
      onPress={() => { onLink(target); }}
      style={{ position: "absolute", left: rect.x * k, top: rect.y * k, width: rect.w * k, height: rect.h * k }}
      hitSlop={8}
      testID="page-link"
    />
  );
}

/** A short accessible name for a link; URLs are shown as written, internal targets by kind. */
function describeLink(target: LinkTarget): string {
  if (target.kind === "url") return target.url;
  return target.kind;
}

/** One tile of a very zoomed page, drawn over the base bitmap at its place, on whole device pixels and 1:1. */
function TileLayer({ docId, revision, index, scale, area, dpr }: { readonly docId: string; readonly revision: number; readonly index: number; readonly scale: number; readonly area: RectPt; readonly dpr: number }): ReactElement | undefined {
  // Until the tile arrives the stretched base bitmap stays visible
  const tile = useTileBitmap({ docId, revision, index, scale, area, enabled: true, priority: 0 });
  if (!tile.value) return undefined;
  // A tile starts on a whole device pixel and is as big as its own bitmap
  const w = tile.value.width / dpr;
  const h = tile.value.height / dpr;
  return (
    <View style={{ position: "absolute", left: Math.round(area.x * scale) / dpr, top: Math.round(area.y * scale) / dpr, width: w, height: h }} testID="page-tile">
      <BitmapView bitmap={tile.value} widthDp={w} heightDp={h} />
    </View>
  );
}

const styles = StyleSheet.create({
  box: { position: "absolute", overflow: "hidden", shadowColor: "#000", shadowOpacity: 0.2, shadowRadius: 3, shadowOffset: { width: 0, height: 1 }, elevation: 2 },
  label: { flex: 1, alignItems: "center", justifyContent: "center" },
});
