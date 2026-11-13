// What the app shell (desktop, later web) gives the UI. ui-dom never imports Electron or a transport (convention §5.4).
import type { OpenedFile } from "@viewdocs/core/interfaces";

/** Platform services the renderer needs beyond the viewer API. */
export interface HostBridge {
  /** Whether the host can show the window in full screen. */
  readonly canFullscreen: boolean;
  /** Enters or leaves full screen (the slide show asks for it explicitly). */
  setFullscreen(on: boolean): void;
  /** Switches full screen on or off (F11 and the top-bar button). */
  toggleFullscreen(): void;
  /** Turns dropped `File` objects into descriptors the host can read (the host keeps the path; the UI never sees it). */
  resolveDroppedFiles(files: readonly File[]): Promise<readonly OpenedFile[]>;
  /** Sets the window title (document name); optional. */
  setTitle?(title: string): void;
  /** True when this page was loaded because the engine restarted after a crash: the app says so once. */
  readonly restarted?: boolean;
  /** How long the window stays hidden before memory is given back; the default is 30 seconds (tests shorten it). */
  readonly memoryReleaseDelayMs?: number;
  /**
   * End-to-end probes only: the UI hands the host a function that reads the sizes of its caches. The desktop shell exposes it to the
   * test runner when started with `--e2e`; any other host leaves it out.
   */
  exposeStats?(read: () => UiStats): void;
}

/** Sizes of the renderer's caches, for the probes that check what is held when the app is hidden. */
export interface UiStats {
  /** Bytes of bitmaps held by the UI cache. */
  readonly bitmapBytes: number;
  /** Bitmaps held by the UI cache. */
  readonly bitmapEntries: number;
}
