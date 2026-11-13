// ThumbnailList (design "ThumbnailList"): page or slide thumbnails with the number under each. Virtualised: only the
// thumbnails near the viewport are mounted, and each loads at low priority so the page being read renders first.
import { memo, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactElement, type UIEvent } from "react";
import type { SizePt } from "@viewdocs/core/domain";
import { planBitmap } from "@viewdocs/core/features";
import { useThumbnail } from "@viewdocs/react";
import { useDevicePixelRatio, useElement, useElementSize } from "../dom-hooks.js";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { buildOffsets, visibleItems } from "../logic/virtual-list.js";
import { BitmapCanvas } from "../viewers/bitmap-canvas.js";

/** Image width in CSS px: pages use the design's 120 px, slides the full 200 px column. */
const THUMB_WIDTH = { page: 120, slide: 200 } as const;

/**
 * The scale to request a thumbnail at so its bitmap is exactly as wide as the box it fills on screen, in device pixels (a fixed small scale is stretched by
 * the browser on a retina display). Undefined until the page size and the box width are known.
 */
export function thumbnailScale(size: SizePt | undefined, widthCss: number, dpr: number): number | undefined {
  if (size === undefined || size.w <= 0 || widthCss <= 0) return undefined;
  return planBitmap(size.w, size.h, Math.round(widthCss * dpr) / size.w).scale;
}
/** Label (16) + gap (4) + padding (12) around the image. */
const ITEM_CHROME = 32;
/** Space between items. */
const ITEM_GAP = 8;
/** Items mounted beyond the viewport on each side. */
const OVERSCAN = 3;

/** Props of the list. */
export interface ThumbnailListProps {
  readonly docId: string;
  readonly revision: number;
  readonly kind: "page" | "slide";
  readonly sizes: readonly SizePt[];
  readonly current: number;
  /** Hidden slides get an eye-off mark. */
  readonly hidden?: readonly boolean[] | undefined;
  readonly onSelect: (index: number) => void;
}

/** The thumbnail column. */
export function ThumbnailList(props: ThumbnailListProps): ReactElement {
  // Heights depend on each page's shape, so positions come from prefix sums
  // Only items near the viewport exist as elements
  const { docId, revision, kind, sizes, current, hidden, onSelect } = props;
  const [scroller, ref] = useElement<HTMLDivElement>();
  const size = useElementSize(scroller);
  const [scrollTop, setScrollTop] = useState(0);
  // Scroll events arrive faster than frames: the position is kept in a ref and the state moves once per animation frame
  const latestTop = useRef(0);
  const frame = useRef<number | undefined>(undefined);
  const handleScroll = useCallback((e: UIEvent<HTMLDivElement>) => {
    // Remember where the list is now; one frame request at a time reads it
    latestTop.current = e.currentTarget.scrollTop;
    if (frame.current !== undefined) return;
    frame.current = requestAnimationFrame(() => { frame.current = undefined; setScrollTop(latestTop.current); });
  }, []);
  // A pending frame does not outlive the list
  useEffect(() => () => { if (frame.current !== undefined) cancelAnimationFrame(frame.current); }, []);
  const width = THUMB_WIDTH[kind];
  // Item heights follow each page's own aspect ratio; offsets let us find the visible items by binary search
  const heights = useMemo(() => sizes.map((s) => (width * s.h) / Math.max(1, s.w) + ITEM_CHROME), [sizes, width]);
  const offsets = useMemo(() => buildOffsets(heights, ITEM_GAP), [heights]);
  const range = visibleItems(offsets, scrollTop, size.height, OVERSCAN);

  // Keep the current item in view when navigation happens elsewhere (scrolling the document, the page box)
  useEffect(() => {
    // The viewport top decides which items are mounted
    if (!scroller) return;
    const top = offsets[current] ?? 0;
    const bottom = top + (heights[current] ?? 0);
    if (top < scroller.scrollTop) scroller.scrollTop = top - ITEM_GAP;
    else if (bottom > scroller.scrollTop + scroller.clientHeight) scroller.scrollTop = bottom - scroller.clientHeight + ITEM_GAP;
  }, [scroller, current, offsets, heights]);

  const indices: number[] = [];
  for (let i = range.first; i <= range.last; i++) indices.push(i);
  return (
    <div ref={ref} className="vd-thumbscroll" style={{ height: "100%", overflow: "auto", padding: 8 }} onScroll={handleScroll} data-testid="thumbnail-list">
      <div className="vd-thumbs--virtual" style={{ height: totalHeight(offsets, sizes.length) }}>
        {indices.map((i) => (
          <ThumbnailItem key={i} docId={docId} revision={revision} kind={kind} index={i} size={sizes[i]} top={offsetOf(offsets, i)} width={width} active={i === current} hidden={isHiddenSlide(hidden, i)} onSelect={onSelect} />
        ))}
      </div>
    </div>
  );
}

/** Start offset of an item (0 when out of range). */
function offsetOf(offsets: Float64Array, i: number): number {
  return offsets[i] ?? 0;
}

/** Total height of the list. */
function totalHeight(offsets: Float64Array, count: number): number {
  return offsets[count] ?? 0;
}

/** True when the slide is flagged hidden. */
function isHiddenSlide(hidden: readonly boolean[] | undefined, i: number): boolean {
  return hidden?.[i] === true;
}

/** "Page 3" or "Slide 3" for assistive technology. */
function getThumbLabel(kind: "page" | "slide", index: number): string {
  return t(kind === "slide" ? "ui.thumb.slide" : "ui.thumb.page", { n: index + 1 });
}

/** Props of one item. */
interface ThumbnailItemProps {
  readonly docId: string;
  readonly revision: number;
  readonly kind: "page" | "slide";
  readonly index: number;
  readonly size: SizePt | undefined;
  readonly top: number;
  readonly width: number;
  readonly active: boolean;
  readonly hidden: boolean;
  readonly onSelect: (index: number) => void;
}

/** One thumbnail button; memoised so scrolling the list does not re-render items that did not change. */
const ThumbnailItem = memo(function ThumbnailItem(props: ThumbnailItemProps): ReactElement {
  // Thumbnails load at low priority so the page being read renders first
  // The image keeps the page's aspect ratio before it loads
  // Hidden slides carry an eye-off mark
  const { docId, revision, kind, index, size, top, width, active, hidden, onSelect } = props;
  // The bitmap is requested at the pixels the box covers on this display, and shown on exactly those pixels
  const dpr = useDevicePixelRatio();
  const scale = thumbnailScale(size, width, dpr);
  const thumb = useThumbnail({ docId, revision, index, scale, enabled: scale !== undefined, priority: 2 });
  const height = size ? (width * size.h) / Math.max(1, size.w) : width;
  return (
    <button
      type="button"
      className={getThumbClass(kind, active)}
      style={{ top }}
      aria-label={getThumbLabel(kind, index)}
      aria-current={active}
      onClick={() => { onSelect(index); }}
      data-testid="thumbnail"
    >
      <span className="vd-thumb__img" style={getThumbBoxStyle(width, height)}>
        {renderThumb(thumb.value, dpr)}
        {renderHiddenMark(hidden)}
      </span>
      {index + 1}
    </button>
  );
});

/**
 * The thumbnail box: centred in its column, but with the offset rounded down to a whole device pixel. A column that is not exactly as wide as the thumbnail
 * (an odd width around an even one) would otherwise put it between two device pixels, and the browser resamples the bitmap to draw it there.
 */
function getThumbBoxStyle(width: number, height: number): CSSProperties {
  return { width, height, padding: 0, display: "block", position: "relative", alignSelf: "flex-start", marginLeft: `round(down, calc((100% - ${width}px) / 2), calc(1px / var(--dpr, 1)))` };
}

/** Active = accent tint (design "Selected-state rule"). */
function getThumbClass(kind: "page" | "slide", active: boolean): string {
  return classNames("vd-thumb", `vd-thumb--${kind}`, active && "is-active");
}

/** The thumbnail pixels, once loaded (an empty white box shows meanwhile), one bitmap pixel per device pixel. */
function renderThumb(bitmap: Parameters<typeof BitmapCanvas>[0]["bitmap"] | undefined, dpr: number): ReactElement | undefined {
  if (!bitmap) return undefined;
  return <BitmapCanvas bitmap={bitmap} className="vd-thumb__canvas" pixelRatio={dpr} />;
}

/** The "hidden slide" mark. */
function renderHiddenMark(hidden: boolean): ReactElement | undefined {
  if (!hidden) return undefined;
  return <span style={{ position: "absolute", right: 4, top: 4, color: "var(--text-muted)" }}><Icon name="eyeoff" size={14} /></span>;
}
