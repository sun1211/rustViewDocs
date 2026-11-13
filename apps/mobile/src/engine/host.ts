// The mobile engine host (architect §6.3, ADR 0011): core services plus the TypeScript engine, composed once, away from the UI's
// components. It mirrors the desktop host (`apps/desktop/src/engine/host.ts`) with the device reached through `HostIo`, so the same
// code runs on whichever runtime hosts the engine. A crash or a runaway document takes this host down, not the app.
import type { OpenLimits } from "@viewdocs/core/domain";
import { limitsFor, renderBudgetFor, resolveLimits } from "@viewdocs/core/formats";
import { createYield } from "@viewdocs/core/features";
import type { OpenedFile, SafeUrl } from "@viewdocs/core/interfaces";
import { createLog } from "@viewdocs/core/log";
import { createViewer, type ViewerApi } from "@viewdocs/core/services";
import type { LogEntry, LogSink } from "@viewdocs/core";
import { createTsEngine } from "@viewdocs/engine-ts";
import type { HostIo } from "./host-io.js";
import { maskViewer } from "./masked-viewer.js";
import { MobileFileSource } from "./mobile-file-source.js";
import { MOBILE_PLATFORM } from "./platform.js";
import { SyncedKeyValueStore } from "./synced-store.js";

/** Everything the host takes from its surroundings. */
export interface EngineHostOptions {
  /** The device capabilities (files, settings, clipboard, browser, fonts). */
  readonly io: HostIo;
  /** Where log entries go (already redacted by core's log facade); defaults to nowhere. */
  readonly logSink?: LogSink;
  /** Overrides of the mobile open limits, used by end-to-end tests to exercise the size paths with tiny files. */
  readonly limitOverrides?: Partial<OpenLimits> | undefined;
  /** Wall clock in milliseconds (tests inject their own). */
  readonly now?: () => number;
  /** Waits for a number of milliseconds (tests inject their own). */
  readonly wait?: (ms: number) => Promise<void>;
}

/** The running host: the masked viewer the UI talks to, plus what the app shell needs around it. */
export interface EngineHost {
  /** The viewer with file ids swapped for tokens (the UI never sees a path). */
  readonly viewer: ViewerApi;
  /** Opens files the app already copied into the sandbox (a launch URL, "Open in"). */
  openPaths(paths: readonly string[]): Promise<void>;
  /** Cache sizes and the engine's picture memory, for the end-to-end probes. */
  stats(): { readonly renderBytes: number; readonly pictureBytes: number };
  /** Writes pending settings (shutdown). */
  flush(): Promise<void>;
  /** Number of foreground requests the UI has pending (indexing gives way to them). */
  setForeground(count: number): void;
}

/** A log sink that drops everything (default). */
const NO_SINK: LogSink = { write: (_entry: LogEntry): void => undefined };

/** Boots the services with the real engine, then returns the masked viewer. */
export async function createEngineHost(options: EngineHostOptions): Promise<EngineHost> {
  const { io } = options;
  const now = options.now ?? ((): number => Date.now());
  const wait = options.wait ?? ((ms: number): Promise<void> => new Promise((resolve) => { setTimeout(resolve, ms); }));
  const log = createLog([options.logSink ?? NO_SINK], "engine", now);

  // 1. Settings are read once; later reads come from memory and writes are saved behind (KeyValueStore is synchronous)
  const settings = await io.loadSettings();
  const store = new SyncedKeyValueStore(settings, (entries) => io.saveSettings(entries), () => { log.warn("settings save failed"); });
  // 2. The bundled font pack; the engine needs it before the first layout
  const fontPack = await io.loadFonts();

  // 3. Core with the real engine; the clipboard and the browser are the UI runtime's business
  const limits = resolveLimits(limitsFor("mobile"), options.limitOverrides);
  // The engine's picture budget comes from the limits, so an override of the limits reaches it too
  const engine = createTsEngine({ decodedImageBytes: limits.maxDecodedImageBytes });
  let foreground = 0;
  const files = new MobileFileSource(io);
  const viewer = await createViewer({
    engine,
    files,
    store,
    clock: { now },
    clipboard: { writeText: (text) => io.copyText(text) },
    launcher: { open: (url: SafeUrl) => io.openUrl(url) },
    limits,
    // The host's bitmap cache is small on a phone (16 MiB); the UI keeps the pages on screen in its own cache
    profile: "mobile",
    renderBudgetBytes: renderBudgetFor("mobile"),
    // Search indexing gives way to the page being read, a few milliseconds at a time and never for long
    yieldToHost: createYield(() => foreground, wait),
    platform: MOBILE_PLATFORM,
    fontPack,
    log,
  });
  // 4. The UI only ever sees tokens, never paths
  const masked = maskViewer(viewer);

  /** Describes sandbox paths for opening; paths that cannot be read are left out (a launch with several files still opens the readable ones). */
  const describePaths = async (paths: readonly string[]): Promise<readonly OpenedFile[]> => {
    // The loop skips unreadable paths on purpose: a launch with several files still opens the readable ones
    const out: OpenedFile[] = [];
    for (const path of paths) {
      try {
        out.push(await files.describe(path));
      } catch {
        // A missing or unreadable path is skipped on purpose: the open reports nothing for it
      }
    }
    return out;
  };

  return {
    viewer: masked.viewer,
    openPaths: async (paths) => { await viewer.openFiles(await describePaths(paths)); },
    stats: () => ({ renderBytes: viewer.cacheStats().renderBytes, pictureBytes: engine.pictureBytes }),
    flush: () => store.flush(),
    setForeground: (count) => { foreground = count; },
  };
}
