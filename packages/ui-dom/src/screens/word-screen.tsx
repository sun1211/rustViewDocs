// WordScreen (design "WordScreen"): TopBar, Sidebar with Thumbs and Outline tabs, continuous pages, StatusBar.
// The same screen shows PDF pages (`PdfScreen` in pdf-screen.tsx): a page is a page, whatever made it (ADR 0021).
import { useCallback, useEffect, useMemo, useState, type ReactElement } from "react";
import type { LinkTarget, OutlineItem } from "@viewdocs/core/domain";
import { filterOutline } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, isFeatureAvailable, useCapabilities, useDocumentUi, useOutline, useSearch, useViewSettings, useViewer, type SidebarTab } from "@viewdocs/react";
import { GoToPopover, PageIndicator } from "../components/bars.js";
import { OutlineFilter, OutlineTree, Sidebar, flattenOutline, type OutlineRow } from "../components/sidebar.js";
import { ThumbnailList } from "../components/thumbnail-list.js";
import { ViewerShell } from "../components/viewer-shell.js";
import { t } from "../i18n.js";
import { commandsForPaged } from "../logic/screen-commands.js";
import { pageInputText, parsePageInput } from "../logic/pager.js";
import { PagedViewer } from "../viewers/paged-viewer.js";
import { renderBanner, renderSearch, renderStatus } from "./chrome.js";
import { applyMoreAction } from "./more-actions.js";
import { PagedTopBar } from "./paged-chrome.js";
import { useCommands, useScreenServices } from "./screen-context.js";
import { usePaged } from "./use-paged.js";
import { useSearchHandoff } from "./use-search-handoff.js";
import { handleLinkOutcome } from "./links.js";

/** Shared empty outline so an unloaded outline keeps a stable identity. */
const NO_OUTLINE: readonly OutlineItem[] = [];
/** Shared empty set of collapsed headings (a filtered outline shows every heading it kept). */
const NO_COLLAPSED: ReadonlySet<string> = new Set();

/** Props of the Word screen. */
export interface WordScreenProps {
  readonly doc: ViewerDocument;
}

/** A Word document. */
export function WordScreen({ doc }: WordScreenProps): ReactElement {
  return <PagedTextScreen doc={doc} kind="word" />;
}

/** Props of the screen shared by documents made of pages of positioned text (Word and PDF). */
export interface PagedTextScreenProps {
  readonly doc: ViewerDocument;
  readonly kind: "word" | "pdf" | "vector" | "design";
}

/** Pages of positioned text: the Word, PDF and vector screens differ only in the kind they ask the engine for (ADR 0021, 0022). */
export function PagedTextScreen({ doc, kind }: PagedTextScreenProps): ReactElement {
  // Pages, sizes and zoom come from the shared paged state
  // The sidebar preference is saved on wide layouts and transient on narrow ones
  // The search hit scrolls to its line
  // Keyboard commands are built from the same pure function as for slides
  // Layout: top bar, banner, search, sidebar (thumbs or outline), pages, status
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const { ui, patch } = useDocumentUi(doc);
  const mode = view?.layout ?? "continuous";
  const paged = usePaged({ docId: doc.id, revision: doc.revision, ui, patch, mode });
  const search = useSearch(doc.id, doc.revision);
  const outline = useOutline(doc.id, doc.revision);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
  const [outlineFilter, setOutlineFilter] = useState("");
  const wide = services.breakpoint === "desktop";
  const sidebarOpen = wide ? (view?.showSidebar ?? true) : drawerOpen;

  // Sidebar toggle: the saved preference on wide layouts, a transient drawer on narrow ones
  const toggleSidebar = useCallback(() => {
    if (wide) void viewer.updateView({ showSidebar: !sidebarOpen });
    else setDrawerOpen(!drawerOpen);
  }, [viewer, wide, sidebarOpen, drawerOpen]);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);

  // A palette result for this document: show its page and open the find bar at it
  useSearchHandoff(ui.pendingFind, patch, search, paged.count > 0, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "page") paged.goTo(loc.index); });

  // Jump to the current search hit: its page, and (continuous) the line it is on
  const hit = search.current;
  const hitKey = hit?.kind === "paged" ? `${hit.index}:${hit.rect.x}:${hit.rect.y}` : "";
  useJumpToHit(hitKey, () => {
    if (hit?.kind === "paged") paged.goTo(hit.index, { offsetCss: hit.rect.y * paged.zoom * (96 / 72) });
  });

  const handleLink = useCallback((target: LinkTarget) => {
    // Core's link policy decides; internal links come back as places to go
    void viewer.activateLink(doc.id, target).then((outcome) => { handleLinkOutcome(outcome, { goPage: (i) => { paged.goTo(i, { smooth: true }); }, notify: services.notify }); }, ignoreGone);
  }, [viewer, doc.id, paged, services.notify]);

  // Keyboard commands for this screen
  const onCommand = useMemo(() => commandsForPaged({
    paged, current: ui.current, openSearch: () => { setSearchOpen(true); }, closeSearch: () => { closeSearch(); }, searchOpen,
    openGoto: () => { setGotoOpen(true); }, closeGoto: () => { setGotoOpen(false); }, gotoOpen,
    toggleSidebar, search, fullscreen: () => { services.host.toggleFullscreen(); }, canFullscreen: services.host.canFullscreen,
  }), [paged, ui.current, searchOpen, gotoOpen, toggleSidebar, search, closeSearch, services.host]);
  useCommands(onCommand);

  const outlineItems = outline.value ?? NO_OUTLINE;
  // The filter keeps matching headings and their parents; while filtering, nothing is collapsed so every match is visible
  const filtering = outlineFilter.trim() !== "";
  const shownItems = useMemo(() => filterOutline(outlineItems, outlineFilter), [outlineItems, outlineFilter]);
  const rows = useMemo(() => flattenOutline(shownItems, filtering ? NO_COLLAPSED : collapsed), [shownItems, filtering, collapsed]);
  const canFullscreen = services.host.canFullscreen && isFeatureAvailable(capabilities, "view.paged");
  const showScrim = !wide && drawerOpen;
  const showStatus = view?.showStatusBar ?? true;
  const closeGoto = (): void => { setGotoOpen(false); };
  const submitGoto = (text: string): boolean => {
    // Valid page numbers navigate; anything else makes the popover shake
    const i = parsePageInput(text, paged.count);
    if (i === undefined) return false;
    paged.goTo(i);
    return true;
  };
  const topBar = (
    <PagedTopBar
      doc={doc} ui={ui} view={viewWithDefaults(view)} capabilities={capabilities} paged={paged} breakpoint={services.breakpoint}
      sidebarOpen={sidebarOpen} searchOpen={searchOpen} canFullscreen={canFullscreen}
      onToggleSidebar={toggleSidebar} onSearch={() => { setSearchOpen(!searchOpen); }} onFullscreen={() => { services.host.toggleFullscreen(); }} onPresent={() => undefined}
      onMoreAction={(action) => { void applyMoreAction(action, { viewer, doc, ui, patch, openPanel: services.openPanel, notify: services.notify }); }}
      onFileClick={() => { services.openPanel("info"); }}
    />
  );

  return (
    <ViewerShell
      topbar={topBar}
      banner={renderBanner(services.loading, doc, viewer)}
      search={renderSearch(searchOpen, search, undefined, closeSearch)}
      sidebar={renderSidebar({ open: sidebarOpen, drawer: !wide, tab: ui.sidebarTab, onTab: (tab) => { patch({ sidebarTab: tab }); }, doc, paged, rows, outlineLoading: outline.pending, filter: outlineFilter, onFilter: setOutlineFilter, collapsed, setCollapsed, goTo: paged.goTo, current: ui.current })}
      scrim={renderDrawerScrim(showScrim, () => { setDrawerOpen(false); })}
      overlay={renderGoTo(gotoOpen, paged.count, closeGoto, submitGoto, ui.current)}
      status={renderStatus(showStatus, t("viewer.page-of", { page: ui.current + 1, count: paged.count }), t(`ui.status.mode-${mode}`), paged.zoom)}
    >
      {renderPages(doc, kind, paged, hit, search.hits, handleLink)}
      {renderPhoneIndicator(services.breakpoint === "phone", ui.current, paged.count)}
    </ViewerShell>
  );
}

/** Preferences, or the defaults before the first snapshot arrives. */
function viewWithDefaults(view: ReturnType<typeof useViewSettings>): NonNullable<ReturnType<typeof useViewSettings>> {
  return view ?? { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true };
}

/** Runs `jump` each time the hit key changes to a real hit (an empty key means "no hit"). */
function useJumpToHit(key: string, jump: () => void): void {
  // Keyed by the hit only: the callback closes over current state but must not re-run when that state changes
  useEffect(() => { if (key !== "") jump(); }, [key]);
}

/** The pages, once their sizes and layout are known. */
function renderPages(doc: ViewerDocument, kind: "word" | "pdf" | "vector" | "design", paged: ReturnType<typeof usePaged>, hit: ReturnType<typeof useSearch>["current"], hits: ReturnType<typeof useSearch>["hits"], onLink: (t: LinkTarget) => void): ReactElement | undefined {
  // Nothing is drawn until sizes are known
  // Then the virtualised list takes over
  if (!paged.sizes || !paged.layout) return undefined;
  return (
    <PagedViewer
      docId={doc.id} revision={doc.revision} kind={kind} sizes={paged.sizes} layout={paged.layout} zoom={paged.zoom}
      scrollRequest={paged.scrollRequest} hits={hits} currentHit={hit} onCurrentChange={paged.onCurrentChange} onZoomBy={paged.zoomBy}
      onLink={onLink} onViewportSize={paged.onViewportSize}
    />
  );
}

/** Floating page number on the phone layout. */
function renderPhoneIndicator(phone: boolean, current: number, total: number): ReactElement | undefined {
  if (!phone || total === 0) return undefined;
  return <PageIndicator page={Number(pageInputText(current))} total={total} />;
}

/** Dark scrim behind the drawer sidebar. */
function renderDrawerScrim(show: boolean, onClose: () => void): ReactElement | undefined {
  if (!show) return undefined;
  return <div className="vd-drawerscrim" onClick={onClose} role="presentation" data-testid="drawer-scrim" />;
}

/** The go-to popover, while open. */
function renderGoTo(open: boolean, total: number, onClose: () => void, onSubmit: (text: string) => boolean, current: number): ReactElement | undefined {
  if (!open || total === 0) return undefined;
  return <GoToPopover noun="page" initial={pageInputText(current)} onSubmit={onSubmit} onClose={onClose} />;
}

/** Inputs of the sidebar renderer. */
interface SidebarInput {
  readonly open: boolean;
  readonly drawer: boolean;
  readonly tab: SidebarTab;
  readonly onTab: (tab: SidebarTab) => void;
  readonly doc: ViewerDocument;
  readonly paged: ReturnType<typeof usePaged>;
  readonly rows: readonly OutlineRow[];
  readonly outlineLoading: boolean;
  /** The outline filter text and its setter. */
  readonly filter: string;
  readonly onFilter: (filter: string) => void;
  readonly collapsed: ReadonlySet<string>;
  readonly setCollapsed: (set: ReadonlySet<string>) => void;
  readonly goTo: (index: number, options?: { readonly smooth?: boolean }) => void;
  readonly current: number;
}

/** Sidebar with Thumbs and Outline tabs. */
function renderSidebar(s: SidebarInput): ReactElement | undefined {
  // Collapsed headings are tracked by key
  // The set is replaced, never mutated
  if (!s.open || !s.paged.sizes) return undefined;
  const sizes = s.paged.sizes;
  const toggle = (row: OutlineRow): void => {
    // Collapsing or expanding a heading changes only the set of collapsed keys
    const next = new Set(s.collapsed);
    if (next.has(row.key)) next.delete(row.key); else next.add(row.key);
    s.setCollapsed(next);
  };
  return (
    <Sidebar tabs={{ active: s.tab, onChange: s.onTab }} drawer={s.drawer}>
      {renderSidebarBody(s, sizes, toggle)}
    </Sidebar>
  );
}

/** Thumbnails or outline, by tab. */
function renderSidebarBody(s: SidebarInput, sizes: NonNullable<ReturnType<typeof usePaged>["sizes"]>, toggle: (row: OutlineRow) => void): ReactElement {
  // Outline rows were flattened by the caller
  // An empty outline gets a short explanation
  if (s.tab === "thumbs") {
    return <ThumbnailList docId={s.doc.id} revision={s.doc.revision} kind="page" sizes={sizes} current={s.current} onSelect={(i) => { s.goTo(i); }} />;
  }
  // A document with no headings has nothing to filter; a filter that matches nothing says so
  if (s.rows.length === 0 && s.filter.trim() === "" && !s.outlineLoading) return <p className="vd-state__text" style={{ padding: 8 }}>{t("ui.outline.empty")}</p>;
  return (
    <>
      <OutlineFilter value={s.filter} onChange={s.onFilter} />
      {renderOutlineBody(s, toggle)}
    </>
  );
}

/** The tree, or "No headings match." when a filter removed everything. */
function renderOutlineBody(s: SidebarInput, toggle: (row: OutlineRow) => void): ReactElement {
  if (s.rows.length === 0 && s.filter.trim() !== "") return <p className="vd-state__text" style={{ padding: 8 }} data-testid="outline-filter-none">{t("ui.outline.filter-none")}</p>;
  return <OutlineTree rows={s.rows} activeKey={activeOutlineKey(s.rows, s.current)} onSelect={(row) => { s.goTo(row.target.index, { smooth: true }); }} onToggle={toggle} />;
}

/** The outline row holding the current page: the last heading at or before it. */
export function activeOutlineKey(rows: readonly OutlineRow[], current: number): string | undefined {
  let key: string | undefined;
  for (const row of rows) {
    // Rows are in document order, so the last one not past the current page is the section being read
    if (row.target.index <= current) key = row.key;
  }
  return key;
}
