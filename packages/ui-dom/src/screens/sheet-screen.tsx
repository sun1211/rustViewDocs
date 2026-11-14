// ExcelScreen (design "ExcelScreen"): TopBar without the pager, CellBar, the grid, SheetTabs with quick stats.
// The sidebar (sheet list) is hidden by default. Everything shown is read-only.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import type { CellInfo, LinkTarget } from "@viewdocs/core/domain";
import type { ViewerDocument } from "@viewdocs/core/services";
import { MAX_COLS, a1, quickStats, rangeArea } from "@viewdocs/core/features";
import { clampZoom, nextZoomStep, previousZoomStep } from "@viewdocs/core/features";
import { ignoreGone, useCapabilities, useDocumentUi, useSearch, useSheet, useViewSettings, useViewer } from "@viewdocs/react";
import { CellBar, GoToPopover, SheetTabs, type SheetStats } from "../components/bars.js";
import { SheetList, Sidebar } from "../components/sidebar.js";
import { TopBar } from "../components/top-bar.js";
import { ViewerShell } from "../components/viewer-shell.js";
import { t } from "../i18n.js";
import { resolveCellLocation } from "../logic/goto.js";
import type { Command } from "../logic/keys.js";
import { zoomLabel } from "../logic/fit.js";
import { buildMoreItems } from "../logic/more-items.js";
import { selectCell, type SheetSelection } from "../logic/sheet-selection.js";
import { SheetViewer, type RevealRequest } from "../viewers/sheet-viewer.js";
import { renderBanner, renderSearch, renderStatus } from "./chrome.js";
import { handleLinkOutcome } from "./links.js";
import { applyMoreAction, reopenHandler } from "./more-actions.js";
import { useCommands, useScreenServices } from "./screen-context.js";
import { useSearchHandoff } from "./use-search-handoff.js";

/** Props of the screen. */
export interface SheetScreenProps {
  readonly doc: ViewerDocument;
}

/** Most cells whose values are summed for the quick stats (larger selections show counts only after loading). */
const MAX_STAT_CELLS = 50_000;
/** Shared empty set of search marks. */
const NO_MARKS: ReadonlySet<number> = new Set();

/** A workbook. */
export function SheetScreen({ doc }: SheetScreenProps): ReactElement {
  // State: selection, formula text, popovers, pending reveal
  // The selection is local; only copying needs the host's copy of it
  // Sheets keep their own zoom and no fit mode
  // The search hit is the only way another sheet is shown without a tab click
  // Keyboard commands come from the shared key map
  // Layout: top bar, banner, search, cell bar, grid, tabs, status
  const viewer = useViewer();
  const services = useScreenServices();
  const view = useViewSettings();
  const capabilities = useCapabilities();
  const { ui, patch } = useDocumentUi(doc);
  const sheets = doc.sheets ?? [];
  const { controller, version } = useSheet(doc.id, ui.sheet, doc.revision);
  const search = useSearch(doc.id, doc.revision);
  const [selection, setSelection] = useState<SheetSelection>(() => selectCell({ row: 0, col: 0 }));
  const [info, setInfo] = useState<CellInfo | undefined>(undefined);
  const [searchOpen, setSearchOpen] = useState(false);
  const [gotoOpen, setGotoOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [reveal, setReveal] = useState<RevealRequest | undefined>(undefined);
  const wide = services.breakpoint === "desktop";
  const sidebarOpen = wide ? ui.sheetSidebarOpen : drawerOpen;
  const names = useMemo(() => sheets.map((s) => s.name), [sheets]);

  // A jump to a cell on another sheet (Go to, a link, a search hit) waits here until that sheet is the active one
  const pendingJump = useRef<{ readonly sheet: number; readonly row: number; readonly col: number } | undefined>(undefined);
  // A new sheet starts at A1, unless a jump was aimed at it
  useEffect(() => {
    // 1. Take the pending jump (it applies once), and follow it when it was aimed at this sheet
    const jump = pendingJump.current;
    pendingJump.current = undefined;
    if (jump && jump.sheet === ui.sheet) {
      setSelection(selectCell({ row: jump.row, col: jump.col }));
      setReveal((old) => ({ row: jump.row, col: jump.col, nonce: (old?.nonce ?? 0) + 1 }));
      return;
    }
    // 2. Otherwise a newly shown sheet starts at A1
    setSelection(selectCell({ row: 0, col: 0 }));
  }, [doc.id, ui.sheet]);

  // Keep the host's selection in step so Ctrl+C copies the range as TSV
  useEffect(() => { void viewer.selectCells(doc.id, ui.sheet, selection.range).catch(ignoreGone); }, [viewer, doc.id, ui.sheet, selection.range]);

  // Formula bar: the active cell's formula or raw value (read-only)
  useEffect(() => {
    let cancelled = false;
    void viewer.cellInfo(doc.id, ui.sheet, selection.active.row, selection.active.col).then((i) => { if (!cancelled) setInfo(i); }, (err) => { if (!cancelled) setInfo(undefined); ignoreGone(err); });
    return () => { cancelled = true; };
  }, [viewer, doc.id, ui.sheet, selection.active, version]);

  // Quick stats over the selected cells that are loaded; larger ranges are not summed
  const stats = useMemo(() => buildStats(controller, selection, version), [controller, selection, version]);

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

  // A search hit is a cell: select and reveal it, on its own sheet
  const hit = search.current;
  const hitKey = hit?.kind === "cell" ? `${hit.sheet}:${hit.row}:${hit.col}` : "";
  useEffect(() => { if (hit?.kind === "cell") goTo(hit.sheet, hit.row, hit.col); }, [hitKey]);
  const marks = useMemo(() => cellMarks(search.hits, ui.sheet), [search.hits, ui.sheet]);
  const currentMark = hit?.kind === "cell" && hit.sheet === ui.sheet ? hit.row * MAX_COLS + hit.col : undefined;

  const handleLink = useCallback((target: LinkTarget) => {
    void viewer.activateLink(doc.id, target).then((outcome) => {
      handleLinkOutcome(outcome, { goCell: (sheetName, row, col) => { goTo(Math.max(0, names.indexOf(sheetName)), row, col); }, notify: services.notify });
    }, ignoreGone);
  }, [viewer, doc.id, goTo, names, services.notify]);

  const toggleSidebar = useCallback(() => {
    if (wide) patch({ sheetSidebarOpen: !ui.sheetSidebarOpen }); else setDrawerOpen(!drawerOpen);
  }, [wide, patch, ui.sheetSidebarOpen, drawerOpen]);
  const closeSearch = useCallback(() => { setSearchOpen(false); search.clear(); }, [search]);

  // A palette result for this workbook: select its cell (on its sheet) and open the find bar at it
  useSearchHandoff(ui.pendingFind, patch, search, true, () => { setSearchOpen(true); }, (loc) => { if (loc.kind === "cell") goTo(loc.sheet, loc.row, loc.col); });
  const setZoom = useCallback((z: number) => { patch({ zoom: clampZoom(z), fit: "none" }); }, [patch]);

  const copy = useCallback(() => { void viewer.copySelection(doc.id).then((ok) => { if (ok) services.notify(t("ui.copied"), { level: "success" }); }); }, [viewer, doc.id, services]);
  const onCommand = useCallback((command: Command) => {
    // Each command maps to one action
    // Escape closes go-to before search
    switch (command) {
      case "search": setSearchOpen(true); return;
      case "search-next": search.next(); return;
      case "search-previous": search.previous(); return;
      case "goto": setGotoOpen(true); return;
      case "copy": copy(); return;
      case "zoom-in": setZoom(nextZoomStep(ui.zoom)); return;
      case "zoom-out": setZoom(previousZoomStep(ui.zoom)); return;
      case "zoom-actual": setZoom(1); return;
      case "toggle-sidebar": toggleSidebar(); return;
      case "fullscreen": if (services.host.canFullscreen) services.host.toggleFullscreen(); return;
      case "escape": if (gotoOpen) setGotoOpen(false); else if (searchOpen) closeSearch(); return;
      default: return;
    }
  }, [search, copy, setZoom, ui.zoom, toggleSidebar, services.host, gotoOpen, searchOpen, closeSearch]);
  useCommands(onCommand);

  const prefs = view ?? DEFAULT_VIEW;
  const closeGoto = (): void => { setGotoOpen(false); };
  const submitGoto = (text: string): boolean => {
    // Resolve "B7" or "Sheet2!A1"; anything else makes the popover shake
    const loc = resolveCellLocation(text, names, ui.sheet);
    if (!loc) return false;
    goTo(loc.sheet, loc.row, loc.col);
    return true;
  };
  const geometry = controller?.geometry;
  const status = geometry ? t("ui.status.sheet", { sheet: sheets[ui.sheet]?.name ?? "", rows: geometry.usedRows, cols: geometry.usedCols }) : "";
  const phone = services.breakpoint === "phone";
  // Gridlines show only when the preference allows them AND the sheet itself shows them (a file can turn them off)
  const gridlines = prefs.showGridlines && (geometry?.showGridlines ?? true);
  const address = a1(selection.active.row, selection.active.col);
  const formulaText = info?.formula ?? info?.raw ?? "";
  const showScrim = !wide && drawerOpen;
  const hitSheetName = hit?.kind === "cell" ? sheets[hit.sheet]?.name : undefined;
  // Zoom controls (no fit for sheets); the phone layout pinches instead
  const zoomProps = phone ? undefined : {
    zoom: ui.zoom, fit: "none" as const, label: zoomLabel("none", ui.zoom, { width: "", page: "" }), mergeFit: false,
    onZoomIn: () => { setZoom(nextZoomStep(ui.zoom)); }, onZoomOut: () => { setZoom(previousZoomStep(ui.zoom)); }, onZoom: setZoom, onFit: () => undefined,
  };

  return (
    <ViewerShell
      topbar={(
        <TopBar
          kind="sheet" name={doc.name} phone={phone} sidebarOpen={sidebarOpen} searchOpen={searchOpen} pager={undefined}
          zoom={zoomProps}
          fit={undefined} canFullscreen={services.host.canFullscreen}
          moreItems={buildMoreItems({ kind: "sheet", view: prefs, capabilities, notesOpen: false, embedded: services.host.shell === "embedded", canReopenAsText: services.host.reopenAsText !== undefined })}
          onToggleSidebar={toggleSidebar} onSearch={() => { setSearchOpen(!searchOpen); }} onFullscreen={() => { services.host.toggleFullscreen(); }} onPresent={() => undefined}
          onMoreAction={(action) => { void applyMoreAction(action, { viewer, doc, ui, patch, openPanel: services.openPanel, notify: services.notify, reopenAsText: reopenHandler(services.host) }); }}
          onFileClick={() => { services.openPanel("info"); }}
        />
      )}
      banner={renderBanner(services.loading, doc, viewer)}
      search={renderSearch(searchOpen, search, hitSheetName, closeSearch)}
      cellbar={<CellBar address={address} formula={formulaText} onGoTo={() => { setGotoOpen(true); }} />}
      sidebar={renderSheetSidebar(sidebarOpen, !wide, sheets, ui.sheet, (i) => { patch({ sheet: i }); })}
      scrim={renderScrim(showScrim, () => { setDrawerOpen(false); })}
      overlay={renderGoTo(gotoOpen, closeGoto, submitGoto, address)}
      bottom={<SheetTabs sheets={sheets} active={ui.sheet} stats={stats} onSelect={(i) => { patch({ sheet: i }); }} />}
      status={renderStatus(prefs.showStatusBar, status, undefined, ui.zoom)}
    >
      <SheetViewer
        controller={controller} version={version} zoom={ui.zoom} showGridlines={gridlines} selection={selection} onSelection={setSelection}
        hits={marks} currentHit={currentMark} reveal={reveal} onLink={handleLink} theme={services.theme}
      />
    </ViewerShell>
  );
}

/** Preferences before the first snapshot. */
const DEFAULT_VIEW = { zoom: 1, layout: "continuous", paper: "light", appTheme: "system", showMarkup: true, showFieldCodes: false, showGridlines: true, showFormulas: false, showSidebar: true, showStatusBar: true } as const;

/** Sum, Average and Count of the loaded cells in the selection; hidden for a single cell and for huge ranges. */
function buildStats(controller: ReturnType<typeof useSheet>["controller"], selection: SheetSelection, _version: number): SheetStats | undefined {
  // Cells that were not loaded yet are skipped; the stats update when tiles arrive
  const r = selection.range;
  // One cell: nothing to summarise; very large ranges: not summed (their tiles are not all loaded)
  if (!controller || (r.firstRow === r.lastRow && r.firstCol === r.lastCol) || rangeArea(r) > MAX_STAT_CELLS) return undefined;
  const cells = [];
  for (let row = r.firstRow; row <= r.lastRow; row++) {
    for (let col = r.firstCol; col <= r.lastCol; col++) {
      const cell = controller.cellAt(row, col);
      if (cell) cells.push(cell);
    }
  }
  const s = quickStats(cells);
  const fmt = (n: number): string => n.toLocaleString("en", { maximumFractionDigits: 2 });
  return { sum: fmt(s.sum), average: s.average === undefined ? "–" : fmt(s.average), count: String(s.count) };
}

/** Keys of the search hits that are cells of the shown sheet. */
function cellMarks(hits: ReturnType<typeof useSearch>["hits"], sheet: number): ReadonlySet<number> {
  const keys = new Set<number>();
  for (const h of hits) if (h.kind === "cell" && h.sheet === sheet) keys.add(h.row * MAX_COLS + h.col);
  return keys.size === 0 ? NO_MARKS : keys;
}

/** The sheet list sidebar. */
function renderSheetSidebar(open: boolean, drawer: boolean, sheets: NonNullable<ViewerDocument["sheets"]>, active: number, onSelect: (i: number) => void): ReactElement | undefined {
  if (!open) return undefined;
  return <Sidebar drawer={drawer}><SheetList sheets={sheets} active={active} onSelect={onSelect} /></Sidebar>;
}

/** Scrim behind a drawer sidebar. */
function renderScrim(show: boolean, onClose: () => void): ReactElement | undefined {
  if (!show) return undefined;
  return <div className="vd-drawerscrim" onClick={onClose} role="presentation" />;
}

/** The go-to popover for cells. */
function renderGoTo(open: boolean, onClose: () => void, onSubmit: (text: string) => boolean, initial: string): ReactElement | undefined {
  if (!open) return undefined;
  return <GoToPopover noun="cell" initial={initial} onSubmit={onSubmit} onClose={onClose} />;
}
