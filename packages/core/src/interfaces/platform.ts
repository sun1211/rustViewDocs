// System capabilities reached only through interfaces (architect §4.4). All read-only: no write method exists.

import type { Bitmap, DocumentKind, LinkTarget, Warning } from "../domain/models.js";
import type { RectPx } from "../domain/units.js";
import type { MediaItem } from "../domain/slides.js";

/** Unsubscribes a listener. */
export type Unsubscribe = () => void;

/** A file chosen by the user (dialog, drag-drop, share intent, argv). `id` is opaque to core. */
export interface OpenedFile { readonly id: string; readonly name: string; readonly size: number }
/** What the picker should offer. */
export interface PickRequest { readonly kinds: readonly DocumentKind[]; readonly multiple: boolean }

/** Read-only file access: pick, read, optionally watch. */
export interface FileSource {
  pick(req: PickRequest, signal?: AbortSignal): Promise<readonly OpenedFile[] | undefined>;
  read(file: OpenedFile, signal?: AbortSignal): Promise<Uint8Array>;
  /** Describes a file by its opaque id (name and current size), so a recent file can be checked against the limits before reading. */
  describe?(id: string): Promise<OpenedFile>;
  watch?(file: OpenedFile, listener: () => void): Unsubscribe;
}

/** System and user fonts (desktop); web/mobile have none and rely on the bundled pack. */
export interface FontProvider {
  systemFamilies(): Promise<readonly string[]>;
  fontBytes(family: string, style: string): Promise<Uint8Array | undefined>;
}

/** A URL that passed the link policy (`formats/links`); only that function creates one. */
export type SafeUrl = string & { readonly __safe: true };
/** Opens an external URL; called only after the policy check and confirmation. */
export interface LinkLauncher { open(url: SafeUrl, signal?: AbortSignal): Promise<void> }
/** Clipboard (text only). */
export interface Clipboard { writeText(text: string): Promise<void> }
/** Small persistent key-value storage (settings.json, recents). Synchronous by design (architect §4.4). */
export interface KeyValueStore { get(key: string): string | undefined; set(key: string, value: string): void; delete(key: string): void }
/** Wall-clock milliseconds. */
export interface Clock { now(): number }

/** Log levels. */
export type LogLevel = "debug" | "info" | "warn" | "error";
/** One redacted log entry. */
export interface LogEntry { readonly level: LogLevel; readonly scope: string; readonly message: string; readonly context: Readonly<Record<string, string | number | boolean>>; readonly time: number }
/** Receives log entries (console in dev, rotating file, OS log). */
export interface LogSink { write(entry: LogEntry): void }

/** Print settings (later phase). */
export interface PrintSettings { readonly copies: number; readonly pages?: readonly number[] }
/** Prints rendered page images (later phase). */
export interface Printer { printImages(pages: AsyncIterable<Bitmap>, settings: PrintSettings): Promise<void> }

/** A mounted media player. */
export interface MediaSession { play(): void; pause(): void; dispose(): void }
/** Hosts media playback over a slide (UI-owned). */
export interface MediaHost { mount(item: MediaItem, rect: RectPx): MediaSession }

/** Asks for a document password. `retry` is true after a wrong password. */
export interface PasswordRequest { readonly fileName: string; readonly retry: boolean; readonly attempt: number }
/** Asks to confirm an external link (the URL is shown to the user, never logged). */
export interface LinkConfirmRequest { readonly url: string }
/** Reader warnings shown once per document. */
export interface WarningsRequest { readonly fileName: string; readonly warnings: readonly Warning[]; readonly missingFonts: readonly string[] }
/** Confirms opening a file above the soft size limit. */
export interface LargeFileRequest { readonly fileName: string; readonly bytes: number; readonly softLimit: number }

/** Flows that need the user (architect §4.4). */
export interface ViewInteraction {
  requestPassword(req: PasswordRequest): Promise<string | undefined>;
  confirmExternalLink(req: LinkConfirmRequest): Promise<boolean>;
  showWarnings(req: WarningsRequest): Promise<void>;
  confirmLargeFile(req: LargeFileRequest): Promise<boolean>;
}

/** Navigation request raised by link activation inside a document. */
export interface NavigateRequest { readonly docId: string; readonly target: LinkTarget }
