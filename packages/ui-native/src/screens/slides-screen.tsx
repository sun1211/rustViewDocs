// The PowerPoint screen on a phone (design "MobileSlidesScreen"): the slide fills the width, the notes panel collapses under it, and the
// bottom bar carries previous, next, all slides and Present. Swipe sideways to change slide; the slide show is a full-screen mode.
import { useCallback, useEffect, useState, type ReactElement } from "react";
import { View, useWindowDimensions, type GestureResponderEvent } from "react-native";
import type { LinkTarget, SlideInfo } from "@viewdocs/core/domain";
import { pageInputText, parsePageInput } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, useCapabilities, useDocumentUi, useSearch, useSearchHandoff, useSlideShow, useViewSettings, useViewer } from "@viewdocs/react";
import { AppText } from "../components/app-text.js";
import { BottomSheet } from "../components/bottom-sheet.js";
import { GoToDialog } from "../components/go-to-dialog.js";
import { LoadingBar } from "../components/loading-bar.js";
import { SearchBar } from "../components/search-bar.js";
import { SlideNav } from "../components/slide-nav.js";
import { ThumbnailList } from "../components/thumbnail-list.js";
import { TopBar } from "../components/top-bar.js";
import { t } from "../i18n.js";
import type { MoreAction } from "../logic/more-items.js";
import { useTheme } from "../theme/theme-context.js";
import { PagedViewer } from "../viewers/paged-viewer.js";
import { handleLinkOutcome } from "./links.js";
import { applyMoreAction } from "./more-actions.js";
import { MoreSheet } from "./more-sheet.js";
import { useScreenServices } from "./screen-context.js";
import { useOtherDocuments } from "./use-other-documents.js";
import { usePaged } from "./use-paged.js";

/** A horizontal movement of at least this many layout px (and mostly sideways) counts as a swipe. */
const SWIPE_DISTANCE = 56;

/** Props of the screen. */
export interface SlidesScreenProps {
  readonly doc: ViewerDocument;
}

/** A presentation. */
export function SlidesScreen({ doc }: SlidesScreenProps): ReactElement {
  // Zoom is pinch only; the fit mode brings the whole slide back
  // Present starts the engine's show from the slide being read
  // The grid and the go-to box are the only ways to jump far; swipes and the arrows step one slide
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const show = useSlideShow();
  const { ui, patch } = useDocumentUi(doc);
  // Slides are always shown one at a time, fit to the screen until the user pinches
  const paged = usePaged({ docId: doc.id, revision: doc.revision, ui, patch, mode: "single" });
  const search = useSearch(doc.id, doc.revision);
  const others = useOtherDocuments(doc.id);
  // The slide grid takes most of the screen, so three 16:9 thumbnails fit without scrolling
  const { height } = useWindowDimensions();
  const infos = useSlideInfos(doc.id, doc.revision);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);
  useSearchHandoff(ui.pendingFind, patch, search, paged.count > 0, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "page" || loc.kind === "slide") paged.goTo(loc.index); });
  // The current search hit shows its slide
  const hit = search.current;
  const hitKey = hit?.kind === "paged" ? `${hit.index}:${hit.rect.x}:${hit.rect.y}` : "";
  useEffect(() => { if (hit?.kind === "paged") paged.goTo(hit.index); }, [hitKey]);

  const handleLink = useCallback((target: LinkTarget) => {
    // Core's link policy decides; internal links come back as slides to go to
    void viewer.activateLink(doc.id, target).then((outcome) => { handleLinkOutcome(outcome, { goSlide: (i) => { paged.goTo(i); }, notify: services.notify }); }, ignoreGone);
  }, [viewer, doc.id, paged, services.notify]);
  const handleMore = useCallback((action: MoreAction) => {
    setMoreOpen(false);
    void applyMoreAction(action, { viewer, doc, ui, patch, openInfo: services.openInfo, notify: services.notify }).catch(ignoreGone);
  }, [viewer, doc, ui, patch, services]);
  const go = (delta: number): void => { paged.goTo(ui.current + delta); };
  // The notes of the slide being read (empty for slides without notes)
  const notes = infos[ui.current]?.notes;

  return (
    <View style={{ flex: 1 }} testID="screen-slides">
      <TopBar
        name={doc.name} kind="slides" onToggleSidebar={undefined} sidebarOpen={false}
        position={getPosition(paged.count, ui.current)} onPosition={() => { setGotoOpen(true); }}
        onSearch={() => { toggleSearch(searchOpen, setSearchOpen, closeSearch); }} searchOpen={searchOpen}
        onMore={() => { setMoreOpen(true); }} onName={services.openInfo}
      />
      {renderLoading(services.loading)}
      {renderSearch(searchOpen, search, closeSearch)}
      <SwipeArea onSwipe={go} zoomed={ui.fit === "none"}>
        {renderSlide(doc, paged, hit, search.hits, handleLink)}
      </SwipeArea>
      {renderNotes(ui.notesOpen, notes)}
      <SlideNav
        page={ui.current + 1} total={paged.count}
        onPrevious={() => { go(-1); }} onNext={() => { go(1); }} onGrid={() => { patch({ gridOpen: true }); }}
        onPresent={() => { show.start(doc.id, { fromSlide: ui.current }); }} onPosition={() => { setGotoOpen(true); }}
      />
      {renderGrid(ui.gridOpen, Math.round(height * 0.62), doc, paged.sizes, infos, ui.current, (i) => { patch({ gridOpen: false }); paged.goTo(i); }, () => { patch({ gridOpen: false }); })}
      {renderGoTo(gotoOpen, paged.count, ui.current, (i) => { paged.goTo(i); setGotoOpen(false); }, () => { setGotoOpen(false); })}
      {renderMore(moreOpen, doc, view, capabilities, ui.notesOpen, others, handleMore, services, () => { setMoreOpen(false); })}
    </View>
  );
}

/** The slide infos (titles, notes, hidden marks) of a presentation; they arrive after the first layout. */
function useSlideInfos(docId: string, revision: number): readonly SlideInfo[] {
  // The first answer can be empty while the document is still being laid out
  const viewer = useViewer();
  const [infos, setInfos] = useState<readonly SlideInfo[]>([]);
  useEffect(() => {
    // A closed document or a new layout makes the answer stale; `current` drops it
    let current = true;
    void viewer.slideInfos(docId).then((found) => { if (current) setInfos(found); }, ignoreGone);
    return () => { current = false; };
  }, [viewer, docId, revision]);
  return infos;
}

/** A wrapper that turns a mostly-horizontal drag into a step to the next or previous slide (unless the slide is zoomed, where drags pan). */
function SwipeArea({ onSwipe, zoomed, children }: { readonly onSwipe: (delta: number) => void; readonly zoomed: boolean; readonly children: ReactElement | undefined }): ReactElement {
  const [start, setStart] = useState<{ readonly x: number; readonly y: number } | undefined>(undefined);
  const handleStart = (e: GestureResponderEvent): void => { setStart({ x: e.nativeEvent.pageX, y: e.nativeEvent.pageY }); };
  const handleEnd = (e: GestureResponderEvent): void => {
    // 1. A zoomed slide pans instead; a touch with no start recorded (two fingers) is a pinch
    if (!start || zoomed || e.nativeEvent.touches.length > 0) { setStart(undefined); return; }
    // 2. Mostly horizontal and long enough: the sign gives the direction (drag left = next slide)
    const dx = e.nativeEvent.pageX - start.x;
    const dy = e.nativeEvent.pageY - start.y;
    setStart(undefined);
    if (Math.abs(dx) >= SWIPE_DISTANCE && Math.abs(dx) > Math.abs(dy) * 1.5) onSwipe(dx < 0 ? 1 : -1);
  };
  return <View style={{ flex: 1 }} onTouchStart={handleStart} onTouchEnd={handleEnd} testID="slide-swipe">{children}</View>;
}

/** "3 / 30" for the position chip. */
function getPosition(count: number, current: number): string | undefined {
  if (count === 0) return undefined;
  return `${pageInputText(current)} / ${count}`;
}

/** Opens or closes the find bar. */
function toggleSearch(open: boolean, setOpen: (open: boolean) => void, close: () => void): void {
  if (open) close();
  else setOpen(true);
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

/** The current slide, once sizes and layout are known. */
function renderSlide(doc: ViewerDocument, paged: ReturnType<typeof usePaged>, hit: ReturnType<typeof useSearch>["current"], hits: ReturnType<typeof useSearch>["hits"], onLink: Parameters<typeof PagedViewer>[0]["onLink"]): ReactElement | undefined {
  // A slide is a page of one: the paged viewer in single mode shows it centred and fitted
  // Until the sizes arrive only the viewport is measured, so the fit mode can compute its zoom the moment they are known
  if (!paged.sizes || !paged.layout) return <View style={{ flex: 1 }} onLayout={(e) => { paged.onViewportSize(e.nativeEvent.layout); }} />;
  return (
    <PagedViewer
      docId={doc.id} revision={doc.revision} kind="slides" sizes={paged.sizes} layout={paged.layout} zoom={paged.zoom}
      scrollRequest={paged.scrollRequest} hits={hits} currentHit={hit} onCurrentChange={paged.onCurrentChange} onZoomBy={paged.zoomBy}
      onLink={onLink} onViewportSize={paged.onViewportSize}
    />
  );
}

/** The speaker notes strip, collapsed by default; read-only. */
function renderNotes(open: boolean, notes: string | undefined): ReactElement | undefined {
  if (!open) return undefined;
  return <NotesPanel text={notes} />;
}

/** Notes of the current slide. */
function NotesPanel({ text }: { readonly text: string | undefined }): ReactElement {
  // Notes are the author's text, shown read-only and never translated
  const theme = useTheme();
  // An empty note says so, so the panel never looks broken
  const shown = text === undefined || text === "" ? t("ui.notes.empty") : text;
  return (
    <View style={{ maxHeight: 140, padding: theme.space[3], backgroundColor: theme.colors.sidebar, borderTopWidth: 1, borderTopColor: theme.colors.border }} accessibilityLabel={t("ui.notes.label")} testID="notes-panel">
      <AppText variant="ui-small" muted>{t("ui.notes.label")}</AppText>
      <AppText testID="notes-text">{shown}</AppText>
    </View>
  );
}

/** The slide grid: every slide as a thumbnail; pressing one goes there and closes the grid. */
function renderGrid(open: boolean, gridHeight: number, doc: ViewerDocument, sizes: ReturnType<typeof usePaged>["sizes"], infos: readonly SlideInfo[], current: number, onSelect: (index: number) => void, onClose: () => void): ReactElement | undefined {
  // The grid is a bottom sheet over the slide, so the current slide stays in view behind it
  // Hidden slides get the eye-off mark in their thumbnail
  if (!open || !sizes) return undefined;
  return (
    <BottomSheet title={t("ui.slide-grid.label")} onClose={onClose} testID="slide-grid">
      <View style={{ height: gridHeight }}>
        <ThumbnailList docId={doc.id} revision={doc.revision} kind="slide" sizes={sizes} current={current} hidden={infos.map((i) => i.hidden)} onSelect={onSelect} />
      </View>
    </BottomSheet>
  );
}

/** The go-to box for slides, while open. */
function renderGoTo(open: boolean, count: number, current: number, onGo: (index: number) => void, onClose: () => void): ReactElement | undefined {
  // The number is validated against the slide count in core before anything moves
  if (!open || count === 0) return undefined;
  const submit = (text: string): boolean => {
    // Valid slide numbers navigate; anything else keeps the box open
    const i = parsePageInput(text, count);
    if (i === undefined) return false;
    onGo(i);
    return true;
  };
  return <GoToDialog noun="slide" initial={pageInputText(current)} onSubmit={submit} onClose={onClose} />;
}

/** The More sheet, while open. */
function renderMore(open: boolean, doc: ViewerDocument, view: ReturnType<typeof useViewSettings>, capabilities: ReturnType<typeof useCapabilities>, notesOpen: boolean, others: readonly ViewerDocument[], onAction: (a: MoreAction) => void, services: ReturnType<typeof useScreenServices>, onClose: () => void): ReactElement | undefined {
  if (!open || !view) return undefined;
  return <MoreSheet doc={doc} view={view} capabilities={capabilities} notesOpen={notesOpen} others={others} onAction={onAction} onActivate={(id) => { onClose(); void services.activate(id); }} onOpenFile={() => { onClose(); void services.pickAndOpen(); }} onClose={onClose} />;
}
