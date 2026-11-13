// The Excel screen on a phone (design "MobileExcelScreen"): top bar without a page box, the cell bar, the grid, and the sheet tabs along
// the bottom. The selection is local; core owns everything about cells.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import { View } from "react-native";
import type { CellInfo, LinkTarget } from "@viewdocs/core/domain";
import { MAX_COLS, a1, resolveCellLocation, selectCell, type SheetSelection } from "@viewdocs/core/features";
import type { ViewerDocument } from "@viewdocs/core/services";
import { ignoreGone, useCapabilities, useDocumentUi, useSearch, useSearchHandoff, useSheet, useViewSettings, useViewer } from "@viewdocs/react";
import { CellBar, SheetTabs } from "../components/sheet-bars.js";
import { GoToDialog } from "../components/go-to-dialog.js";
import { LoadingBar } from "../components/loading-bar.js";
import { SearchBar } from "../components/search-bar.js";
import { TopBar } from "../components/top-bar.js";
import { t } from "../i18n.js";
import type { MoreAction } from "../logic/more-items.js";
import { SheetViewer, type RevealRequest } from "../viewers/sheet-viewer.js";
import { handleLinkOutcome } from "./links.js";
import { applyMoreAction } from "./more-actions.js";
import { MoreSheet } from "./more-sheet.js";
import { useScreenServices } from "./screen-context.js";
import { useOtherDocuments } from "./use-other-documents.js";

/** Shared empty set of search marks. */
const NO_MARKS: ReadonlySet<number> = new Set();

/** Props of the screen. */
export interface SheetScreenProps {
  readonly doc: ViewerDocument;
}

/** A workbook. */
export function SheetScreen({ doc }: SheetScreenProps): ReactElement {
  // The sheet number lives in the per-document UI state, so switching away and back keeps the tab
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const { ui, patch } = useDocumentUi(doc);
  const sheets = doc.sheets ?? [];
  const { controller, version } = useSheet(doc.id, ui.sheet, doc.revision);
  const search = useSearch(doc.id, doc.revision);
  const others = useOtherDocuments(doc.id);
  const [selection, setSelection] = useState<SheetSelection>(() => selectCell({ row: 0, col: 0 }));
  const [info, setInfo] = useState<CellInfo | undefined>(undefined);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [moreOpen, setMoreOpen] = useState(false);
  const [reveal, setReveal] = useState<RevealRequest | undefined>(undefined);
  const names = useMemo(() => sheets.map((s) => s.name), [sheets]);

  // 1. A jump to a cell on another sheet (Go to, a link, a search hit) waits here until that sheet is the active one
  const pendingJump = useRef<{ readonly sheet: number; readonly row: number; readonly col: number } | undefined>(undefined);
  useEffect(() => {
    // Reading the pending jump clears it, so it applies exactly once
    // Take the pending jump (it applies once); a newly shown sheet otherwise starts at A1
    const jump = pendingJump.current;
    pendingJump.current = undefined;
    if (jump && jump.sheet === ui.sheet) {
      setSelection(selectCell({ row: jump.row, col: jump.col }));
      setReveal((old) => ({ row: jump.row, col: jump.col, nonce: (old?.nonce ?? 0) + 1 }));
      return;
    }
    setSelection(selectCell({ row: 0, col: 0 }));
  }, [doc.id, ui.sheet]);

  // 2. Keep the host's selection in step so Copy takes the range as TSV
  useEffect(() => { void viewer.selectCells(doc.id, ui.sheet, selection.range).catch(ignoreGone); }, [viewer, doc.id, ui.sheet, selection.range]);

  // 3. The formula bar: the active cell's formula or raw value (read-only)
  useEffect(() => {
    let cancelled = false;
    void viewer.cellInfo(doc.id, ui.sheet, selection.active.row, selection.active.col).then((i) => { if (!cancelled) setInfo(i); }, (err) => { if (!cancelled) setInfo(undefined); ignoreGone(err); });
    return () => { cancelled = true; };
  }, [viewer, doc.id, ui.sheet, selection.active, version]);

  const goTo = useCallback((sheet: number, row: number, col: number) => {
    // Another sheet: remember the target, switch, and let the sheet-change effect select and reveal it there
    if (sheet !== ui.sheet) {
      pendingJump.current = { sheet, row, col };
      patch({ sheet });
      return;
    }
    // The same sheet: select the cell and ask the grid to scroll to it
    setSelection(selectCell({ row, col }));
    setReveal((old) => ({ row, col, nonce: (old?.nonce ?? 0) + 1 }));
  }, [ui.sheet, patch]);

  // 4. A search hit is a cell: select and reveal it, on its own sheet
  const hit = search.current;
  const hitKey = hit?.kind === "cell" ? `${hit.sheet}:${hit.row}:${hit.col}` : "";
  useEffect(() => { if (hit?.kind === "cell") goTo(hit.sheet, hit.row, hit.col); }, [hitKey]);
  const marks = useMemo(() => cellMarks(search.hits, ui.sheet), [search.hits, ui.sheet]);
  const currentMark = getCurrentMark(hit, ui.sheet);
  useSearchHandoff(ui.pendingFind, patch, search, true, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "cell") goTo(loc.sheet, loc.row, loc.col); });

  const handleLink = useCallback((target: LinkTarget) => {
    // Core's link policy decides; an internal link comes back as a cell to go to
    void viewer.activateLink(doc.id, target).then((outcome) => {
      handleLinkOutcome(outcome, { goCell: (sheetName, row, col) => { goTo(Math.max(0, names.indexOf(sheetName)), row, col); }, notify: services.notify });
    }, ignoreGone);
  }, [viewer, doc.id, goTo, names, services.notify]);
  const handleMore = useCallback((action: MoreAction) => {
    setMoreOpen(false);
    void applyMoreAction(action, { viewer, doc, ui, patch, openInfo: services.openInfo, notify: services.notify }).catch(ignoreGone);
  }, [viewer, doc, ui, patch, services]);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);

  // Gridlines show only when the preference allows them AND the sheet itself shows them (a file can turn them off)
  const gridlines = (view?.showGridlines ?? true) && (controller?.geometry?.showGridlines ?? true);
  const address = a1(selection.active.row, selection.active.col);
  const formulaText = info?.formula ?? info?.raw ?? "";
  const submitGoto = (text: string): boolean => {
    // Resolve "B7" or "Sheet2!A1"; anything else keeps the box open
    const loc = resolveCellLocation(text, names, ui.sheet);
    if (!loc) return false;
    goTo(loc.sheet, loc.row, loc.col);
    setGotoOpen(false);
    return true;
  };

  return (
    <View style={{ flex: 1 }} testID="screen-sheet">
      <TopBar
        name={doc.name} kind="sheet" onToggleSidebar={undefined} sidebarOpen={false} position={undefined} onPosition={undefined}
        onSearch={() => { toggleSearch(searchOpen, setSearchOpen, closeSearch); }} searchOpen={searchOpen}
        onMore={() => { setMoreOpen(true); }} onName={services.openInfo}
      />
      {renderLoading(services.loading)}
      {renderSearch(searchOpen, search, getHitSheetName(hit, sheets), closeSearch)}
      <CellBar address={address} formula={formulaText} onGoTo={() => { setGotoOpen(true); }} />
      <View style={{ flex: 1 }}>
        <SheetViewer controller={controller} version={version} zoom={ui.zoom} showGridlines={gridlines} selection={selection} onSelection={setSelection} hits={marks} currentHit={currentMark} reveal={reveal} onLink={handleLink} />
      </View>
      <SheetTabs sheets={sheets} active={ui.sheet} onSelect={(i) => { patch({ sheet: i }); }} />
      {renderGoTo(gotoOpen, address, submitGoto, () => { setGotoOpen(false); })}
      {renderMore(moreOpen, doc, view, capabilities, others, handleMore, services, () => { setMoreOpen(false); })}
    </View>
  );
}

/** Opens or closes the find bar. */
function toggleSearch(open: boolean, setOpen: (open: boolean) => void, close: () => void): void {
  if (open) close();
  else setOpen(true);
}

/** The name of the sheet the current hit is on, for the find bar. */
function getHitSheetName(hit: ReturnType<typeof useSearch>["current"], sheets: readonly { readonly name: string }[]): string | undefined {
  // An empty set is shared so the viewer sees an equal prop and skips a repaint
  if (hit?.kind !== "cell") return undefined;
  return sheets[hit.sheet]?.name;
}

/** Keys of the search hits that are cells of the shown sheet. */
function cellMarks(hits: ReturnType<typeof useSearch>["hits"], sheet: number): ReadonlySet<number> {
  // An empty set is shared so the viewer sees an equal prop and skips a repaint
  const keys = new Set<number>();
  for (const h of hits) if (h.kind === "cell" && h.sheet === sheet) keys.add(h.row * MAX_COLS + h.col);
  if (keys.size === 0) return NO_MARKS;
  return keys;
}

/** The key of the current hit when it is on the shown sheet. */
function getCurrentMark(hit: ReturnType<typeof useSearch>["current"], sheet: number): number | undefined {
  if (hit?.kind === "cell" && hit.sheet === sheet) return hit.row * MAX_COLS + hit.col;
  return undefined;
}

/** The loading bar under the top bar while a file opens. */
function renderLoading(loading: boolean): ReactElement | undefined {
  if (!loading) return undefined;
  return <LoadingBar />;
}

/** The find bar, while open; for a hit on another sheet it says which one. */
function renderSearch(open: boolean, search: ReturnType<typeof useSearch>, sheetName: string | undefined, onClose: () => void): ReactElement | undefined {
  if (!open) return undefined;
  return <SearchBar search={search} onClose={onClose} where={getWhere(sheetName)} />;
}

/** "in Sheet2" for the find bar. */
function getWhere(sheetName: string | undefined): string | undefined {
  if (sheetName === undefined) return undefined;
  return t("ui.search.in-sheet", { sheet: sheetName });
}

/** The go-to box for cells, while open. */
function renderGoTo(open: boolean, initial: string, onSubmit: (text: string) => boolean, onClose: () => void): ReactElement | undefined {
  if (!open) return undefined;
  return <GoToDialog noun="cell" initial={initial} onSubmit={onSubmit} onClose={onClose} />;
}

/** The More sheet, while open. */
function renderMore(open: boolean, doc: ViewerDocument, view: ReturnType<typeof useViewSettings>, capabilities: ReturnType<typeof useCapabilities>, others: readonly ViewerDocument[], onAction: (a: MoreAction) => void, services: ReturnType<typeof useScreenServices>, onClose: () => void): ReactElement | undefined {
  if (!open || !view) return undefined;
  return <MoreSheet doc={doc} view={view} capabilities={capabilities} notesOpen={false} others={others} onAction={onAction} onActivate={(id) => { onClose(); void services.activate(id); }} onOpenFile={() => { onClose(); void services.pickAndOpen(); }} onClose={onClose} />;
}
