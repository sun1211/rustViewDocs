// The app root (design "ViewerShell" + "HomeScreen"): chooses what to show from the host snapshot, owns the window-level
// keyboard, drag and drop, theme, dialogs and toasts. It contains no document logic: that is core's.
import { useCallback, useEffect, useMemo, useRef, useState, type DragEvent, type ReactElement } from "react";
import { assertNever } from "@viewdocs/core/domain";
import { stepTab } from "@viewdocs/core/features";
import type { ViewerDocument, ViewerDialog, ViewerSnapshot } from "@viewdocs/core/services";
import { ViewerProvider, useMemoryRelease, useRuntime, useSnapshot, useViewer } from "@viewdocs/react";
import type { ViewerApi } from "@viewdocs/core/services";
import { LoadingBar } from "../components/bars.js";
import { CommandPalette } from "../components/command-palette.js";
import { DocumentTabs, type DocumentTab } from "../components/document-tabs.js";
import { NotificationStack } from "../components/notifications.js";
import { InfoModal, LargeFileModal, LinkConfirmModal, PasswordModal, ShortcutsModal, WarningsModal } from "../components/dialogs.js";
import { EmptyState, ErrorState, Skeleton, hasFiles } from "../components/states.js";
import { useBreakpoint, useDevicePixelRatio, useDocumentHidden, useSystemDark, useWindowKeys } from "../dom-hooks.js";
import { t } from "../i18n.js";
import { commandForKey, type Command } from "../logic/keys.js";
import { pendingFindFor, type CommandContext, type PaletteAction, type PaletteMode } from "../logic/palette.js";
import { applyTheme, resolveTheme } from "../theme.js";
import { SlideshowScreen } from "../viewers/slideshow-screen.js";
import type { HostBridge } from "./host.js";
import { ScreenContext, type CommandHandler, type Panel, type ScreenServices } from "./screen-context.js";
import { useNotifications } from "./use-notifications.js";
import { SheetScreen } from "./sheet-screen.js";
import { SlidesScreen } from "./slides-screen.js";
import { WordScreen } from "./word-screen.js";
import { PdfScreen } from "./pdf-screen.js";
import { VectorScreen } from "./vector-screen.js";
import { DesignScreen } from "./design-screen.js";
import { Icon } from "../icons/icon.js";

/** Props of the root. */
export interface ViewerRootProps {
  readonly viewer: ViewerApi;
  readonly host: HostBridge;
}

/** Provides the viewer to the hooks and renders the app. */
export function ViewerRoot({ viewer, host }: ViewerRootProps): ReactElement {
  // One provider per UI; hooks below it share the connection
  return (
    <ViewerProvider viewer={viewer}>
      <ViewerApp host={host} />
    </ViewerProvider>
  );
}

/** The application. */
export function ViewerApp({ host }: { readonly host: HostBridge }): ReactElement {
  // Window-level concerns live here: theme, keyboard, drag and drop, dialogs, notifications
  // The failure notification only appears when another document is already open
  const viewer = useViewer();
  const snapshot = useSnapshot();
  const breakpoint = useBreakpoint();
  const systemDark = useSystemDark();
  const [panel, setPanel] = useState<Panel | undefined>(undefined);
  // The palette (Ctrl/Cmd+K) or the content search (Ctrl/Cmd+Shift+F), while open
  const [palette, setPalette] = useState<PaletteMode | undefined>(undefined);
  const { ui: documentUi, bitmaps } = useRuntime();
  // Hidden for a while: the UI gives back every bitmap but the pages on screen, and the host gives back what it can rebuild
  useMemoryRelease(useDocumentHidden(), host.memoryReleaseDelayMs);
  // End-to-end probes: let the host read the size of the bitmap cache (a no-op for hosts that do not ask)
  useEffect(() => { host.exposeStats?.(() => ({ bitmapBytes: bitmaps.bytes, bitmapEntries: bitmaps.size })); }, [host, bitmaps]);
  const notifications = useNotifications();
  const { notify } = notifications;
  const [dragOver, setDragOver] = useState(false);
  const commands = useRef<CommandHandler | undefined>(undefined);
  const active = snapshot?.documents.find((d) => d.id === snapshot.activeId);
  const theme = resolveTheme(snapshot?.view.appTheme ?? "system", systemDark);

  // The theme is a set of CSS variables on the root element (tokens → CSS, convention §16)
  useEffect(() => { applyTheme(document.documentElement, theme); }, [theme]);
  // The device pixel ratio as a CSS variable: layout that must land on whole device pixels (centred thumbnails) rounds with it, and stays right when the window resizes
  const dpr = useDevicePixelRatio();
  useEffect(() => { document.documentElement.style.setProperty("--dpr", String(dpr)); }, [dpr]);
  // The window title follows the document
  useEffect(() => { host.setTitle?.(active ? `${active.name} – ${t("ui.app-name")}` : t("ui.app-name")); }, [host, active?.name]);

  // After an engine restart the window reloaded with nothing open: say what happened, once
  useEffect(() => { if (host.restarted) notify(t("ui.engine.restarted"), { level: "info" }); }, [host, notify]);
  // A warning found after the open dialog had listed its own (pages cut off by layout, a sheet that could not be read when it was
  // first shown) reaches the reader as a notice, once per kind and count
  const noticed = useRef(new Set<string>());
  useEffect(() => {
    // Every document's late warnings are looked at on each snapshot; the set of keys already shown keeps each to one notice
    for (const d of snapshot?.documents ?? []) {
      for (const w of d.lateWarnings ?? []) {
        // One notice per document, kind and count, however many snapshots repeat it (a second unreadable sheet is news again)
        const key = `${d.id}:${w.code}:${w.count}`;
        if (noticed.current.has(key)) continue;
        noticed.current.add(key);
        notify(t(`warning.${w.code}`, { count: w.count }), { level: "warning", title: d.name });
      }
    }
  }, [snapshot, notify]);

  // A failed open while other documents are open is a message, not a screen
  const failure = snapshot?.failure;
  const hasDocs = (snapshot?.documents.length ?? 0) > 0;
  useEffect(() => {
    if (!failure || !hasDocs) return;
    // 1. An error card: the title says what failed, the message why; "Try again" exists while the file is known
    const file = failure.file;
    const retry = file ? { label: t("ui.error.retry"), run: () => { void viewer.openFiles([file]); } } : undefined;
    notify(t(failure.error.key, failure.error.params), { level: "error", title: t("ui.error.title"), action: retry });
    // 2. The failure is now on screen as a notification: forget it so it is not shown twice
    void viewer.dismissFailure();
  }, [failure, hasDocs, notify, viewer]);

  // Entering and leaving the slide show also enters and leaves full screen
  const showing = snapshot?.show !== undefined;
  useEffect(() => { if (host.canFullscreen) host.setFullscreen(showing); }, [host, showing]);

  const dialogOpen = snapshot?.dialog !== undefined;
  const dispatch = useCallback((command: Command) => {
    // App-level commands first; the rest go to the screen that is showing
    if (command === "open") { void viewer.pickAndOpen(); return; }
    // The palette opens over everything; Ctrl/Cmd+Shift+F opens it on the text of the open documents (with none open, on everything)
    if (command === "palette") { setPalette((open) => (open === undefined ? "all" : undefined)); return; }
    if (command === "search-all") { setPalette((snapshot?.documents.length ?? 0) > 0 ? "content" : "all"); return; }
    if (isTabCommand(command)) { runTabCommand(command, snapshot, viewer); return; }
    if (command === "escape" && snapshot?.dialog) { void viewer.answerDialog(snapshot.dialog.id, undefined); return; }
    if (command === "escape" && palette) { setPalette(undefined); return; }
    if (command === "escape" && panel) { setPanel(undefined); return; }
    if (command === "escape" && snapshot?.show) { void viewer.stopShow(snapshot.show.docId); return; }
    commands.current?.(command);
    // The tab commands read the whole snapshot (document order, active tab), so it is a dependency too
}, [viewer, snapshot, panel, palette]);

  const handleKey = useCallback((event: KeyboardEvent) => {
    // The slide show handles its own keys
    if (showing) return;
    const command = commandForKey(event, { kind: active?.kind, searchOpen: false, typing: isTypingTarget(event.target), modal: dialogOpen || panel !== undefined || palette !== undefined });
    if (command === undefined) return;
    // Handled keys must not also do the browser's thing (Ctrl+F find, Ctrl+G, F5 reload, zoom); copy is the exception:
    // its default raises the copy event that the page viewer turns into the engine's text, so it must still happen
    if (command !== "copy") event.preventDefault();
    dispatch(command);
  }, [showing, active?.kind, dialogOpen, panel, palette, dispatch]);
  useWindowKeys(handleKey);

  const runPaletteAction = useCallback((action: PaletteAction) => {
    // The palette closes first, so the command or the opened document gets the keyboard
    setPalette(undefined);
    switch (action.kind) {
      case "command":
        dispatch(action.command);
        return;
      // Panels (properties, shortcuts) are the app shell's own state
      case "panel":
        setPanel(action.panel);
        return;
      case "theme":
        void viewer.updateView({ appTheme: action.theme });
        return;
      case "activate":
        void viewer.activate(action.docId);
        return;
      // A recent file is opened through the host again: the file may have moved
      case "recent":
        void viewer.openRecent(action.sourceId);
        return;
      case "hit": {
        // The document's screen takes the request once it is shown: it opens the find bar at the place of the hit
        const doc = snapshot?.documents.find((d) => d.id === action.hit.docId);
        if (!doc) return;
        documentUi.patch(doc.id, doc.kind, { pendingFind: pendingFindFor(action.hit) });
        void viewer.activate(doc.id);
        return;
      }
      default:
        assertNever(action);
    }
  }, [dispatch, viewer, snapshot, documentUi]);

  const handleDrop = useCallback((event: DragEvent) => {
    // Dropped files are resolved by the host (it keeps the paths) and opened like any other
    event.preventDefault();
    setDragOver(false);
    const files = Array.from(event.dataTransfer.files);
    if (files.length === 0) return;
    void host.resolveDroppedFiles(files).then((opened) => viewer.openFiles(opened));
  }, [host, viewer]);

  // Leaving the window (not just moving between its children) ends the drag state
  const handleDragLeave = (e: DragEvent): void => {
    const next = e.relatedTarget;
    if (!(next instanceof Node) || !e.currentTarget.contains(next)) setDragOver(false);
  };
  const showVeil = dragOver && active !== undefined;
  // While a dialog or panel is open the viewer behind it is inert: it takes no focus, clicks or keys
  const behindModal = dialogOpen || panel !== undefined || palette !== undefined;

  const paletteCommands = useMemo(() => ({ kind: active?.kind, documentCount: snapshot?.documents.length ?? 0, capabilities: snapshot?.capabilities, canFullscreen: host.canFullscreen }), [active?.kind, snapshot?.documents.length, snapshot?.capabilities, host.canFullscreen]);
  const services: ScreenServices = useMemo(() => ({ host, breakpoint, theme, notify, openPanel: setPanel, commands, loading: (snapshot?.opening.length ?? 0) > 0 }), [host, breakpoint, theme, notify, snapshot?.opening.length]);

  return (
    <ScreenContext.Provider value={services}>
      <div
        className="vd-app"
        onDragEnter={(e) => { if (hasFiles(e)) { e.preventDefault(); setDragOver(true); } }}
        onDragOver={(e) => { if (hasFiles(e)) e.preventDefault(); }}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
        data-testid="app"
      >
        <div className="vd-app__main" inert={behindModal}>{renderBody(snapshot, active, dragOver, viewer, host)}</div>
        {renderPanel(panel, active, snapshot, viewer, () => { setPanel(undefined); })}
        {renderPalette(palette, snapshot, active, paletteCommands, runPaletteAction, () => { setPalette(undefined); })}
        {renderDialog(snapshot?.dialog, viewer)}
        {renderDropVeil(showVeil)}
        <NotificationStack items={notifications.items} onDismiss={notifications.dismiss} onAction={notifications.runAction} />
      </div>
    </ScreenContext.Provider>
  );
}

/** Tab commands: close the active tab, or step to the next or previous one. */
function isTabCommand(command: Command): command is "close-tab" | "next-tab" | "previous-tab" {
  return command === "close-tab" || command === "next-tab" || command === "previous-tab";
}

/** Runs a tab command on the active document; with no document open there is no tab to act on. */
function runTabCommand(command: "close-tab" | "next-tab" | "previous-tab", snapshot: ViewerSnapshot | undefined, viewer: ViewerApi): void {
  // 1. Nothing open: the keys do nothing
  if (!snapshot || snapshot.activeId === undefined) return;
  // 2. Close acts on the active tab; core decides which tab takes over
  if (command === "close-tab") { void viewer.close(snapshot.activeId); return; }
  // 3. Next and previous wrap around (core's tab order rule)
  const target = stepTab(snapshot.documents.map((d) => d.id), snapshot.activeId, command === "next-tab" ? 1 : -1);
  if (target !== undefined) void viewer.activate(target);
}

/** True when the key event targets a text field (plain keys then belong to the field). */
function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable;
}

/** What fills the window: the slide show, a document, an error, the opening state or the home screen. */
function renderBody(snapshot: ViewerSnapshot | undefined, active: ViewerDocument | undefined, dragOver: boolean, viewer: ViewerApi, host: HostBridge): ReactElement | undefined {
  // No snapshot yet: the host has not answered
  if (!snapshot) return <div className="vd-state" aria-busy="true"><LoadingBar value={undefined} /></div>;
  // With a document open the tab strip is always there; the show lives in the same fragment so the screen stays mounted
  if (active) return <DocumentArea snapshot={snapshot} active={active} viewer={viewer} />;
  return <HomeScreen snapshot={snapshot} dragOver={dragOver} viewer={viewer} host={host} />;
}

/** The screen for a document's kind. Keyed by id so state resets when another document is shown. */
function renderDocument(doc: ViewerDocument): ReactElement {
  // Keyed by id so state resets between documents
  // PDF and vector documents use the same paged layout as Word, each with its own screen component
  switch (doc.kind) {
    case "word": return <WordScreen key={doc.id} doc={doc} />;
    case "pdf": return <PdfScreen key={doc.id} doc={doc} />;
    case "vector": return <VectorScreen key={doc.id} doc={doc} />;
    case "design": return <DesignScreen key={doc.id} doc={doc} />;
    case "slides": return <SlidesScreen key={doc.id} doc={doc} />;
    case "sheet": return <SheetScreen key={doc.id} doc={doc} />;
  }
}

/** Props of the document area. */
interface DocumentAreaProps {
  readonly snapshot: ViewerSnapshot;
  readonly active: ViewerDocument;
  readonly viewer: ViewerApi;
}

/** Tab strip, the active document's screen and, above them, the running slide show. */
function DocumentArea({ snapshot, active, viewer }: DocumentAreaProps): ReactElement {
  // The show covers the window; the document stays mounted underneath, so leaving the show returns to the same page
  // The strip, the screen and the show keep fixed positions so React never remounts the screen when a show starts
  const show = snapshot.show;
  const shown = snapshot.documents.find((d) => d.id === show?.docId) ?? active;
  return (
    <>
      <DocumentTabs
        tabs={getTabs(snapshot)}
        opening={snapshot.opening}
        onActivate={(id) => { void viewer.activate(id); }}
        onClose={(id) => { void viewer.close(id); }}
        onAdd={() => { void viewer.pickAndOpen(); }}
      />
      {renderDocument(shown)}
      {renderShow(show, shown, viewer)}
    </>
  );
}

/** One tab per open document, in open order. */
function getTabs(snapshot: ViewerSnapshot): readonly DocumentTab[] {
  return snapshot.documents.map((d) => ({ id: d.id, name: d.name, kind: d.kind, active: d.id === snapshot.activeId, changed: d.changedOnDisk }));
}

/** The full-window show. */
function renderShow(show: ViewerSnapshot["show"], doc: ViewerDocument | undefined, viewer: ViewerApi): ReactElement | undefined {
  // A show needs the slide size of its document
  // The control bar calls the same viewer commands as the keys
  if (!show || !doc?.slideSize) return undefined;
  return (
    <div className="vd-show is-fullwindow" data-testid="show-root">
      <SlideshowScreen
        docId={doc.id} step={show.step} slideCount={doc.count} slideSize={doc.slideSize}
        onNext={() => { void viewer.showNext(doc.id); }} onPrevious={() => { void viewer.showPrevious(doc.id); }}
        onGoto={(i) => { void viewer.showGoto(doc.id, i); }} onExit={() => { void viewer.stopShow(doc.id); }}
      />
    </div>
  );
}

/** Props of the home screen. */
interface HomeProps {
  readonly snapshot: ViewerSnapshot;
  readonly dragOver: boolean;
  readonly viewer: ViewerApi;
  readonly host: HostBridge;
}

/** Drop zone with the recent list; shows the opening state or the error instead while there is one (design "HomeScreen"). */
function HomeScreen({ snapshot, dragOver, viewer }: HomeProps): ReactElement {
  // A minimal bar: the home screen has no document tools
  // The body is a skeleton, an error or the drop zone
  const [now] = useState(() => Date.now());
  return (
    <div className="vd-shell" data-testid="home-screen">
      <header className="vd-topbar">
        <strong className="ui-label" style={{ padding: "0 8px" }}>{t("ui.app-name")}</strong>
      </header>
      {renderHomeProgress(snapshot.opening.length > 0)}
      <div className="vd-canvas" style={{ overflow: "auto" }}>{renderHomeBody(snapshot, dragOver, now, viewer)}</div>
    </div>
  );
}

/** The loading bar while a file opens. */
function renderHomeProgress(opening: boolean): ReactElement | undefined {
  if (!opening) return undefined;
  return <LoadingBar value={undefined} />;
}

/** Skeleton while opening, error after a failure, otherwise the empty state. */
function renderHomeBody(snapshot: ViewerSnapshot, dragOver: boolean, now: number, viewer: ViewerApi): ReactElement {
  // Opening: skeleton
  // Failed: error with retry and choose
  // Otherwise: the drop zone and recents
  if (snapshot.opening.length > 0) return <Skeleton />;
  if (snapshot.failure) {
    const failure = snapshot.failure;
    const file = failure.file;
    // Retry exists only while the failed file is known
    const retry = file ? () => { void viewer.openFiles([file]); } : undefined;
    return (
      <ErrorState
        error={failure.error}
        onRetry={retry}
        onChoose={() => { void viewer.dismissFailure().then(() => viewer.pickAndOpen()); }}
      />
    );
  }
  return (
    <EmptyState
      recents={snapshot.recents} over={dragOver} now={now}
      onOpen={() => { void viewer.pickAndOpen(); }} onOpenRecent={(id) => { void viewer.openRecent(id); }} onClearRecents={() => { void viewer.clearRecents(); }}
    />
  );
}

/** Document properties or the shortcut reference, opened from menus. */
function renderPanel(panel: Panel | undefined, active: ViewerDocument | undefined, snapshot: ViewerSnapshot | undefined, viewer: ViewerApi, close: () => void): ReactElement | undefined {
  // Properties need an active document
  // Shortcuts are static
  if (panel === "shortcuts") return <ShortcutsModal onClose={close} />;
  if (panel === "info" && active && snapshot) {
    const others = snapshot.documents.filter((d) => d.id !== active.id);
    return (
      <InfoModal
        doc={active} others={others} onClose={close}
        onCloseDocument={() => { close(); void viewer.close(active.id); }}
        onActivate={(id) => { close(); void viewer.activate(id); }}
      />
    );
  }
  return undefined;
}

/** The palette, while open. Keyed by mode so switching between the two starts a fresh field. */
function renderPalette(mode: PaletteMode | undefined, snapshot: ViewerSnapshot | undefined, active: ViewerDocument | undefined, commands: CommandContext, onRun: (action: PaletteAction) => void, onClose: () => void): ReactElement | undefined {
  // Closed, or before the first snapshot: nothing to search
  if (mode === undefined || !snapshot) return undefined;
  return <CommandPalette key={mode} mode={mode} documents={snapshot.documents} activeId={active?.id} recents={snapshot.recents} commands={commands} onRun={onRun} onClose={onClose} />;
}

/** The dialog core is waiting on, if any. */
function renderDialog(dialog: ViewerDialog | undefined, viewer: ViewerApi): ReactElement | undefined {
  // Each dialog kind answers with its own value type
  // Keyed by id so typed text never leaks into the next dialog
  if (!dialog) return undefined;
  const answer = (value: string | boolean | undefined): void => { void viewer.answerDialog(dialog.id, value); };
  switch (dialog.kind) {
    case "password": return <PasswordModal key={dialog.id} retry={dialog.retry} onSubmit={answer} onCancel={() => { answer(undefined); }} />;
    case "external-link": return <LinkConfirmModal key={dialog.id} url={dialog.url} onAnswer={answer} />;
    case "large-file": return <LargeFileModal key={dialog.id} bytes={dialog.bytes} fileName={dialog.fileName} onAnswer={answer} />;
    case "warnings": return <WarningsModal key={dialog.id} warnings={dialog.warnings} missingFonts={dialog.missingFonts} onClose={() => { answer(true); }} />;
  }
}

/** The veil shown while files are dragged over an open document. */
function renderDropVeil(show: boolean): ReactElement | undefined {
  // The veil only shows over an open document (home highlights its own zone)
  // It ignores the pointer so the drop reaches the app
  if (!show) return undefined;
  return (
    <div className="vd-dropveil" data-testid="drop-veil">
      <div className="vd-drop is-over">
        <div className="vd-state__icon"><Icon name="upload" /></div>
        <p className="vd-state__title">{t("ui.empty.drop-hint")}</p>
      </div>
    </div>
  );
}
