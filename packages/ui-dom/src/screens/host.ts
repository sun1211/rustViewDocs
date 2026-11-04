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
}
