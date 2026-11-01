// The open pipeline (architect §7.1) and the registry of open documents.
// Engine: $WORDCRAFT engine/io.rs read_bytes, $GRIDCRAFT engine/io.rs open_bytes_with (password flow),
// $DECKCRAFT pptx::import_checked.

import type { DocumentInfo, DocumentKind, OpenLimits, Warning } from "../domain/models.js";
import { CancelledError, LimitError, NeedsPasswordError, NotFoundError, UnsupportedFormatError, WrongPasswordError } from "../errors/index.js";
import { detectKind } from "../formats/detect-kind.js";
import { SUPPORTED_FORMATS, formatForExtension } from "../formats/support.js";
import type { DocumentEngine, EngineDocument } from "../interfaces/document-engine.js";
import type { Clock, FileSource, OpenedFile, Unsubscribe, ViewInteraction } from "../interfaces/platform.js";
import { redactFileName } from "../log/redact.js";
import { silentLog, type Log } from "../log/log.js";
import { systemScheduler, withDeadline, type Scheduler } from "./deadline.js";
import { Emitter } from "./events.js";

/** Bounded password attempts (convention §11.4). */
export const MAX_PASSWORD_ATTEMPTS = 5;

/** One open document. The handle stays in the service; stores get metadata only. */
export interface OpenDocument {
  readonly id: string;
  readonly file: OpenedFile;
  readonly kind: DocumentKind;
  readonly info: DocumentInfo;
  readonly warnings: readonly Warning[];
  readonly missingFonts: readonly string[];
  readonly handle: EngineDocument;
  readonly openedAt: number;
}

/** Lifecycle events (state transitions opening → open | failed, open → closed). */
export type DocumentEvent =
  | { readonly type: "opening"; readonly fileName: string }
  | { readonly type: "opened"; readonly doc: OpenDocument }
  | { readonly type: "failed"; readonly fileName: string; readonly error: unknown }
  | { readonly type: "closed"; readonly id: string }
  | { readonly type: "changed-on-disk"; readonly id: string }
  | { readonly type: "reloaded"; readonly previousId: string; readonly doc: OpenDocument };

/** Dependencies of the document service. */
export interface DocumentServiceDeps {
  readonly files: FileSource;
  readonly engine: DocumentEngine;
  readonly interaction: ViewInteraction;
  readonly clock: Clock;
  readonly limits: OpenLimits;
  readonly log?: Log;
  readonly scheduler?: Scheduler;
  /** Random document ids (never derived from the file name). */
  readonly newId?: () => string;
}

/** Opens, tracks, reloads and closes documents. */
export class DocumentService {
  private readonly docs = new Map<string, OpenDocument>();
  private readonly watchers = new Map<string, Unsubscribe>();
  private readonly events = new Emitter<DocumentEvent>();
  private readonly log: Log;
  private readonly newId: () => string;

  constructor(private readonly deps: DocumentServiceDeps) {
    this.log = deps.log ?? silentLog;
    // Random ids: logs may carry the id, so it must not reveal anything about the file
    this.newId = deps.newId ?? (() => `doc-${Math.random().toString(36).slice(2, 10)}`);
  }

  /** Subscribes to lifecycle events. */
  onEvent(listener: (e: DocumentEvent) => void): Unsubscribe { return this.events.on(listener); }
  /** All open documents. */
  list(): readonly OpenDocument[] { return [...this.docs.values()]; }
  /** One open document, or undefined. */
  get(id: string): OpenDocument | undefined { return this.docs.get(id); }

  /** Opens a file: size checks → read → detect → engine open with password loop → warnings → register. */
  async open(file: OpenedFile, signal?: AbortSignal): Promise<OpenDocument> {
    const { files, interaction, limits, clock } = this.deps;
    const ext = redactFileName(file.name);
    this.events.emit({ type: "opening", fileName: file.name });
    try {
      // 1. Hard size limit first, so a huge file is never read into memory
      if (file.size > limits.maxFileBytes) throw new LimitError("maxFileBytes", file.size, limits.maxFileBytes);
      // 2. Above the soft limit the user decides
      if (file.size > limits.softFileBytes) {
        const ok = await interaction.confirmLargeFile({ fileName: file.name, bytes: file.size, softLimit: limits.softFileBytes });
        if (!ok) throw new CancelledError();
      }
      // 3. Read the bytes read-only (no write handle exists anywhere) and re-check the real size
      const bytes = await files.read(file, signal);
      if (bytes.length > limits.maxFileBytes) throw new LimitError("maxFileBytes", bytes.length, limits.maxFileBytes);

      // 4. Route by content; the extension can lie
      const kind = this.route(bytes, file.name);

      // 5. Engine open under a deadline, with a bounded password loop
      const handle = await this.openWithPasswordLoop(kind, file, bytes, signal);

      // 6. Register first, then show warnings once (they never block viewing)
      const doc: OpenDocument = {
        id: this.newId(), file, kind: handle.kind, info: handle.info, warnings: handle.warnings,
        missingFonts: handle.missingFonts, handle, openedAt: clock.now(),
      };
      this.docs.set(doc.id, doc);
      this.watch(doc);
      this.log.info("document opened", { docId: doc.id, kind: doc.kind, format: ext, bytes: bytes.length });
      if (doc.warnings.length || doc.missingFonts.length) {
        await interaction.showWarnings({ fileName: file.name, warnings: doc.warnings, missingFonts: doc.missingFonts });
      }
      this.events.emit({ type: "opened", doc });
      return doc;
    } catch (error) {
      // Failure path: log only the error kind and extension, tell listeners so the UI can show it
      this.log.warn("open failed", { format: ext, errorKind: error instanceof Error ? error.name : "unknown" });
      this.events.emit({ type: "failed", fileName: file.name, error });
      throw error;
    }
  }

  /** Early routing: unsupported or legacy-only formats fail before the engine is asked. */
  private route(bytes: Uint8Array, name: string): DocumentKind {
    const d = detectKind(bytes, name);
    const caps = this.deps.engine.capabilities;
    // Encrypted files: the kind comes from the extension; refuse kinds whose engine cannot decrypt
    if (d.encrypted) {
      const kind = d.kind ?? formatForExtension(name)?.kind;
      if (!kind || !caps[kind].password) throw new UnsupportedFormatError(`${d.format ?? "unknown"}-encrypted`);
      return kind;
    }
    // Unknown content is refused with the extension as the only hint
    if (!d.kind || !d.format) throw new UnsupportedFormatError(formatForExtension(name)?.format ?? "unknown");
    // The engine must list the format (legacy .ppt and .odp are known but not readable); say when it is a legacy binary
    const legacy = SUPPORTED_FORMATS.some((f) => f.format === d.format && f.legacy);
    if (!caps[d.kind].formats.includes(d.format)) throw new UnsupportedFormatError(d.format, legacy);
    return d.kind;
  }

  /** Calls the engine; on NeedsPassword/WrongPassword asks the user and retries, at most MAX_PASSWORD_ATTEMPTS times. */
  private async openWithPasswordLoop(kind: DocumentKind, file: OpenedFile, bytes: Uint8Array, signal?: AbortSignal): Promise<EngineDocument> {
    const { engine, interaction, limits } = this.deps;
    // The password lives only in this local variable: never stored, logged or emitted
    let password: string | undefined;
    for (let attempt = 0; ; attempt++) {
      try {
        const req = password === undefined ? { name: file.name, bytes, limits } : { name: file.name, bytes, limits, password };
        const handle = await withDeadline((s) => engine.open(req, s), limits.maxOpenMillis, "open", signal, this.deps.scheduler ?? systemScheduler);
        // The engine must agree with the routed kind; a mismatch means the file lied about itself
        if (handle.kind !== kind) this.log.warn("kind differs from routing", { kind: handle.kind });
        return handle;
      } catch (e) {
        // Only password errors loop; everything else is final
        if (!(e instanceof NeedsPasswordError) && !(e instanceof WrongPasswordError)) throw e;
        // Out of attempts: report a wrong password
        if (attempt + 1 >= MAX_PASSWORD_ATTEMPTS) throw new WrongPasswordError();
        password = await interaction.requestPassword({ fileName: file.name, retry: e instanceof WrongPasswordError, attempt: attempt + 1 });
        // The user cancelled the dialog
        if (password === undefined) throw new CancelledError();
      }
    }
  }

  /** Starts watching the source for changes when the platform supports it (offer reload, never auto-replace). */
  private watch(doc: OpenDocument): void {
    const w = this.deps.files.watch;
    if (!w) return;
    this.watchers.set(doc.id, w.call(this.deps.files, doc.file, () => this.events.emit({ type: "changed-on-disk", id: doc.id })));
  }

  /** Closes a document: stops watching, disposes the engine handle, forgets it. Unknown ids are ignored. */
  close(id: string): void {
    // Stop watching the file before disposing the engine handle
    const d = this.docs.get(id);
    if (!d) return;
    this.watchers.get(id)?.();
    this.watchers.delete(id);
    // Release engine memory before forgetting the document
    d.handle.dispose();
    this.docs.delete(id);
    this.events.emit({ type: "closed", id });
  }

  /** Re-reads the file and opens a new handle; the old one is disposed only after the new one succeeded. */
  async reload(id: string, signal?: AbortSignal): Promise<OpenDocument> {
    const old = this.docs.get(id);
    if (!old) throw new NotFoundError("document");
    // Open first: if the new version fails, the old view stays usable
    const doc = await this.open(old.file, signal);
    this.close(id);
    this.events.emit({ type: "reloaded", previousId: id, doc });
    return doc;
  }

  /** Closes every document (app shutdown). */
  closeAll(): void {
    for (const id of [...this.docs.keys()]) this.close(id);
  }
}
