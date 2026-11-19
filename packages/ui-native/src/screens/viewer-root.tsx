// The app root (design "ViewerShell" + "MobileHomeScreen"): chooses what to show from the host snapshot, owns the theme, dialogs and
// toasts. It contains no document logic: that is core's.
import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactElement, type ReactNode } from "react";
import { AccessibilityInfo, StatusBar, View, useColorScheme, useWindowDimensions } from "react-native";
import { SafeAreaView } from "react-native-safe-area-context";
import { assertNever } from "@viewdocs/core/domain";
import type { OpenedFile } from "@viewdocs/core/interfaces";
import type { ViewerApi, ViewerDialog, ViewerDocument } from "@viewdocs/core/services";
import { ViewerProvider, useMemoryRelease, useNotifications, useRuntime, useSnapshot, useViewer } from "@viewdocs/react";
import { BREAKPOINT } from "@viewdocs/tokens";
import { InfoDialog, LargeFileDialog, LinkConfirmDialog, PasswordDialog, WarningsDialog } from "../components/dialogs.js";
import { LoadingBar } from "../components/loading-bar.js";
import { IconButton } from "../components/icon-button.js";
import { ErrorState, HomeState, Skeleton } from "../components/states.js";
import { ToastStack } from "../components/toast-stack.js";
import { AppText } from "../components/app-text.js";
import { t } from "../i18n.js";
import { ThemeProvider } from "../theme/theme-context.js";
import { resolveTheme } from "../theme/theme.js";
import { useTheme } from "../theme/theme-context.js";
import type { HostBridge } from "./host.js";
import { PagedTextScreen } from "./paged-text-screen.js";
import { SettingsSheet } from "./settings-sheet.js";
import { SheetScreen } from "./sheet-screen.js";
import { SlidesScreen } from "./slides-screen.js";
import { SlideshowScreen } from "../viewers/slideshow-screen.js";
import { ScreenContext, useScreenServices, type ScreenServices } from "./screen-context.js";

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

/** The application: theme, screens, dialogs and notifications. */
export function ViewerApp({ host }: { readonly host: HostBridge }): ReactElement {
  // 1. Hidden for a while: the UI gives its bitmaps back and the host drops what it can rebuild
  // 2. The theme follows the saved choice; on the first launch, when none is saved, the system decides and the choice is saved
  // 3. Failures, late warnings and restarts become notifications
  // 4. The services object is rebuilt only when what it holds changes, so screens do not re-render for nothing
  const viewer = useViewer();
  const snapshot = useSnapshot();
  const system = useColorScheme();
  const { bitmaps } = useRuntime();
  const { width } = useWindowDimensions();
  const [info, setInfo] = useState(false);
  const reduceMotion = useReduceMotion(host.reduceMotion);
  // Hidden for a while: the UI gives back every bitmap but the pages on screen, and the host gives back what it can rebuild
  const hidden = useSyncExternalStore(host.hidden.subscribe, host.hidden.get);
  useMemoryRelease(hidden, host.memoryReleaseDelayMs);
  // End-to-end probes: let the host read the size of the bitmap cache (a no-op for hosts that do not ask)
  useEffect(() => { host.exposeStats?.(() => ({ bitmapBytes: bitmaps.bytes, bitmapEntries: bitmaps.size })); }, [host, bitmaps]);
  // A low-memory warning gives back everything that can be rebuilt: the UI keeps only the pages on screen (they are pinned), and the
  // host also drops its bitmap cache and the sheet bands; a failed call changes nothing the user can see
  useEffect(() => host.onMemoryWarning?.(() => { bitmaps.trimTo(0); viewer.releaseMemory("suspend").catch(() => undefined); }), [host, bitmaps, viewer]);
  const notifications = useNotifications();
  const { notify } = notifications;
  const active = snapshot?.documents.find((d) => d.id === snapshot.activeId);
  const theme = resolveTheme(snapshot?.view.appTheme, system === "dark");
  // First launch: nothing is saved yet, so the system chose the theme above. Save that answer once, so from now on the theme only
  // changes when the user picks one (the saved value is what `resolveTheme` reads next time).
  const firstChoice = snapshot !== undefined && snapshot.view.appTheme === undefined;
  useEffect(() => {
    if (!firstChoice) return;
    // A failed save only means the system is asked again at the next launch; nothing for the reader to see
    viewer.updateView({ appTheme: theme }).catch(() => undefined);
    // `theme` is read once, at the moment the first snapshot arrives; later system changes must not rewrite the saved choice
  }, [firstChoice, viewer]);
  const hasDocs = (snapshot?.documents.length ?? 0) > 0;
  useFailureToast(snapshot?.failure, hasDocs, viewer, notify);
  useLateWarnings(snapshot?.documents, notify);
  useRestartedNotice(host.restarted, notify);

  const services = useMemo<ScreenServices>(() => ({
    host, notify, openInfo: () => { setInfo(true); }, pickAndOpen: () => viewer.pickAndOpen(), activate: (id) => viewer.activate(id),
    loading: (snapshot?.opening.length ?? 0) > 0, tablet: width >= BREAKPOINT.tablet, reduceMotion,
  }), [host, notify, viewer, snapshot?.opening.length, width, reduceMotion]);

  return (
    <ThemeProvider name={theme}>
      <ScreenContext.Provider value={services}>
        <Shell>
          {renderBody(snapshot, active, host, viewer)}
          {renderShow(snapshot, viewer, host.slideShowIdleMs)}
          {renderDialog(snapshot?.dialog, viewer)}
          {renderInfo(info, active, viewer, () => { setInfo(false); })}
          <ToastStack items={notifications.items} onDismiss={notifications.dismiss} onAction={notifications.runAction} bottomOffset={64} />
        </Shell>
      </ScreenContext.Provider>
    </ThemeProvider>
  );
}

/** The system's reduce-motion setting, unless the host overrides it. */
function useReduceMotion(override: boolean | undefined): boolean {
  const [system, setSystem] = useState(false);
  // The override wins, so a test build can ask for a still screen whatever the device setting says
  // Read the setting once and follow changes made while the app runs
  useEffect(() => {
    // `current` drops an answer that arrives after the screen is gone
    let current = true;
    void AccessibilityInfo.isReduceMotionEnabled().then((on) => { if (current) setSystem(on); });
    const sub = AccessibilityInfo.addEventListener("reduceMotionChanged", setSystem);
    return () => { current = false; sub.remove(); };
  }, []);
  return override ?? system;
}

/** The window background and status bar for the current theme; the screens inside handle their own safe areas. */
function Shell({ children }: { readonly children: ReactNode }): ReactElement {
  // Dark chrome gets light status-bar text and light chrome gets dark text
  // The status bar text colour follows the theme so the clock stays readable
  const theme = useTheme();
  return (
    <View style={{ flex: 1, backgroundColor: theme.colors.canvas }} testID="app-root">
      <StatusBar barStyle={getBarStyle(theme.name)} />
      {children}
    </View>
  );
}

/** Light text on a dark chrome, dark text on a light one. */
function getBarStyle(name: "light" | "dark"): "light-content" | "dark-content" {
  if (name === "dark") return "light-content";
  return "dark-content";
}

/** What fills the screen: the active document's screen, the opening skeleton, the failed-open card or the home screen. */
function renderBody(snapshot: ReturnType<typeof useSnapshot>, active: ViewerDocument | undefined, host: HostBridge, viewer: ViewerApi): ReactElement {
  // 1. Before the first snapshot arrives there is nothing to decide from
  if (!snapshot) return <Booting />;
  // 2. A document is open
  if (active) return <DocumentScreen doc={active} />;
  // 3. A file is opening with nothing else open: the skeleton and a loading bar
  if (snapshot.opening.length > 0) return <OpeningScreen />;
  // 4. The last open failed and nothing else is open
  if (snapshot.failure) return <FailedScreen snapshot={snapshot} viewer={viewer} />;
  return <HomeScreen snapshot={snapshot} viewer={viewer} />;
}

/** The first moment, before the host has answered. */
function Booting(): ReactElement {
  // Shown for the brief moment before the host answers with its first snapshot
  const theme = useTheme();
  return (
    <SafeAreaView style={{ flex: 1, alignItems: "center", justifyContent: "center", backgroundColor: theme.colors.canvas }} testID="booting">
      <AppText muted>{t("mobile.engine.starting")}</AppText>
    </SafeAreaView>
  );
}

/** The screen for the kind of the active document. */
function DocumentScreen({ doc }: { readonly doc: ViewerDocument }): ReactElement {
  // Exhaustive over the kinds: a new kind fails to compile here until it has a screen
  // Sheets and slides share the paged screen until their own screens land
  switch (doc.kind) {
    case "word":
    case "pdf":
    case "vector":
    case "design":
      return <PagedTextScreen doc={doc} kind={doc.kind} />;
    case "sheet":
      return <SheetScreen doc={doc} />;
    case "slides":
      return <SlidesScreen doc={doc} />;
    default:
      return assertNever(doc.kind);
  }
}

/** Opening with nothing else open. */
function OpeningScreen(): ReactElement {
  // Only the top and side safe areas are applied: the bottom edge belongs to the content
  // The skeleton stands in for the first page while the file is read and laid out
  const theme = useTheme();
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: theme.colors.canvas }} edges={["top", "left", "right"]}>
      <LoadingBar />
      <Skeleton />
    </SafeAreaView>
  );
}

/** The failed-open card. */
function FailedScreen({ snapshot, viewer }: { readonly snapshot: NonNullable<ReturnType<typeof useSnapshot>>; readonly viewer: ViewerApi }): ReactElement {
  // Retry is offered only while the failed file is still known (it may have been removed)
  // "Choose another file" forgets the failure and shows the system picker
  const theme = useTheme();
  const failure = snapshot.failure;
  const file = failure?.file;
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: theme.colors.canvas }}>
      {renderFailure(failure, file, viewer)}
    </SafeAreaView>
  );
}

/** The error card, when the open failed. */
function renderFailure(failure: NonNullable<ReturnType<typeof useSnapshot>>["failure"], file: OpenedFile | undefined, viewer: ViewerApi): ReactElement | undefined {
  if (!failure) return undefined;
  return <ErrorState error={failure.error} onRetry={getRetry(file, viewer)} onChoose={() => { void viewer.dismissFailure().then(() => viewer.pickAndOpen()); }} />;
}

/** "Try again" runs while the failed file is still known. */
function getRetry(file: OpenedFile | undefined, viewer: ViewerApi): (() => void) | undefined {
  if (!file) return undefined;
  return () => { void viewer.openFiles([file]); };
}

/** The home screen: open button and recents, with a Settings button in the top bar (design "MobileHomeScreen"). */
function HomeScreen({ snapshot, viewer }: { readonly snapshot: NonNullable<ReturnType<typeof useSnapshot>>; readonly viewer: ViewerApi }): ReactElement {
  // A header with the app name and the Settings button, then the open button and the recent files
  // The time is read once, so every row in the list uses the same "today"
  // The sheet is the screen's own state: opened by the button, closed by Done, the scrim or the back gesture
  const theme = useTheme();
  const now = useRef(Date.now()).current;
  const services = useScreenServices();
  const [settingsOpen, setSettingsOpen] = useState(false);
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: theme.colors.canvas }} testID="home-screen">
      <View style={{ height: theme.size.topbar, flexDirection: "row", alignItems: "center", paddingLeft: theme.space[4], paddingRight: theme.space[2], backgroundColor: theme.colors.topbar, borderBottomWidth: 1, borderBottomColor: theme.colors.border }}>
        <View style={{ flex: 1 }}>
          <AppText variant="ui-title" testID="app-title">{t("ui.app-name")}</AppText>
        </View>
        <IconButton icon="settings" label={t("mobile.settings.title")} active={settingsOpen} onPress={() => { setSettingsOpen(true); }} testID="settings-button" />
      </View>
      <HomeState recents={snapshot.recents} now={now} onOpen={() => { void viewer.pickAndOpen(); }} onOpenRecent={(id) => { void viewer.openRecent(id); }} onClearRecents={() => { void viewer.clearRecents(); }} />
      {renderSettings(settingsOpen, snapshot, viewer, services, () => { setSettingsOpen(false); })}
    </SafeAreaView>
  );
}

/** The settings sheet, while it is open. Each change goes to the viewer at once and comes back in the next snapshot. */
function renderSettings(open: boolean, snapshot: NonNullable<ReturnType<typeof useSnapshot>>, viewer: ViewerApi, services: ScreenServices, close: () => void): ReactElement | undefined {
  // 1. Closed: nothing is drawn, so the sheet's own state (page, question) starts fresh the next time
  if (!open) return undefined;
  // 2. Every value shown is read from the snapshot and every change is sent through the viewer, so the sheet keeps no copy of the settings
  return (
    <SettingsSheet
      view={snapshot.view}
      recentCount={snapshot.recents.length}
      tablet={services.tablet}
      reduceMotion={services.reduceMotion}
      about={services.host.about}
      onChange={(patch) => { void viewer.updateView(patch); }}
      onClearRecents={() => { void viewer.clearRecents(); }}
      onClose={close}
    />
  );
}

/** A failed open while other documents are open is a message, not a screen. */
function useFailureToast(failure: NonNullable<ReturnType<typeof useSnapshot>>["failure"] | undefined, hasDocs: boolean, viewer: ViewerApi, notify: ReturnType<typeof useNotifications>["notify"]): void {
  useEffect(() => {
    if (!failure || !hasDocs) return;
    // 1. An error card: the title says what failed, the message why; "Try again" exists while the file is known
    const file = failure.file;
    const retry = file ? { label: t("ui.error.retry"), run: () => { void viewer.openFiles([file]); } } : undefined;
    notify(t(failure.error.key, failure.error.params), { level: "error", title: t("ui.error.title"), action: retry });
    // 2. The failure is now on screen as a notification: forget it so it is not shown twice
    void viewer.dismissFailure();
  }, [failure, hasDocs, notify, viewer]);
}

/** A warning that layout found after the open dialog had listed its own (pages cut off) reaches the reader as a notice, once per kind. */
function useLateWarnings(documents: readonly ViewerDocument[] | undefined, notify: ReturnType<typeof useNotifications>["notify"]): void {
  // The set remembers what was already shown, so repeated snapshots cannot repeat a notice
  const noticed = useRef(new Set<string>());
  useEffect(() => {
    // Each document and kind of warning is reported once, however many snapshots carry it
    for (const d of documents ?? []) {
      for (const w of d.lateWarnings ?? []) {
        // One notice per document and kind of warning, however many snapshots repeat it
        const key = `${d.id}:${w.code}`;
        if (noticed.current.has(key)) continue;
        noticed.current.add(key);
        notify(t(`warning.${w.code}`, { count: w.count }), { level: "warning", title: d.name });
      }
    }
  }, [documents, notify]);
}

/** After an engine restart the app reloaded with nothing open: say what happened, once. */
function useRestartedNotice(restarted: boolean | undefined, notify: ReturnType<typeof useNotifications>["notify"]): void {
  useEffect(() => { if (restarted === true) notify(t("ui.engine.restarted"), { level: "info" }); }, [restarted, notify]);
}

/** The slide show, while one is running (it covers everything, like the desktop's full-screen show). */
function renderShow(snapshot: ReturnType<typeof useSnapshot>, viewer: ViewerApi, idleMs: number | undefined): ReactElement | undefined {
  // A show needs the document it belongs to (for its size and count)
  // Closing it asks the engine to stop the show; the next snapshot removes the screen
  const show = snapshot?.show;
  const doc = snapshot?.documents.find((d) => d.id === show?.docId);
  if (!show || !doc?.slideSize) return undefined;
  const id = show.docId;
  return (
    <SlideshowScreen
      docId={id} step={show.step} slideCount={doc.count} slideSize={doc.slideSize} idleMs={idleMs}
      onNext={() => { void viewer.showNext(id); }} onPrevious={() => { void viewer.showPrevious(id); }} onExit={() => { void viewer.stopShow(id); }}
    />
  );
}

/** The dialog core asked for, if any. */
function renderDialog(dialog: ViewerDialog | undefined, viewer: ViewerApi): ReactElement | undefined {
  // The dialog queue is core's: one dialog at a time, answered through the viewer, never decided here
  // Exhaustive over the dialog kinds
  if (!dialog) return undefined;
  const answer = (value: string | boolean | undefined): void => { void viewer.answerDialog(dialog.id, value); };
  switch (dialog.kind) {
    case "password":
      return <PasswordDialog retry={dialog.retry} attempt={dialog.attempt} onSubmit={answer} onCancel={() => { answer(undefined); }} />;
    case "external-link":
      return <LinkConfirmDialog url={dialog.url} onAnswer={answer} />;
    case "large-file":
      return <LargeFileDialog bytes={dialog.bytes} fileName={dialog.fileName} onAnswer={answer} />;
    case "warnings":
      return <WarningsDialog warnings={dialog.warnings} missingFonts={dialog.missingFonts} onClose={() => { answer(undefined); }} />;
    default:
      return assertNever(dialog);
  }
}

/** The properties dialog, while open and a document is active. */
function renderInfo(open: boolean, doc: ViewerDocument | undefined, viewer: ViewerApi, onClose: () => void): ReactElement | undefined {
  if (!open || !doc) return undefined;
  return <InfoDialog doc={doc} onClose={onClose} onCloseDocument={() => { onClose(); void viewer.close(doc.id); }} />;
}
