// The custom read-only editor (plan VS2-04, D1): VS Code's own way to say "this extension shows files of these types". VS Code owns tabs,
// splits, "Open With…", recents and file watching; this provider gives each tab a webview and a session in the engine worker.
// Opening a document stores only its URI (no bytes); `resolveCustomEditor` builds the tab. No save, no dirty state: read-only by API.
import * as vscode from "vscode";
import { randomUUID } from "node:crypto";
import type { Log } from "@viewdocs/core/log";
import type { FileGateway } from "../files/file-gateway.js";
import type { EngineSupervisor } from "../engine/engine-supervisor.js";
import { SessionRelay, type SessionPort } from "../engine/relay.js";
import type { FromWebview, InitialState } from "../../shared/messages.js";
import { VIEW_TYPES } from "../../shared/ids.js";
import { buildWebviewHtml } from "./webview-html.js";
import type { SessionRegistry } from "./session-registry.js";

/** The document of a ViewDocs editor: the URI only. */
export class DocViewerDocument implements vscode.CustomDocument {
  constructor(readonly uri: vscode.Uri) {}

  /** Nothing is held but the URI. */
  dispose(): void {
    // No bytes, no handles: closing a document releases nothing
  }
}

/** What the provider needs from the rest of the host. */
export interface EditorProviderDeps {
  readonly extensionUri: vscode.Uri;
  readonly gateway: FileGateway;
  readonly supervisor: EngineSupervisor;
  readonly registry: SessionRegistry;
  readonly log: Log;
  /** The state handed to each new page (language, pinned theme, test hooks). */
  readonly initialState: () => InitialState;
  /** The webview's control messages that the host acts on (`ready` is handled by the relay). */
  readonly onControl: (sessionId: string, uri: vscode.Uri, panel: vscode.WebviewPanel, message: FromWebview) => void;
  /** Called when a tab's session starts and ends (progress, memory, context keys). */
  readonly onSessionEnd?: (sessionId: string) => void;
}

/** The last path segment of a URI (the file name shown in the tab; never logged). */
export function fileNameOf(uri: vscode.Uri): string {
  const path = uri.path;
  const slash = path.lastIndexOf("/");
  return decodeURIComponent(slash >= 0 ? path.slice(slash + 1) : path);
}

/** True when `panel` shows `uri` as the front tab of the active editor group (a ViewDocs custom editor of either view type). */
function isFrontTab(uri: vscode.Uri, panel: vscode.WebviewPanel): boolean {
  const group = vscode.window.tabGroups.activeTabGroup;
  const input = group.activeTab?.input;
  // 1. The front tab must be a custom editor of ours, on this file, in the group this panel lives in
  if (!(input instanceof vscode.TabInputCustom)) return false;
  if (!Object.values(VIEW_TYPES).includes(input.viewType as never)) return false;
  return input.uri.toString() === uri.toString() && panel.viewColumn === group.viewColumn;
}

/** Provides the ViewDocs editor for both view types. */
export class DocViewerEditorProvider implements vscode.CustomReadonlyEditorProvider<DocViewerDocument> {
  constructor(private readonly deps: EditorProviderDeps) {}

  /** Opens a document: the URI is all there is to it (the bytes are read when the tab is shown). */
  async openCustomDocument(uri: vscode.Uri): Promise<DocViewerDocument> {
    return new DocViewerDocument(uri);
  }

  /** Builds a tab: a session id, a token for the URI, the page, the relay and the session in the worker. */
  async resolveCustomEditor(document: DocViewerDocument, panel: vscode.WebviewPanel): Promise<void> {
    const { deps } = this;
    // 1. Identity: a random session id and a token for the URI. Two tabs of one file are two sessions (D3)
    const sessionId = randomUUID();
    const token = deps.gateway.register(sessionId, document.uri);
    const name = fileNameOf(document.uri);
    // 2. The size comes from stat, so core's soft and hard limits apply before any byte is read; a stat failure leaves size 0 and the read reports it
    const described = await deps.gateway.describe(sessionId, token, name);
    const file = { id: token, name, size: described.ok ? described.value.size : 0 };

    // 3. The page: only the extension's webview folder is readable, scripts need the nonce, the state is an inert JSON block
    const webview = panel.webview;
    const webviewRoot = vscode.Uri.joinPath(deps.extensionUri, "dist", "webview");
    webview.options = { enableScripts: true, localResourceRoots: [webviewRoot] };
    webview.html = buildWebviewHtml({
      cspSource: webview.cspSource,
      nonce: randomUUID().replace(/-/g, ""),
      scriptUri: webview.asWebviewUri(vscode.Uri.joinPath(webviewRoot, "main.js")).toString(),
      styleUri: webview.asWebviewUri(vscode.Uri.joinPath(webviewRoot, "main.css")).toString(),
      initialState: deps.initialState(),
    });

    // 4. The relay carries frames between the page and the worker's port; control messages the host acts on go to the handler
    const relay = new SessionRelay(webview, (message) => { deps.onControl(sessionId, document.uri, panel, message); });
    // "Active" is the tab being the front tab of the active group, not the webview having the keyboard focus: a tab just opened from the explorer
    // is the one the commands act on although the focus may still be in the explorer
    const isActive = (): boolean => panel.active || isFrontTab(document.uri, panel);
    deps.registry.add({
      id: sessionId, name, active: isActive(), visible: panel.visible, kind: undefined,
      inFlight: () => relay.inFlight,
      notify: (message) => { relay.notify(message); },
      reveal: () => { panel.reveal(panel.viewColumn, false); },
    });
    const refresh = (): void => { deps.registry.setViewState(sessionId, { active: isActive(), visible: panel.visible }); };
    const viewState = vscode.Disposable.from(
      panel.onDidChangeViewState(refresh),
      // Tabs open, close and move without the panel's own state changing
      vscode.window.tabGroups.onDidChangeTabs(refresh),
      vscode.window.tabGroups.onDidChangeTabGroups(refresh),
    );

    // 5. The session in the worker: the supervisor starts it lazily and tells the relay about every (re)connection
    deps.supervisor.attach({
      sessionId, file,
      onConnect: (port: SessionPort, reason) => {
        relay.connect(port);
        // After a restart the page starts over with a new connection and says so once
        if (reason === "restart") relay.notify({ control: "engine", status: "restarted" });
      },
      onEngineGone: (status) => {
        relay.disconnect();
        if (status === "stopped") relay.notify({ control: "engine", status: "stopped" });
      },
    });
    deps.log.debug("editor opened", { step: "resolve", bytes: file.size });

    // 6. Closing the tab ends the session: the worker frees the document, the gateway forgets the token, the relay stops
    panel.onDidDispose(() => {
      // Stop listening to the tab's view state, then end its session in the worker
      viewState.dispose();
      deps.supervisor.detach(sessionId);
      deps.registry.remove(sessionId);
      relay.dispose();
      deps.onSessionEnd?.(sessionId);
    });
  }
}
