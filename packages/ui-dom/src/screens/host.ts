// What the app shell (desktop, later web) gives the UI. ui-dom never imports Electron or a transport (convention §5.4).
import type { OpenedFile } from "@viewdocs/core/interfaces";
import type { ThemeName } from "@viewdocs/tokens";
import type { Command } from "../logic/keys.js";

/** A command a host can send to the app: any key command, plus the panels and actions the keys do not reach. */
export type HostCommand = Command | "properties" | "shortcuts" | "reload" | "show-outline";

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
  /**
   * `"embedded"` is a shell that owns the window (a VS Code editor tab): no home screen, document tabs, open button, drop zone, recent
   * list or theme choice, and the keys that belong to the shell (open, close and switch tab) are left to it. Default `"app"`.
   */
  readonly shell?: "app" | "embedded";
  /** A theme the host dictates; it wins over the saved preference and the system setting. */
  readonly theme?: ThemeName;
  /** Subscribes to commands from the host (the same path as keys); returns how to stop. */
  onCommand?(listener: (command: HostCommand) => void): () => void;
  /** Offers "reopen with the text editor" on the error state and in the More menu when present. */
  reopenAsText?(): void;
  /**
   * The page (0-based) a paged document scrolls to once its page sizes are known and its viewport is measured: a host that restored a saved
   * view (a reloaded editor, a restarted engine) starts the document where the reader was. The viewer reports page 0 as soon as it draws, so
   * the page is carried here and not through the UI store. Without it a document opens at its first page, as before.
   */
  readonly restorePage?: number;
}

/** Sizes of the renderer's caches, for the probes that check what is held when the app is hidden. */
export interface UiStats {
  /** Bytes of bitmaps held by the UI cache. */
  readonly bitmapBytes: number;
  /** Bitmaps held by the UI cache. */
  readonly bitmapEntries: number;
}
