// ThumbnailList (design "ThumbnailList"): page or slide thumbnails with the number under each. Virtualised by the platform list: only
// the thumbnails near the viewport are mounted, and each loads at low priority so the page being read renders first.
import { memo, useCallback, type ReactElement } from "react";
import { FlatList, PixelRatio, Pressable, View } from "react-native";
import type { SizePt } from "@viewdocs/core/domain";
import { planBitmap } from "@viewdocs/core/features";
import { useThumbnail } from "@viewdocs/react";
import { Icon } from "../icons/icon.js";
import { t } from "../i18n.js";
import { useTheme } from "../theme/theme-context.js";
import { BitmapView } from "../viewers/bitmap-view.js";
import { AppText } from "./app-text.js";

/** Image width in layout px: pages use the design's 120, slides a wider column. */
const THUMB_WIDTH = { page: 120, slide: 200 } as const;

/**
 * The scale to request a thumbnail at so its bitmap is exactly as wide as the box it fills on screen, in device pixels (a fixed small
 * scale would be stretched on a high-density display). Undefined until the page size and the box width are known.
 */
export function thumbnailScale(size: SizePt | undefined, widthDp: number, dpr: number): number | undefined {
  if (size === undefined || size.w <= 0 || widthDp <= 0) return undefined;
  return planBitmap(size.w, size.h, Math.round(widthDp * dpr) / size.w).scale;
}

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
export function ThumbnailList({ docId, revision, kind, sizes, current, hidden, onSelect }: ThumbnailListProps): ReactElement {
  // A window of five screens keeps memory low while a long document's thumbnails scroll
  // Items are created on demand by the platform list, so only the thumbnails near the viewport exist
  // `extraData` makes the list redraw when the current page changes, which moves the ring
  const indices = sizes.map((_, i) => i);
  const render = useCallback(
    ({ item }: { readonly item: number }) => <ThumbItem docId={docId} revision={revision} kind={kind} index={item} size={sizes[item]} current={item === current} hidden={hidden?.[item] === true} onSelect={onSelect} />,
    [docId, revision, kind, sizes, current, hidden, onSelect],
  );
  return (
    <FlatList
      data={indices}
      keyExtractor={String}
      renderItem={render}
      initialNumToRender={6}
      windowSize={5}
      extraData={current}
      contentContainerStyle={{ padding: 12, gap: 8 }}
      testID="thumbnail-list"
    />
  );
}

/** Props of one item. */
interface ThumbItemProps {
  readonly docId: string;
  readonly revision: number;
  readonly kind: "page" | "slide";
  readonly index: number;
  readonly size: SizePt | undefined;
  readonly current: boolean;
  readonly hidden: boolean;
  readonly onSelect: (index: number) => void;
}

/** One thumbnail: the image in a box that rings the current item, and its number. */
const ThumbItem = memo(function ThumbItem({ docId, revision, kind, index, size, current, hidden, onSelect }: ThumbItemProps): ReactElement {
  // The box has the page's shape at the column width, so the layout is right before any pixels arrive
  // The thumbnail is requested at exactly its on-screen device pixels, so it is shown 1:1
  const theme = useTheme();
  const dpr = PixelRatio.get();
  const width = THUMB_WIDTH[kind];
  // The box has the page's shape at the column width
  const height = size ? Math.round((width * size.h) / size.w) : Math.round(width * 1.3);
  const thumb = useThumbnail({ docId, revision, index, scale: thumbnailScale(size, width, dpr), enabled: size !== undefined, priority: 2 });
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={getThumbLabel(kind, index)}
      accessibilityState={{ selected: current }}
      onPress={() => { onSelect(index); }}
      style={{ alignItems: "center", padding: 6, borderRadius: theme.radius.md, borderWidth: 2, borderColor: getRingColor(current, theme.colors.accent), backgroundColor: getTint(current, theme.colors["accent-tint"]) }}
      testID="thumbnail-item"
    >
      <View style={{ width, height, backgroundColor: theme.colors.page }}>{renderThumb(thumb.value, width, height)}</View>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 4, marginTop: 4 }}>
        {renderHidden(hidden, theme.colors["text-muted"])}
        <AppText variant="ui-small" muted>{String(index + 1)}</AppText>
      </View>
    </Pressable>
  );
});

/** The accessible name of a thumbnail: "Page 3" or "Slide 3". */
function getThumbLabel(kind: "page" | "slide", index: number): string {
  if (kind === "slide") return t("ui.thumb.slide", { n: index + 1 });
  return t("ui.thumb.page", { n: index + 1 });
}

/** The ring colour: accent for the current item, none for others. */
function getRingColor(current: boolean, accent: string): string {
  if (current) return accent;
  return "transparent";
}

/** The tint behind the current item. */
function getTint(current: boolean, tint: string): string {
  if (current) return tint;
  return "transparent";
}

/** The bitmap, once it has loaded. */
function renderThumb(bitmap: Parameters<typeof BitmapView>[0]["bitmap"] | undefined, width: number, height: number): ReactElement | undefined {
  if (!bitmap) return undefined;
  return <BitmapView bitmap={bitmap} widthDp={width} heightDp={height} />;
}

/** The eye-off mark of a hidden slide. */
function renderHidden(hidden: boolean, color: string): ReactElement | undefined {
  if (!hidden) return undefined;
  return <Icon name="eyeoff" size={14} color={color} />;
}
