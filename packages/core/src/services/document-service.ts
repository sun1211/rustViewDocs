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
      const limits = resolveLimits();
      const size = await files.size(sourceId);
      if (size > limits.maxFileBytes) throw tooLarge(size, limits.maxFileBytes);
      const bytes = await files.read(sourceId);

      const d = detect(bytes, name);
      if (d.encrypted && !engine.capabilities.password) {
        // Without a decrypting engine, asking for a password would be a dead end.
        throw needsPassword();
      }
      if (d.legacy && !engine.capabilities.legacy) throw legacyFormat(name.split(".").pop()?.toUpperCase() ?? "This file");
      if (!d.kind && d.container === "unknown") throw unsupportedFormat("unknown content");

      let password = opts.password;
      let handle: DocumentHandle | undefined;
      for (let attempt = 0; attempt < MAX_PASSWORD_TRIES && !handle; attempt++) {
        try {
          handle = await engine.open({ name, bytes, password });
        } catch (e) {
          const code = e instanceof ViewDocsError ? e.code : undefined;
          if ((code !== "NEEDS_PASSWORD" && code !== "WRONG_PASSWORD") || !interaction) throw e;
          password = await interaction.askPassword(name, code === "WRONG_PASSWORD");
          if (password === undefined) throw e;
          if (attempt === MAX_PASSWORD_TRIES - 1) throw wrongPassword();
        }
      }
      if (!handle) throw wrongPassword();

      const doc: OpenDocument = { id: `doc-${++this.seq}`, sourceId, name, kind: handle.kind, handle, openedAt: clock.now() };
      this.docs.set(doc.id, doc);
      log.info(`opened ${redact(name)} as ${doc.kind}`);
      this.events.emit({ type: "opened", doc });
      return doc;
    } catch (error) {
      log.warn(`open failed for ${redact(name)}`);
      this.events.emit({ type: "failed", sourceId, error });
      throw error;
    }
  }

  close(id: string): void {
    const d = this.docs.get(id);
    if (!d) return;
    d.handle.dispose();
    this.docs.delete(id);
    this.events.emit({ type: "closed", id });
  }

  /** Re-reads the source and replaces the document, keeping the id slot semantics simple: close then open. */
  async reload(id: string): Promise<OpenDocument> {
    const d = this.docs.get(id);
    if (!d) throw new ViewDocsError("NOT_FOUND", "That document is not open.");
    this.close(id);
    return this.open(d.sourceId);
  }

  closeAll(): void { for (const id of [...this.docs.keys()]) this.close(id); }
}
