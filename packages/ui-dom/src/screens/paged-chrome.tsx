// The top bar of a paged document (Word, Slides): wires pager, zoom, fit and the More menu from screen state.
import type { ReactElement } from "react";
import type { ViewerDocument } from "@viewdocs/core/services";
import type { ViewSettings } from "@viewdocs/core/domain";
import type { PlatformCapabilities } from "@viewdocs/core/features";
import type { DocumentUi } from "@viewdocs/react";
import { TopBar } from "../components/top-bar.js";
import type { Breakpoint } from "../dom-hooks.js";
import { t } from "../i18n.js";
import { zoomLabel } from "../logic/fit.js";
import { buildMoreItems, type MoreAction } from "../logic/more-items.js";
import { pageInputText, parsePageInput } from "../logic/pager.js";
import { useScreenServices } from "./screen-context.js";
import type { PagedState } from "./use-paged.js";

/** Inputs of the bar. */
export interface PagedTopBarProps {
  readonly doc: ViewerDocument;
  readonly ui: DocumentUi;
  readonly view: ViewSettings;
  readonly capabilities: PlatformCapabilities | undefined;
  readonly paged: PagedState;
  readonly breakpoint: Breakpoint;
  readonly sidebarOpen: boolean;
  readonly searchOpen: boolean;
  readonly canFullscreen: boolean;
  readonly onToggleSidebar: () => void;
  readonly onSearch: () => void;
  readonly onFullscreen: () => void;
  readonly onPresent: () => void;
  readonly onMoreAction: (action: MoreAction) => void;
  readonly onFileClick: () => void;
}

/** Builds the top bar for a Word or Slides document. */
export function PagedTopBar(p: PagedTopBarProps): ReactElement {
  // The pager works on 1-based numbers
  // The same bar serves Word and Slides
  // Phone: no zoom, no fit, no Present
  const { doc, ui, paged, breakpoint } = p;
  // An embedding shell owns the theme and may offer "reopen with the text editor"
  const { host } = useScreenServices();
  const phone = breakpoint === "phone";
  const noun = doc.kind === "slides" ? "slide" : "page";
  // The pager shows 1-based numbers; typed input is parsed against the page count
  const onSubmit = (text: string): boolean => {
    // Typed text is checked against the page count
    // An invalid number returns false and the box shakes
    const index = parsePageInput(text, paged.count);
    if (index === undefined) return false;
    paged.goTo(index);
    return true;
  };
  const labels = { width: t("ui.fit.width"), page: t("ui.fit.page") };
  return (
    <TopBar
      kind={doc.kind}
      name={doc.name}
      phone={phone}
      sidebarOpen={p.sidebarOpen}
      searchOpen={p.searchOpen}
      pager={{ value: Number(pageInputText(ui.current)), total: paged.count, noun, onSubmit, onPrevious: () => { paged.goTo(ui.current - 1); }, onNext: () => { paged.goTo(ui.current + 1); } }}
      zoom={getZoomProps(p, phone, labels)}
      fit={getFitProps(p, phone)}
      canFullscreen={p.canFullscreen}
      moreItems={buildMoreItems({ kind: doc.kind, view: p.view, capabilities: p.capabilities, notesOpen: ui.notesOpen, embedded: host.shell === "embedded", canReopenAsText: host.reopenAsText !== undefined })}
      onToggleSidebar={p.onToggleSidebar}
      onSearch={p.onSearch}
      onFullscreen={p.onFullscreen}
      onPresent={p.onPresent}
      onMoreAction={p.onMoreAction}
      onFileClick={p.onFileClick}
    />
  );
}

/** Zoom controls, except on the phone (pinch to zoom). Tablet widths merge the fit options into the dropdown. */
function getZoomProps(p: PagedTopBarProps, phone: boolean, labels: { readonly width: string; readonly page: string }): React.ComponentProps<typeof TopBar>["zoom"] {
  // The zoom label is the percentage or the fit mode name
  if (phone) return undefined;
  const { paged, ui } = p;
  return {
    zoom: paged.zoom, fit: ui.fit, label: zoomLabel(ui.fit, paged.zoom, labels), mergeFit: p.breakpoint === "tablet",
    onZoomIn: paged.zoomIn, onZoomOut: paged.zoomOut, onZoom: paged.setZoom, onFit: paged.setFit,
  };
}

/** The separate Fit dropdown, on wide layouts only. */
function getFitProps(p: PagedTopBarProps, phone: boolean): React.ComponentProps<typeof TopBar>["fit"] {
  if (phone || p.breakpoint === "tablet") return undefined;
  return { fit: p.ui.fit, onFit: p.paged.setFit, onActual: () => { p.paged.setZoom(1); } };
}
