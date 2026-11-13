// Messages between the Electron main process and the engine utility process (architect §6.1). Plain structured-cloneable
// data only. Paths cross this boundary (main ↔ engine) but never reach the renderer.
import type { OpenedFile } from "@viewdocs/core/interfaces";

/** Main → engine. */
export type ToEngine =
  | { readonly type: "client" }
  | { readonly type: "pick-result"; readonly requestId: number; readonly paths: readonly string[] | undefined }
  | { readonly type: "describe"; readonly requestId: number; readonly paths: readonly string[] }
  | { readonly type: "open-paths"; readonly paths: readonly string[] }
  | { readonly type: "command"; readonly command: "open" }
  /** The app is hidden, idle or suspended: give back what can be rebuilt (see `MemoryReleaseLevel`). */
  | { readonly type: "release-memory"; readonly level: "background" | "suspend" }
  /** End-to-end runs only: report the sizes of the engine's caches. */
  | { readonly type: "stats"; readonly requestId: number };

/** The sizes of the engine process's caches and memory, as the end-to-end probes read them. */
export interface EngineStats {
  /** Bytes of rendered pages held by the host's bitmap cache. */
  readonly renderBytes: number;
  /** Bytes of decoded pictures and their reduced copies held by the engine. */
  readonly pictureBytes: number;
  /** The engine process's own accounting (bytes): resident set, JS heap, and typed-array memory. */
  readonly rss: number;
  readonly heapUsed: number;
  readonly arrayBuffers: number;
}

/** Engine → main. */
export type FromEngine =
  | { readonly type: "ready" }
  | { readonly type: "pick"; readonly requestId: number; readonly multiple: boolean }
  | { readonly type: "describe-result"; readonly requestId: number; readonly files: readonly OpenedFile[] }
  | { readonly type: "open-url"; readonly url: string }
  | { readonly type: "clipboard"; readonly text: string }
  | { readonly type: "stats-result"; readonly requestId: number; readonly stats: EngineStats };

/** Names of the IPC channels between the renderer (through the preload) and main. */
export const CHANNELS = {
  connect: "viewdocs:connect",
  port: "viewdocs:port",
  fullscreen: "viewdocs:fullscreen",
  toggleFullscreen: "viewdocs:toggle-fullscreen",
  describeDropped: "viewdocs:describe-dropped",
  /** Main → renderer: the state of the engine ("stopped" once it has been given up on). */
  engineStatus: "viewdocs:engine-status",
  /** Renderer → main: restart the whole app (the "Restart" button of the stopped screen). */
  relaunch: "viewdocs:relaunch",
} as const;

/** What main tells the renderer about the engine. */
export type EngineStatus = "stopped";

/** What the preload exposes to the page as `window.viewdocsBridge`. */
export interface ViewdocsBridge {
  /** Asks main for a message port to the engine; the port arrives as a window message named `viewdocs:port`. */
  connect(): void;
  /** Enters or leaves full screen. */
  setFullscreen(on: boolean): void;
  /** Switches full screen on or off. */
  toggleFullscreen(): void;
  /** Describes the files of the last drop (the preload read their paths); ids are masked, never paths. */
  describeDropped(): Promise<readonly OpenedFile[]>;
  /** Calls `listener` when main reports a change of the engine's state (it was given up on); returns how to stop listening. */
  onEngineStatus(listener: (status: EngineStatus) => void): () => void;
  /** Restarts the app (after the engine was given up on). */
  relaunch(): void;
}
