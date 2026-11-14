// The composition root of the extension host (plan VS1-06, G4): builds every service once and wires them together. Nothing else
// constructs services. Activation starts no worker: the engine boots on the first document that opens.
import * as vscode from "vscode";
import { Worker, MessageChannel } from "node:worker_threads";
import { randomBytes } from "node:crypto";
import { join } from "node:path";
import { limitsFor, resolveLimits } from "@viewdocs/core/formats";
import { PREFIX, VIEW_TYPES } from "../shared/ids.js";
import type { FromWebview, InitialState } from "../shared/messages.js";
import type { WorkerStart } from "../engine/worker.js";
import { DocViewerEditorProvider } from "./editor/editor-provider.js";
import { SessionRegistry } from "./editor/session-registry.js";
import { EngineSupervisor, type WorkerLike } from "./engine/engine-supervisor.js";
import { MemoryPolicy } from "./engine/memory-policy.js";
import type { SessionPort } from "./engine/relay.js";
import { FileGateway } from "./files/file-gateway.js";
import { createFileWatchFactory } from "./files/file-watch.js";
import { registerCommands, reopenAsText } from "./workbench/commands.js";
import { affectsExtension, readEngineConfig, readThemePin } from "./workbench/configuration.js";
import { ContextKeys } from "./workbench/context-keys.js";
import { FullscreenController } from "./workbench/fullscreen.js";
import { handleClipboard, handleOpenUrl, type EnvLike } from "./workbench/links.js";
import { createHostLogging, type HostLogging } from "./workbench/log-channel.js";
import { OpenProgress } from "./workbench/progress.js";
import { createSearchOpenDocuments } from "./workbench/search-open-documents.js";
import { startE2EControl } from "./e2e-control.js";
import type { DocViewerTestApi } from "./test-api.js";

/** True in end-to-end and integration runs (the test hooks are inert otherwise). */
function isE2E(): boolean {
  return process.env.DOCVIEWER_E2E === "1";
}

/** The desktop limits, with the E2E override applied when the run asked for it (inert otherwise). */
function hostLimits(): ReturnType<typeof limitsFor> {
  const base = limitsFor("desktop");
  const override = isE2E() ? process.env.DOCVIEWER_E2E_LIMITS : undefined;
  // Without a test override the real limits stand
  if (override === undefined) return base;
  try {
    return resolveLimits(base, JSON.parse(override) as Partial<typeof base>);
  } catch {
    // An unreadable override is ignored: a bad test hook must not change the real limits
    return base;
  }
}

/** The extension: services, registrations and the test API. */
export class ExtensionHost implements vscode.Disposable {
  readonly logging: HostLogging;
  readonly registry = new SessionRegistry();
  readonly supervisor: EngineSupervisor;
  readonly api: DocViewerTestApi | undefined;
  /** Set by `activate` once the extension is built (see the test API's `activationMs`). */
  activationMs = 0;
  private readonly gateway: FileGateway;
  private readonly memory: MemoryPolicy;
  private readonly disposables: vscode.Disposable[] = [];
  private workerStarts = 0;
  /** Links asked for in a test run. */
  private readonly opened: string[] = [];

  constructor(private readonly context: vscode.ExtensionContext) {
    // 1. Logs first: everything after can report
    this.logging = createHostLogging(vscode.window.createOutputChannel("Doc Viewer", { log: true }));
    const config = () => vscode.workspace.getConfiguration(PREFIX);
    const e2e = isE2E();

    // 2. The file gateway: bytes through VS Code's file system, read-only, size-checked; watchers on the file's folder and name
    this.gateway = new FileGateway({
      fs: vscode.workspace.fs,
      hardLimitBytes: hostLimits().maxFileBytes,
      newToken: () => randomBytes(12).toString("base64url"),
      createWatch: createFileWatchFactory({
        createWatcher: (pattern) => vscode.workspace.createFileSystemWatcher(pattern),
        pattern: (folder, name) => new vscode.RelativePattern(folder, name),
        parent: (uri) => vscode.Uri.joinPath(uri, ".."),
        baseName: (uri) => uri.path.slice(uri.path.lastIndexOf("/") + 1),
        setTimeout: (run, ms) => setTimeout(run, ms),
        clearTimeout: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
      }),
    });

    // 3. The supervisor of the worker: it knows how to make one, never what is in it
    const start: WorkerStart = {
      fontsDir: join(context.extensionPath, "dist", "fonts"),
      settingsFile: join(context.globalStorageUri.fsPath, "settings.json"),
      e2e: e2e ? { limits: process.env.DOCVIEWER_E2E_LIMITS, crash: process.env.DOCVIEWER_E2E_ENGINE_CRASH } : undefined,
    };
    const env: EnvLike = {
      // A test run records the link instead of starting a browser (the real call is what the product runs)
      openExternal: async (url) => { if (e2e) { this.opened.push(url); return true; } return vscode.env.openExternal(vscode.Uri.parse(url)); },
      writeClipboard: (text) => vscode.env.clipboard.writeText(text),
    };
    this.supervisor = new EngineSupervisor({
      createWorker: ({ resourceLimitsMb }) => {
        this.workerStarts++;
        // A Worker of the extension host: a heap cap, `terminate()` for a hang, and an exit event for a crash (plan D2)
        return new Worker(join(context.extensionPath, "dist", "engine", "worker.cjs"), { workerData: start, resourceLimits: { maxOldGenerationSizeMb: resourceLimitsMb } }) as unknown as WorkerLike;
      },
      createChannel: () => { const { port1, port2 } = new MessageChannel(); return { port1: port1 as unknown as SessionPort, port2 }; },
      config: () => readEngineConfig(config()),
      files: this.gateway,
      log: this.logging.log,
      writeLog: (entry) => { this.logging.sink.write(entry); },
      // Links and clipboard: the session's text or URL arrives here only after core's policy and the user's confirmation
      onClipboard: (_sessionId, text) => { handleClipboard(env, text); },
      onOpenUrl: (_sessionId, url) => { if (!handleOpenUrl(env, url)) this.logging.log.warn("blocked a link the worker sent", { step: "open-url" }); },
      inFlight: () => this.registry.inFlightTotal(),
      now: () => Date.now(),
      setTimeout: (run, ms) => setTimeout(run, ms),
      clearTimeout: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
      setInterval: (run, ms) => setInterval(run, ms),
      clearInterval: (handle) => { clearInterval(handle as ReturnType<typeof setInterval>); },
    });

    // 4. Context keys, memory hints, full screen and progress follow the registry and the engine state
    // (the context keys are recomputed on every registry or engine change, and only changed keys are sent to VS Code)
    const contextKeys = new ContextKeys((key, value) => vscode.commands.executeCommand("setContext", key, value), this.registry);
    this.memory = new MemoryPolicy({ release: (level) => { this.supervisor.releaseMemory(level); }, setTimeout: (run, ms) => setTimeout(run, ms), clearTimeout: (h) => { clearTimeout(h as ReturnType<typeof setTimeout>); } });
    const fullscreen = new FullscreenController((command) => vscode.commands.executeCommand(command));
    const progress = new OpenProgress({
      show: (task) => { void vscode.window.withProgress({ location: vscode.ProgressLocation.Window, title: "Opening…" }, () => task); },
      setTimeout: (run, ms) => setTimeout(run, ms), clearTimeout: (h) => { clearTimeout(h as ReturnType<typeof setTimeout>); },
    });
    const refresh = (): void => { contextKeys.update(this.supervisor.status); this.memory.visibleEditors(this.registry.visibleCount()); };
    this.disposables.push(this.registry.onDidChange(refresh), this.supervisor.onDidChangeStatus(refresh));
    this.disposables.push(vscode.window.onDidChangeWindowState((state) => { this.memory.windowFocus(state.focused); }));
    refresh();

    // 5. The editor provider for both view types: binary formats by default, text-like formats as an option (plan D8)
    const initialState = (): InitialState => ({
      restarted: false,
      language: vscode.env.language,
      pin: readThemePin(config()),
      e2e: e2e ? { releaseMs: Number(process.env.DOCVIEWER_E2E_RELEASE_MS ?? 0) } : undefined,
    });
    const provider = new DocViewerEditorProvider({
      extensionUri: context.extensionUri,
      gateway: this.gateway,
      supervisor: this.supervisor,
      registry: this.registry,
      log: this.logging.log,
      initialState,
      onControl: (sessionId, uri, panel, message) => { this.onControl(sessionId, uri, panel, message, fullscreen, progress); },
      onSessionEnd: (sessionId) => { fullscreen.release(sessionId); progress.end(sessionId); },
    });
    for (const viewType of [VIEW_TYPES.document, VIEW_TYPES.preview]) {
      this.disposables.push(vscode.window.registerCustomEditorProvider(viewType, provider, {
        // A reload on every tab switch would redraw pages and lose the scroll position; the webview gives memory back by itself when hidden (ADR 0027)
        webviewOptions: { retainContextWhenHidden: true },
        supportsMultipleEditorsPerDocument: true,
      }));
    }

    // 6. Commands, and the settings that apply live
    this.disposables.push(...registerCommands({
      registry: this.registry,
      supervisor: this.supervisor,
      logging: this.logging,
      version: String((context.extension.packageJSON as { version?: unknown }).version ?? ""),
      searchOpenDocuments: createSearchOpenDocuments({ supervisor: this.supervisor, registry: this.registry }),
    }));
    this.disposables.push(vscode.workspace.onDidChangeConfiguration((event) => {
      if (!affectsExtension(event)) return;
      // The pinned theme reaches every open tab; the worker's limits apply at its next start (now, if no tab is open)
      const pin = readThemePin(config());
      for (const session of this.registry.all()) session.notify({ control: "theme", pin });
      this.supervisor.applyConfiguration();
    }));

    // 7. The test API exists only in a run started for tests (DOCVIEWER_E2E=1); a normal run exposes nothing
    this.api = e2e ? this.createTestApi() : undefined;
    const control = startE2EControl(this.api);
    if (control) this.disposables.push(control);
  }

  /** The webview's control messages that the host acts on. */
  private onControl(sessionId: string, uri: vscode.Uri, panel: vscode.WebviewPanel, message: FromWebview, fullscreen: FullscreenController, progress: OpenProgress): void {
    switch (message.control) {
      // Each control message the page may send has exactly one host action
      case "fullscreen": fullscreen.set(sessionId, message.on); return;
      case "reopen-as-text": void reopenAsText(uri, panel); return;
      case "restart-engine": this.supervisor.restart(); return;
      case "kind": this.registry.setKind(sessionId, message.kind); return;
      case "opening": progress.opening(sessionId, message.opening); return;
      // `ready` was already handled by the relay (it releases the held frames)
      case "ready": return;
    }
  }

  /** The read-only probes end-to-end runs use. */
  private createTestApi(): DocViewerTestApi {
    // Read-only probes: nothing here changes the extension's state, except breaking the worker on purpose
    return {
      stats: () => this.supervisor.stats(),
      engineState: () => this.supervisor.status,
      sessions: () => this.registry.all().map((r) => ({ id: r.id, name: r.name, kind: r.kind, active: r.active, visible: r.visible })),
      logLines: () => this.logging.recent(),
      breakWorker: (action) => { this.supervisor.breakWorker(action); },
      // Only the test API may break the worker, and only in a run started for tests
      workerStartCount: () => this.workerStarts,
      activationMs: () => this.activationMs,
      workerBootMs: () => this.supervisor.lastBootMs,
      openedUrls: () => this.opened,
      engineConfig: () => readEngineConfig(vscode.workspace.getConfiguration(PREFIX)),
    };
  }

  /** Closes every session, ends the worker and releases every registration. */
  dispose(): void {
    // The worker is terminated and no restart follows; the gateway stops its watchers
    this.supervisor.dispose();
    this.gateway.dispose();
    this.memory.dispose();
    for (const d of this.disposables) d.dispose();
    this.disposables.length = 0;
    this.logging.dispose();
  }
}
