// Webview entry (plan VS2-03): connects to the host, builds the remote viewer over the page's `postMessage` pipe, and renders the ui-dom
// app in its embedded shell. No Node, no `vscode`, no engine: only the page's own API, the protocol, and the design system's screens.
import { useEffect, useMemo, useRef, useState, type ReactElement } from "react";
import { createRoot } from "react-dom/client";
import type { DocumentKind } from "@viewdocs/core/domain";
import { createRemoteViewer } from "@viewdocs/protocol";
import { ViewerProvider, useRuntime, useSnapshot } from "@viewdocs/react";
import { EngineStoppedState, ViewerApp, pendingFindFor, type UiStats } from "@viewdocs/ui-dom";
import "@viewdocs/ui-dom/styles.css";
import "./webview.css";
import type { InitialState, ThemePin } from "../shared/messages.js";
import { createHostBridge, createHostChannel, type HostChannel } from "./host-bridge.js";
import { resolveVsCodeTheme, watchBodyTheme, type ThemeReading } from "./theme-bridge.js";
import { parseSavedView } from "./view-state.js";
import { getVsCodeApi, type VsCodeApi } from "./vscode-api.js";

declare global {
  interface Window {
    /** End-to-end runs only: reads the size of the page's bitmap cache. */
    __docViewerUiStats?: () => UiStats;
    /** End-to-end runs only: the state the editor handed back when the page started (what a window reload restored). */
    __docViewerRestoredState?: unknown;
    /** End-to-end runs only: every message that crossed the channel, as JSON text (typed arrays shown by their length). */
    __docViewerFrames?: string[];
    /** End-to-end runs only: the remote viewer of the current connection, for probes that call it directly. */
    __docViewerViewer?: unknown;
  }
}

/** The state the host put in the page as an inert JSON block; defaults when it is missing or unreadable. */
export function readInitialState(doc: Document): InitialState {
  // 1. The block is data, not script: parse it, and fall back to quiet defaults on anything unexpected
  const fallback: InitialState = { restarted: false, language: "en", pin: undefined, e2e: undefined };
  const text = doc.getElementById("docviewer-state")?.textContent;
  if (!text) return fallback;
  try {
    // Only the known fields are taken, each checked; anything else in the block is ignored
    const value = JSON.parse(text) as Partial<InitialState>;
    const pin: ThemePin = value.pin === "light" || value.pin === "dark" ? value.pin : undefined;
    return { restarted: value.restarted === true, language: typeof value.language === "string" ? value.language : "en", pin, e2e: value.e2e };
  } catch {
    return fallback;
  }
}

/** Props of the page's root component. */
interface PageProps {
  readonly api: VsCodeApi;
  readonly channel: HostChannel;
  readonly initial: InitialState;
}

/** The page: follows the host's theme and engine state, and renders the viewer app over a connection that restarts with the engine. */
export function Page({ api, channel, initial }: PageProps): ReactElement {
  // 1. Theme: VS Code's light/dark (body classes), unless a theme is pinned by a setting
  const [pin, setPin] = useState<ThemePin>(initial.pin);
  const [reading, setReading] = useState<ThemeReading>(() => watchBodyTheme(document.body).read());
  useEffect(() => watchBodyTheme(document.body).subscribe(setReading), []);
  // 2. The engine: running, stopped (given up on) or restarted (a new connection, said once)
  const [engine, setEngine] = useState<"running" | "stopped">("running");
  const [connection, setConnection] = useState(0);
  const [restarted, setRestarted] = useState(initial.restarted);
  useEffect(() => channel.onControl((message) => {
    if (message.control === "theme") setPin(message.pin);
    if (message.control === "engine" && message.status === "stopped") setEngine("stopped");
    if (message.control === "engine" && message.status === "restarted") { setEngine("running"); setRestarted(true); setConnection((n) => n + 1); }
  }), [channel]);
  // 3. A saved view from before a window reload (or before the engine restarted): the paged screens scroll to its page
  const saved = useMemo(() => parseSavedView(api.getState()), [api, connection]);
  // End-to-end probes read what the page was given at start
  useEffect(() => { if (initial.e2e) window.__docViewerRestoredState = api.getState(); }, [api, initial.e2e]);
  // 4. A viewer per connection: a restarted engine is a new session, so the page starts over with a fresh transport
  const viewer = useMemo(() => createRemoteViewer(channel.createTransport()), [channel, connection]);
  useEffect(() => { if (initial.e2e) window.__docViewerViewer = viewer; }, [viewer, initial.e2e]);
  const theme = resolveVsCodeTheme(reading, pin);
  const host = useMemo(() => createHostBridge({
    channel, initial: { restarted, e2e: initial.e2e }, theme, restorePage: saved?.page,
    exposeStats: initial.e2e ? (read) => { window.__docViewerUiStats = read; } : undefined,
  }), [channel, restarted, initial.e2e, theme, saved, connection]);
  return renderBody(engine, viewer, host, api, channel);
}

/** The stopped screen, or the app with the helpers that keep the host informed. */
function renderBody(engine: "running" | "stopped", viewer: ReturnType<typeof createRemoteViewer>, host: ReturnType<typeof createHostBridge>, api: VsCodeApi, channel: HostChannel): ReactElement {
  // Given up on: the one thing the reader can do is ask the host to restart the engine
  if (engine === "stopped") return <EngineStoppedState onRestart={() => { channel.send({ control: "restart-engine" }); }} />;
  // One provider shares the connection; the helpers keep the host informed and restore the saved view
  return (
    <ViewerProvider viewer={viewer}>
      <HostReporter channel={channel} />
      <ViewStateSync api={api} />
      <FindHitReceiver channel={channel} />
      <ViewerApp host={host} />
    </ViewerProvider>
  );
}

/** Tells the host what it needs for context keys and progress: the kind of the document shown, and whether one is opening. */
function HostReporter({ channel }: { readonly channel: HostChannel }): undefined {
  // What the host needs: the kind of the document shown, and whether one is opening
  const snapshot = useSnapshot();
  const active = snapshot?.documents.find((d) => d.id === snapshot.activeId);
  const kind: DocumentKind | undefined = active?.kind;
  const opening = (snapshot?.opening.length ?? 0) > 0;
  // Only changes are sent
  useEffect(() => { channel.send({ control: "kind", kind }); }, [channel, kind]);
  useEffect(() => { channel.send({ control: "opening", opening }); }, [channel, opening]);
  return undefined;
}

/** Keeps the page, zoom and sheet of the shown document in the webview's saved state, and restores them when the document first shows. */
function ViewStateSync({ api }: { readonly api: Pick<VsCodeApi, "getState" | "setState"> }): undefined {
  const { ui } = useRuntime();
  const snapshot = useSnapshot();
  const active = snapshot?.documents.find((d) => d.id === snapshot.activeId);
  const restoredFor = useRef<string | undefined>(undefined);
  // 1. When a document first shows, put the saved view into the UI store (before anything is saved over it)
  useEffect(() => {
    // A saved view from before a window reload applies once per document
    if (!active || restoredFor.current === active.id) return;
    restoredFor.current = active.id;
    const saved = parseSavedView(api.getState());
    if (saved) ui.patch(active.id, active.kind, { current: saved.page, zoom: saved.zoom, fit: saved.fit, sheet: saved.sheet });
  }, [active?.id, active?.kind, api, ui]);
  // 2. After that, every change of the shown document's view is saved with the editor
  useEffect(() => ui.store.subscribe((state) => {
    if (!active || restoredFor.current !== active.id) return;
    const view = state.byDoc[active.id];
    if (view) api.setState({ page: view.current, zoom: view.zoom, fit: view.fit, sheet: view.sheet });
  }), [active?.id, api, ui]);
  return undefined;
}

/** A search hit picked in "Search Open Documents": the shown document opens its find bar at it (the palette's own hand-off). */
function FindHitReceiver({ channel }: { readonly channel: HostChannel }): undefined {
  const { ui } = useRuntime();
  const snapshot = useSnapshot();
  // The latest snapshot is kept in a ref, so the subscription below is made once
  const latest = useRef(snapshot);
  useEffect(() => { latest.current = snapshot; });
  useEffect(() => channel.onControl((message) => {
    if (message.control !== "find-hit") return;
    // The hit names its document; the document's screen takes the request once it is shown
    const doc = latest.current?.documents.find((d) => d.id === message.hit.docId);
    if (doc) ui.patch(doc.id, doc.kind, { pendingFind: pendingFindFor(message.hit) });
  }), [channel, ui]);
  return undefined;
}

/** Appends a message to `window.__docViewerFrames` (typed arrays as their length: bitmaps are not text). */
function tapFrames(direction: "to-host" | "from-host", message: unknown): void {
  const log = (window.__docViewerFrames ??= []);
  if (log.length >= 4000) return;
  log.push(`${direction} ${JSON.stringify(message, (_key, value: unknown) => (ArrayBuffer.isView(value) ? `<${value.byteLength} bytes>` : value))}`);
}

/** Boots the page: the root element, the channel, then the first render, then "ready" so the host starts sending frames. */
export function boot(): void {
  const container = document.getElementById("root");
  if (!container) return;
  // The page's API object and channel exist once per page
  const api = getVsCodeApi();
  const initial = readInitialState(document);
  // End-to-end runs keep a copy of every message (bounded) so a probe can scan them
  const tap = initial.e2e ? tapFrames : undefined;
  const channel = createHostChannel(api, window, tap);
  const root = createRoot(container);
  root.render(<Page api={api} channel={channel} initial={initial} />);
  // The page is listening: the host releases the frames it held. Sent after the first render so the listeners above exist
  channel.send({ control: "ready" });
}

boot();
