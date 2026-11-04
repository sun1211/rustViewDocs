// Messages between the Electron main process and the engine utility process (architect §6.1). Plain structured-cloneable
// data only. Paths cross this boundary (main ↔ engine) but never reach the renderer.
import type { OpenedFile } from "@viewdocs/core/interfaces";

/** Main → engine. */
export type ToEngine =
  | { readonly type: "client" }
  | { readonly type: "pick-result"; readonly requestId: number; readonly paths: readonly string[] | undefined }
  | { readonly type: "describe"; readonly requestId: number; readonly paths: readonly string[] }
  | { readonly type: "open-paths"; readonly paths: readonly string[] }
  | { readonly type: "command"; readonly command: "open" };

/** Engine → main. */
export type FromEngine =
  | { readonly type: "ready" }
  | { readonly type: "pick"; readonly requestId: number; readonly multiple: boolean }
  | { readonly type: "describe-result"; readonly requestId: number; readonly files: readonly OpenedFile[] }
  | { readonly type: "open-url"; readonly url: string }
  | { readonly type: "clipboard"; readonly text: string };

/** Names of the IPC channels between the renderer (through the preload) and main. */
export const CHANNELS = {
  connect: "viewdocs:connect",
  port: "viewdocs:port",
  fullscreen: "viewdocs:fullscreen",
  toggleFullscreen: "viewdocs:toggle-fullscreen",
  describeDropped: "viewdocs:describe-dropped",
} as const;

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
}
