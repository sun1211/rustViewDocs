// The open pipeline (architect §7.1): size check -> read -> detect -> engine -> password flow -> registry.

import type { DocumentKind } from "../domain/models.js";
import { resolveLimits } from "../formats/limits.js";
import { detect } from "../formats/detect.js";
import { ViewDocsError, legacyFormat, needsPassword, tooLarge, unsupportedFormat, wrongPassword } from "../errors/index.js";
import type { DocumentEngine, DocumentHandle } from "../interfaces/engine.js";
import type { Clock, FileSource, ViewInteraction } from "../interfaces/platform.js";
import { createLogger, redact } from "../log/index.js";
import { Emitter, type Unsubscribe } from "./events.js";

export interface OpenDocument {
  id: string;
  sourceId: string;
  name: string;
  kind: DocumentKind;
  handle: DocumentHandle;
  openedAt: number;
}

export type DocumentEvent =
  | { type: "opened"; doc: OpenDocument }
  | { type: "closed"; id: string }
  | { type: "failed"; sourceId: string; error: unknown };

const log = createLogger("document");
const MAX_PASSWORD_TRIES = 3;

export class DocumentService {
  private readonly docs = new Map<string, OpenDocument>();
  private readonly events = new Emitter<DocumentEvent>();
  private seq = 0;

  constructor(private readonly deps: { files: FileSource; engine: DocumentEngine; clock: Clock; interaction?: ViewInteraction }) {}

  onEvent(l: (e: DocumentEvent) => void): Unsubscribe { return this.events.on(l); }
  list(): OpenDocument[] { return [...this.docs.values()]; }
  get(id: string): OpenDocument | undefined { return this.docs.get(id); }

  async open(sourceId: string, opts: { password?: string } = {}): Promise<OpenDocument> {
    const { files, engine, clock, interaction } = this.deps;
    const name = files.name(sourceId);
    try {
      // Step 0: default limits (callers can later pass platform-specific ones)
      const limits = resolveLimits();
      // 1. Ask for the size first so a huge file is refused before any bytes are read
      const size = await files.size(sourceId);
      if (size > limits.maxFileBytes) throw tooLarge(size, limits.maxFileBytes);
      // 2. Read the bytes (read-only source; nothing can be written back)
      const bytes = await files.read(sourceId);

      // 3. Route by content, not by extension: the extension can lie (an RTF saved as .doc)
      const d = detect(bytes, name);
      // 4. Encrypted package and an engine that cannot decrypt: asking for a password would be a dead end
      if (d.encrypted && !engine.capabilities.password) {
        // Without a decrypting engine, asking for a password would be a dead end.
        throw needsPassword();
      }
      // 5. Legacy binary format and no engine support: tell the user how to convert
      if (d.legacy && !engine.capabilities.legacy) throw legacyFormat(name.split(".").pop()?.toUpperCase() ?? "This file");
      // 6. Content is not any Office/CSV format at all
      if (!d.kind && d.container === "unknown") throw unsupportedFormat("unknown content");

      let password = opts.password;
      let handle: DocumentHandle | undefined;
      // 7. Open with a bounded password loop: ask only when the engine says it needs one
      for (let attempt = 0; attempt < MAX_PASSWORD_TRIES && !handle; attempt++) {
        try {
          handle = await engine.open({ name, bytes, password });
        } catch (e) {
          const code = e instanceof ViewDocsError ? e.code : undefined;
          // Any other error (or no UI to ask with) is final
          if ((code !== "NEEDS_PASSWORD" && code !== "WRONG_PASSWORD") || !interaction) throw e;
          // Ask again; a retry flag tells the dialog the last password was wrong
          password = await interaction.askPassword(name, code === "WRONG_PASSWORD");
          // The user cancelled the dialog
          if (password === undefined) throw e;
          // Out of attempts: report a wrong password rather than the original error
          if (attempt === MAX_PASSWORD_TRIES - 1) throw wrongPassword();
        }
      }
      if (!handle) throw wrongPassword();

      // 8. Register only after the engine succeeded, then announce (state transition: opening -> open)
      const doc: OpenDocument = { id: `doc-${++this.seq}`, sourceId, name, kind: handle.kind, handle, openedAt: clock.now() };
      this.docs.set(doc.id, doc);
      log.info(`opened ${redact(name)} as ${doc.kind}`);
      this.events.emit({ type: "opened", doc });
      return doc;
    } catch (error) {
      // Failure path: log without the file name (redacted) and tell listeners so the UI can show it
      log.warn(`open failed for ${redact(name)}`);
      this.events.emit({ type: "failed", sourceId, error });
      throw error;
    }
  }

  close(id: string): void {
    // Unknown ids are ignored so closing twice is harmless
    const d = this.docs.get(id);
    if (!d) return;
    // Release engine memory before forgetting the document
    d.handle.dispose();
    this.docs.delete(id);
    this.events.emit({ type: "closed", id });
  }

  /** Re-reads the source and replaces the document, keeping the id slot semantics simple: close then open. */
  async reload(id: string): Promise<OpenDocument> {
    const d = this.docs.get(id);
    // Reload only makes sense for an open document
    if (!d) throw new ViewDocsError("NOT_FOUND", "That document is not open.");
    // Close first so the old handle's memory is freed even if the re-open fails
    this.close(id);
    return this.open(d.sourceId);
  }

  closeAll(): void { for (const id of [...this.docs.keys()]) this.close(id); }
}
