// SlidesScreen (design "SlidesScreen"): TopBar with Present, slide thumbnails, one slide fit to the window, Notes strip.
import { useCallback, useEffect, useMemo, useState, type ReactElement } from "react";
import type { LinkTarget, SlideInfo } from "@viewdocs/core/domain";
import type { ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, useCapabilities, useDocumentUi, usePageSizes, useSearch, useThumbnail, useViewSettings, useViewer } from "@viewdocs/react";
import { GoToPopover, NotesPanel } from "../components/bars.js";
import { Sidebar } from "../components/sidebar.js";
import { SlideGrid, type SlideGridItem } from "../components/slideshow-parts.js";
import { ThumbnailList, thumbnailScale } from "../components/thumbnail-list.js";
import { useDevicePixelRatio, useElement, useElementSize, useSettled } from "../dom-hooks.js";
import { ViewerShell } from "../components/viewer-shell.js";
import { t } from "../i18n.js";
import type { Command } from "../logic/keys.js";
import { pageInputText, parsePageInput } from "../logic/pager.js";
import { commandsForPaged } from "../logic/screen-commands.js";
import { BitmapCanvas } from "../viewers/bitmap-canvas.js";
import { PagedViewer } from "../viewers/paged-viewer.js";
import { renderBanner, renderSearch, renderStatus } from "./chrome.js";
import { handleLinkOutcome } from "./links.js";
import { applyMoreAction, reopenHandler } from "./more-actions.js";
import { PagedTopBar } from "./paged-chrome.js";
import { useCommands, useScreenServices } from "./screen-context.js";
import { usePaged } from "./use-paged.js";
import { useSearchHandoff } from "./use-search-handoff.js";

/** Props of the screen. */
export interface SlidesScreenProps {
  readonly doc: ViewerDocument;
}

/** Shared empty list of slide infos before they load. */
const NO_INFOS: readonly SlideInfo[] = [];

/** A presentation. */
export function SlidesScreen({ doc }: SlidesScreenProps): ReactElement {
  // Slides use the shared paged state in single-slide mode
  // Search hits move to the slide that holds them
  // Present starts at the current slide
  // Notes, grid and present are slide-only commands
  // Layout: top bar, sidebar of thumbnails, stage, notes strip
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const { ui, patch } = useDocumentUi(doc);
  // Slides are shown one at a time, fitted to the window until the user zooms
  const paged = usePaged({ docId: doc.id, revision: doc.revision, ui, patch, mode: "single" });
  const search = useSearch(doc.id, doc.revision);
  const [infos, setInfos] = useState<readonly SlideInfo[]>(NO_INFOS);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const wide = services.breakpoint === "desktop";
  const sidebarOpen = wide ? (view?.showSidebar ?? true) : drawerOpen;

  // Titles, notes and hidden flags of every slide, fetched once per revision
  useEffect(() => {
    let cancelled = false;
    void viewer.slideInfos(doc.id).then((list) => { if (!cancelled) setInfos(list); }, ignoreGone);
    return () => { cancelled = true; };
  }, [viewer, doc.id, doc.revision]);

  const present = useCallback(() => { void viewer.startShow(doc.id, { fromSlide: ui.current }); }, [viewer, doc.id, ui.current]);
  const toggleSidebar = useCallback(() => {
    if (wide) void viewer.updateView({ showSidebar: !sidebarOpen }); else setDrawerOpen(!drawerOpen);
  }, [viewer, wide, sidebarOpen, drawerOpen]);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);

  // A palette result for this deck: show its slide and open the find bar at it
  useSearchHandoff(ui.pendingFind, patch, search, paged.count > 0, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "slide") paged.goTo(loc.index); });

  // A search hit lives on a slide: show that slide
  const hit = search.current;
  const hitSlide = hit?.kind === "paged" ? hit.index : -1;
  useEffect(() => { if (hitSlide >= 0) paged.goTo(hitSlide); }, [hitSlide]);

  const handleLink = useCallback((target: LinkTarget) => {
    void viewer.activateLink(doc.id, target).then((outcome) => { handleLinkOutcome(outcome, { goSlide: (i) => { paged.goTo(i); }, notify: services.notify }); }, ignoreGone);
  }, [viewer, doc.id, paged, services.notify]);

  // Keyboard: the shared paged commands plus notes, grid and present
  const base = useMemo(() => commandsForPaged({
    paged, current: ui.current, openSearch: () => { setSearchOpen(true); }, closeSearch, searchOpen, openGoto: () => { setGotoOpen(true); }, closeGoto: () => { setGotoOpen(false); },
    gotoOpen, toggleSidebar, search, fullscreen: present, canFullscreen: true,
  }), [paged, ui.current, searchOpen, gotoOpen, toggleSidebar, search, closeSearch, present]);
  const onCommand = useCallback((command: Command) => {
    // Notes toggle first, then grid, then present; the rest are shared
    if (command === "toggle-notes") patch({ notesOpen: !ui.notesOpen });
    else if (command === "toggle-grid") patch({ gridOpen: !ui.gridOpen });
    else if (command === "present") present();
    else if (command === "escape" && ui.gridOpen) patch({ gridOpen: false });
    else base(command);
  }, [base, patch, ui.notesOpen, ui.gridOpen, present]);
  useCommands(onCommand);

  const hidden = useMemo(() => infos.map((i) => i.hidden), [infos]);
  const notes = infos[ui.current]?.notes ?? "";
  const prefs = view ?? DEFAULT_VIEW;
  const showStatus = prefs.showStatusBar;
  const showScrim = !wide && drawerOpen;
  const closeGoto = (): void => { setGotoOpen(false); };
  const submitGoto = (text: string): boolean => {
    // Valid slide numbers navigate; anything else makes the popover shake
    const i = parsePageInput(text, paged.count);
    if (i === undefined) return false;
    paged.goTo(i);
    return true;
  };

  return (
    <ViewerShell
      topbar={(
        <PagedTopBar
          doc={doc} ui={ui} view={prefs} capabilities={capabilities} paged={paged} breakpoint={services.breakpoint}
          sidebarOpen={sidebarOpen} searchOpen={searchOpen} canFullscreen={false}
          onToggleSidebar={toggleSidebar} onSearch={() => { setSearchOpen(!searchOpen); }} onFullscreen={present} onPresent={present}
          onMoreAction={(action) => { void applyMoreAction(action, { viewer, doc, ui, patch, openPanel: services.openPanel, notify: services.notify, reopenAsText: reopenHandler(services.host) }); }}
          onFileClick={() => { services.openPanel("info"); }}
        />
      )}
      banner={renderBanner(services.loading, doc, viewer)}
      search={renderSearch(searchOpen, search, undefined, closeSearch)}
      sidebar={renderSlideSidebar(sidebarOpen, !wide, doc, paged, ui.current, hidden)}
      scrim={renderScrim(showScrim, () => { setDrawerOpen(false); })}
      overlay={renderGoTo(gotoOpen, paged.count, closeGoto, submitGoto, ui.current)}
      status={renderStatus(showStatus, t("viewer.slide-of", { slide: ui.current + 1, count: paged.count }), undefined, undefined)}
    >
      <div className="vd-slidestage">
        <div className="vd-slidestage__view">{renderStage(ui.gridOpen, doc, paged, hit, search.hits, handleLink, ui.current, (i) => { paged.goTo(i); patch({ gridOpen: false }); }, hidden)}</div>
        <NotesPanel open={ui.notesOpen} text={notes} onToggle={() => { patch({ notesOpen: !ui.notesOpen }); }} />
      </div>
    </ViewerShell>
  );
}

/** Preferences before the first snapshot. */
const DEFAULT_VIEW = { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true } as const;

/** The slide, or the grid of all slides (key G). */
function renderStage(
  grid: boolean, doc: ViewerDocument, paged: ReturnType<typeof usePaged>, hit: ReturnType<typeof useSearch>["current"], hits: ReturnType<typeof useSearch>["hits"],
  onLink: (t: LinkTarget) => void, current: number, onPick: (i: number) => void, hidden: readonly boolean[],
): ReactElement | undefined {
  // The grid replaces the slide until one is picked
  // The viewer shows exactly one slide in single mode
  if (!paged.sizes || !paged.layout) return undefined;
  if (grid) return <SlideGridView doc={doc} count={paged.count} current={current} hidden={hidden} onPick={onPick} />;
  return (
    <PagedViewer
      docId={doc.id} revision={doc.revision} kind="slides" sizes={paged.sizes} layout={paged.layout} zoom={paged.zoom} scrollRequest={undefined}
      hits={hits} currentHit={hit} onCurrentChange={paged.onCurrentChange} onZoomBy={paged.zoomBy} onLink={onLink} onViewportSize={paged.onViewportSize}
    />
  );
}

/** The grid view: every slide as a thumbnail; a click jumps to it and returns to the normal view. */
function SlideGridView({ doc, count, current, hidden, onPick }: { readonly doc: ViewerDocument; readonly count: number; readonly current: number; readonly hidden: readonly boolean[]; readonly onPick: (i: number) => void }): ReactElement {
  // Thumbnails are small and load at low priority
  const items: SlideGridItem[] = Array.from({ length: count }, (_, i) => ({ index: i, hidden: hidden[i] === true, thumbnail: <GridThumb key={i} docId={doc.id} revision={doc.revision} index={i} /> }));
  return (
    <div style={{ height: "100%", overflow: "auto" }}>
      <SlideGrid items={items} active={current} onSelect={onPick} />
    </div>
  );
}

/** One slide in the grid; thumbnails load as the cell scrolls into the rendered range (low priority). */
function GridThumb({ docId, revision, index }: { readonly docId: string; readonly revision: number; readonly index: number }): ReactElement {
  // The cell's width comes from the grid: the thumbnail is requested at that many device pixels (once the width stops changing) and shown on them
  const dpr = useDevicePixelRatio();
  const [box, boxRef] = useElement<HTMLSpanElement>();
  const width = useSettled(useElementSize(box).width, 120);
  const size = usePageSizes(docId, revision).value?.[index];
  const scale = thumbnailScale(size, width, dpr);
  // Nothing is requested until the size and the width are known
  const thumb = useThumbnail({ docId, revision, index, scale, enabled: scale !== undefined, priority: 2 });
  return <span ref={boxRef} className="vd-thumb__img" style={{ padding: 0, aspectRatio: "16 / 9", display: "block" }}>{renderGridBitmap(thumb.value, dpr)}</span>;
}

/** The thumbnail pixels, once loaded, one bitmap pixel per device pixel. */
function renderGridBitmap(bitmap: Parameters<typeof BitmapCanvas>[0]["bitmap"] | undefined, dpr: number): ReactElement | undefined {
  if (!bitmap) return undefined;
  return <BitmapCanvas bitmap={bitmap} className="vd-thumb__canvas" pixelRatio={dpr} />;
}

/** The sidebar of slide thumbnails (always on, no tabs). */
function renderSlideSidebar(open: boolean, drawer: boolean, doc: ViewerDocument, paged: ReturnType<typeof usePaged>, current: number, hidden: readonly boolean[]): ReactElement | undefined {
  // Slides always have the thumbnail sidebar
  // No tabs for slides
  if (!open || !paged.sizes) return undefined;
  return (
    <Sidebar drawer={drawer}>
      <ThumbnailList docId={doc.id} revision={doc.revision} kind="slide" sizes={paged.sizes} current={current} hidden={hidden} onSelect={(i) => { paged.goTo(i); }} />
    </Sidebar>
  );
}

/** Scrim behind a drawer sidebar. */
function renderScrim(show: boolean, onClose: () => void): ReactElement | undefined {
  if (!show) return undefined;
  return <div className="vd-drawerscrim" onClick={onClose} role="presentation" />;
}

/** The go-to popover, while open. */
function renderGoTo(open: boolean, total: number, onClose: () => void, onSubmit: (text: string) => boolean, current: number): ReactElement | undefined {
  if (!open || total === 0) return undefined;
  return <GoToPopover noun="slide" initial={pageInputText(current)} onSubmit={onSubmit} onClose={onClose} />;
}
