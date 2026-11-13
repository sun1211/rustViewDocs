// What the engine host needs from the device, as one narrow interface. The host never touches the file system, the
// clipboard or the network itself: whichever runtime it runs on, these calls reach the UI runtime's native modules.
import type { FontFile } from "@viewdocs/core";

/** Name and size of a file in the app sandbox. */
export interface FileStat {
  readonly name: string;
  readonly size: number;
}

/** The device capabilities the host uses. Paths are always inside the app's own sandbox (picked files are copied in first). */
export interface HostIo {
  /** The saved settings (key to JSON text), empty on first run. */
  loadSettings(): Promise<Readonly<Record<string, string>>>;
  /** Replaces the saved settings atomically (write to a temporary file, then rename). */
  saveSettings(entries: Readonly<Record<string, string>>): Promise<void>;
  /** Name and current size of a sandbox file; rejects with `NotFoundError` when it is gone. */
  stat(path: string): Promise<FileStat>;
  /** Reads a sandbox file, read-only. */
  read(path: string): Promise<Uint8Array>;
  /** Asks the user for files; resolves to the sandbox copies, or `undefined` when cancelled. */
  pick(multiple: boolean): Promise<readonly string[] | undefined>;
  /** Puts text on the system clipboard. */
  copyText(text: string): Promise<void>;
  /** Opens a URL that already passed the link policy in the system browser. */
  openUrl(url: string): Promise<void>;
  /** The bundled OFL font pack (verified against the manifest at build time). */
  loadFonts(): Promise<readonly FontFile[]>;
}
