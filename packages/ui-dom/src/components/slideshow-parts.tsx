// SlideshowOverlay and SlideGrid (design "SlideshowOverlay", "SlideGrid").
import type { ReactElement } from "react";
import { t } from "../i18n.js";
import { classNames } from "../logic/class-names.js";
import { IconButton } from "./icon-button.js";

/** Props of the slideshow control bar. */
export interface SlideshowOverlayProps {
  readonly page: number;
  readonly total: number;
  readonly onPrevious: () => void;
  readonly onNext: () => void;
  readonly onExit: () => void;
}

/** Rounded control over the black stage: previous, "n / total", next, exit. It fades out after inactivity. */
export function SlideshowOverlay({ page, total, onPrevious, onNext, onExit }: SlideshowOverlayProps): ReactElement {
  // The bar is a toolbar: previous, count, next, exit
  // Texts and shortcuts go in the tooltips
  return (
    <div className="vd-showbar" role="toolbar" aria-label={t("ui.show.controls")} data-testid="show-bar">
      <IconButton icon="left" label={t("ui.show.previous")} shortcut="←" onClick={onPrevious} testId="show-previous" />
      <span className="vd-tabnum" data-testid="show-count">{t("ui.show.count", { current: page, total })}</span>
      <IconButton icon="right" label={t("ui.show.next")} shortcut="→" onClick={onNext} testId="show-next" />
      <IconButton icon="close" label={t("ui.show.exit")} shortcut="Esc" onClick={onExit} testId="show-exit" />
    </div>
  );
}

/** One cell of the slide grid. */
export interface SlideGridItem {
  readonly index: number;
  readonly hidden: boolean;
  readonly thumbnail: ReactElement;
}

/** Props of the slide grid. */
export interface SlideGridProps {
  readonly items: readonly SlideGridItem[];
  readonly active: number;
  readonly onSelect: (index: number) => void;
}

/** All slides as a grid on the canvas; a click jumps to the slide and returns to the normal view (key G). */
export function SlideGrid({ items, active, onSelect }: SlideGridProps): ReactElement {
  // A listbox of slide thumbnails
  // Selection returns to the normal view
  return (
    <div className="vd-slidegrid" role="listbox" aria-label={t("ui.slide-grid.label")} data-testid="slide-grid">
      {items.map((item) => <SlideGridCell key={item.index} item={item} active={item.index === active} onSelect={onSelect} />)}
    </div>
  );
}

/** One slide in the grid. */
function SlideGridCell({ item, active, onSelect }: { readonly item: SlideGridItem; readonly active: boolean; readonly onSelect: (i: number) => void }): ReactElement {
  // The slide number sits under the thumbnail
  return (
    <button type="button" role="option" aria-selected={active} className={getGridCellClass(active)} aria-label={t("ui.thumb.slide", { n: item.index + 1 })} onClick={() => { onSelect(item.index); }} data-testid="slide-grid-item">
      {item.thumbnail}
      {item.index + 1}
    </button>
  );
}

/** The current slide uses the selected-state look. */
function getGridCellClass(active: boolean): string {
  return classNames("vd-thumb", "vd-thumb--slide", active && "is-active");
}
