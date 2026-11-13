// The screen of documents made of pages of positioned content (Word, PDF, vector, design): top bar, find bar, the pages, a drawer
// with thumbnails and the outline, a floating page chip and the More sheet (design "MobileScreen"). A page is a page, whatever made it (ADR 0021).
import { useCallback, useEffect, useState, type ReactElement } from "react";
import { View } from "react-native";
import type { LinkTarget, OutlineItem } from "@viewdocs/core/domain";
import { pageInputText, parsePageInput } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, useCapabilities, useDocumentUi, useOutline, useSearch, useSearchHandoff, useViewSettings, useViewer, type SidebarTab } from "@viewdocs/react";
import { Drawer } from "../components/drawer.js";
import { GoToDialog } from "../components/go-to-dialog.js";
import { LoadingBar } from "../components/loading-bar.js";
import { OutlineList } from "../components/outline-list.js";
import { PageIndicator } from "../components/page-indicator.js";
import { SearchBar } from "../components/search-bar.js";
import { ThumbnailList } from "../components/thumbnail-list.js";
import { TopBar } from "../components/top-bar.js";
import type { MoreAction } from "../logic/more-items.js";
import { PagedViewer } from "../viewers/paged-viewer.js";
import { handleLinkOutcome } from "./links.js";
import { applyMoreAction } from "./more-actions.js";
import { MoreSheet } from "./more-sheet.js";
import { useScreenServices } from "./screen-context.js";
import { usePaged, type PagedState } from "./use-paged.js";
import { useOtherDocuments } from "./use-other-documents.js";

/** Shared empty outline so an unloaded outline keeps a stable identity. */
const NO_OUTLINE: readonly OutlineItem[] = [];

/** Props of the screen. */
export interface PagedTextScreenProps {
  readonly doc: ViewerDocument;
  readonly kind: "word" | "pdf" | "vector" | "design";
}

/** Pages of positioned content: the Word, PDF and vector screens differ only in the kind they ask the engine for. */
export function PagedTextScreen({ doc, kind }: PagedTextScreenProps): ReactElement {
  // 1. State: the paged layout, the find bar, the go-to box, the drawer and the More sheet
  // 2. A palette result addressed to this document shows its page and opens the find bar on the matched word
  // 3. The current search hit scrolls its page and line into view
  // 4. Links go through the policy in core: internal ones come back as places to go, others are handled there
  // 5. Layout: top bar, loading bar, find bar, pages with the page chip and drawer over them, then dialogs
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const { ui, patch } = useDocumentUi(doc);
  // A phone shows one column or one page; the saved layout is honoured where it fits the width
  const mode = getMode(view?.layout ?? "continuous", services.tablet);
  const paged = usePaged({ docId: doc.id, revision: doc.revision, ui, patch, mode });
  const search = useSearch(doc.id, doc.revision);
  const outline = useOutline(doc.id, doc.revision);
  const outlineItems = outline.value ?? NO_OUTLINE;
  const others = useOtherDocuments(doc.id);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);

  // A palette result for this document: show its page and open the find bar at it
  useSearchHandoff(ui.pendingFind, patch, search, paged.count > 0, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "page") paged.goTo(loc.index); });
  // Jump to the current search hit: its page, and the line it is on
  const hit = search.current;
  const hitKey = hit?.kind === "paged" ? `${hit.index}:${hit.rect.x}:${hit.rect.y}` : "";
  useJumpToHit(hitKey, () => { if (hit?.kind === "paged") paged.goTo(hit.index, { offsetCss: hit.rect.y * paged.zoom * (96 / 72) }); });

  const handleLink = useCallback((target: LinkTarget) => {
    // Core's link policy decides; internal links come back as places to go
    void viewer.activateLink(doc.id, target).then((outcome) => { handleLinkOutcome(outcome, { goPage: (i) => { paged.goTo(i, { smooth: true }); }, notify: services.notify }); }, ignoreGone);
  }, [viewer, doc.id, paged, services.notify]);
  const handleMore = useCallback((action: MoreAction) => {
    setMoreOpen(false);
    void applyMoreAction(action, { viewer, doc, ui, patch, openInfo: services.openInfo, notify: services.notify }).catch(ignoreGone);
  }, [viewer, doc, ui, patch, services]);

  return (
    <View style={{ flex: 1 }} testID={`screen-${kind}`}>
      <TopBar
        name={doc.name} kind={doc.kind}
        onToggleSidebar={() => { setDrawerOpen(!drawerOpen); }} sidebarOpen={drawerOpen}
        position={getPosition(paged.count, ui.current)} onPosition={() => { setGotoOpen(true); }}
        onSearch={() => { toggleSearch(searchOpen, setSearchOpen, closeSearch); }} searchOpen={searchOpen}
        onMore={() => { setMoreOpen(true); }} onName={services.openInfo}
      />
      {renderLoading(services.loading)}
      {renderSearch(searchOpen, search, closeSearch)}
      <View style={{ flex: 1 }}>
        {renderPages(doc, kind, paged, hit, search.hits, handleLink)}
        {renderIndicator(ui.current, paged.count)}
        {renderDrawer(drawerOpen, doc, paged, outlineItems, outline.pending, ui.sidebarTab, ui.current, (tab) => { patch({ sidebarTab: tab }); }, () => { setDrawerOpen(false); })}
      </View>
      {renderGoTo(gotoOpen, paged, ui.current, () => { setGotoOpen(false); })}
      {renderMore(moreOpen, doc, view, capabilities, others, handleMore, services, () => { setMoreOpen(false); })}
    </View>
  );
}

/** Phones show a column or one page; the two-page spread needs a tablet. */
function getMode(layout: "continuous" | "single" | "facing", tablet: boolean): "continuous" | "single" | "facing" {
  if (layout === "facing" && !tablet) return "continuous";
  return layout;
}

/** The "3 / 24" text of the position chip. */
function getPosition(count: number, current: number): string | undefined {
  if (count === 0) return undefined;
  return `${pageInputText(current)} / ${count}`;
}

/** Opens or closes the find bar. */
function toggleSearch(open: boolean, setOpen: (open: boolean) => void, close: () => void): void {
  if (open) close();
  else setOpen(true);
}

/** Runs `jump` each time the hit key changes to a real hit (an empty key means "no hit"). */
function useJumpToHit(key: string, jump: () => void): void {
  // Keyed by the hit only: the callback closes over current state but must not re-run when that state changes
  useEffect(() => { if (key !== "") jump(); }, [key]);
}

/** The loading bar under the top bar while a file opens. */
function renderLoading(loading: boolean): ReactElement | undefined {
  if (!loading) return undefined;
  return <LoadingBar />;
}

/** The find bar, while open. */
function renderSearch(open: boolean, search: ReturnType<typeof useSearch>, onClose: () => void): ReactElement | undefined {
  if (!open) return undefined;
  return <SearchBar search={search} onClose={onClose} />;
}

/** The pages, once their sizes and layout are known. */
function renderPages(doc: ViewerDocument, kind: "word" | "pdf" | "vector" | "design", paged: PagedState, hit: ReturnType<typeof useSearch>["current"], hits: ReturnType<typeof useSearch>["hits"], onLink: (t: LinkTarget) => void): ReactElement | undefined {
  // Until the page sizes arrive only the viewport is measured, so the fit modes can compute their zoom the moment sizes are known
  // Nothing is drawn until sizes are known
  if (!paged.sizes || !paged.layout) return <View style={{ flex: 1 }} onLayout={(e) => { paged.onViewportSize(e.nativeEvent.layout); }} />;
  return (
    <PagedViewer
      docId={doc.id} revision={doc.revision} kind={kind} sizes={paged.sizes} layout={paged.layout} zoom={paged.zoom}
      scrollRequest={paged.scrollRequest} hits={hits} currentHit={hit} onCurrentChange={paged.onCurrentChange} onZoomBy={paged.zoomBy}
      onLink={onLink} onViewportSize={paged.onViewportSize}
    />
  );
}

/** Floating page number: the page box is a button in the top bar. */
function renderIndicator(current: number, total: number): ReactElement | undefined {
  if (total === 0) return undefined;
  return <PageIndicator page={current + 1} total={total} />;
}

/** The drawer with thumbnails or the outline, while open. */
function renderDrawer(open: boolean, doc: ViewerDocument, paged: PagedState, outline: readonly OutlineItem[], outlineLoading: boolean, tab: SidebarTab, current: number, onTab: (tab: SidebarTab) => void, onClose: () => void): ReactElement | undefined {
  // Thumbnails and the outline both close the drawer after a choice, so the page is visible at once
  // The drawer needs the page sizes for the thumbnails; without them there is nothing to show yet
  if (!open || !paged.sizes) return undefined;
  const sizes = paged.sizes;
  return (
    <Drawer tabs={{ active: tab, onChange: onTab }} onClose={onClose}>
      {renderDrawerBody(tab, doc, sizes, outline, outlineLoading, current, (index, smooth) => { paged.goTo(index, { smooth }); onClose(); })}
    </Drawer>
  );
}

/** Thumbnails or outline, by tab. Picking an entry goes there and closes the drawer. */
function renderDrawerBody(tab: SidebarTab, doc: ViewerDocument, sizes: NonNullable<PagedState["sizes"]>, outline: readonly OutlineItem[], loading: boolean, current: number, go: (index: number, smooth: boolean) => void): ReactElement {
  if (tab === "thumbs") return <ThumbnailList docId={doc.id} revision={doc.revision} kind="page" sizes={sizes} current={current} onSelect={(i) => { go(i, false); }} />;
  return <OutlineList items={outline} loading={loading} current={current} onSelect={(target) => { go(target.index, true); }} />;
}

/** The go-to box, while open. */
function renderGoTo(open: boolean, paged: PagedState, current: number, onClose: () => void): ReactElement | undefined {
  // An unparsable number keeps the box open so the user can correct it
  if (!open || paged.count === 0) return undefined;
  const submit = (text: string): boolean => {
    // Valid page numbers navigate; anything else keeps the box open
    const i = parsePageInput(text, paged.count);
    if (i === undefined) return false;
    paged.goTo(i);
    onClose();
    return true;
  };
  return <GoToDialog noun="page" initial={pageInputText(current)} onSubmit={submit} onClose={onClose} />;
}

/** The More sheet, while open. */
function renderMore(open: boolean, doc: ViewerDocument, view: ReturnType<typeof useViewSettings>, capabilities: ReturnType<typeof useCapabilities>, others: readonly ViewerDocument[], onAction: (a: MoreAction) => void, services: ReturnType<typeof useScreenServices>, onClose: () => void): ReactElement | undefined {
  if (!open || !view) return undefined;
  return <MoreSheet doc={doc} view={view} capabilities={capabilities} notesOpen={false} others={others} onAction={onAction} onActivate={(id) => { onClose(); void services.activate(id); }} onOpenFile={() => { onClose(); void services.pickAndOpen(); }} onClose={onClose} />;
}
