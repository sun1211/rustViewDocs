// Find with result navigation and cancellation of stale queries (architect §4.6 SearchService).

import type { FindHit, FindOptions, OpenLimits } from "../domain/models.js";
import type { ViewerFindOptions } from "../domain/search.js";
import { isAtOrAfter } from "../features/search/anchor.js";
import { normalizeQuery } from "../features/search/query.js";
import { SearchSession } from "../features/search/session.js";
import type { EngineDocument } from "../interfaces/document-engine.js";
import type { Unsubscribe } from "../interfaces/platform.js";
import { systemScheduler, withDeadline, type Scheduler } from "./deadline.js";
import { Emitter } from "./events.js";

/** Search state change. */
export interface SearchEvent { readonly docId: string; readonly session: SearchSession<FindHit> | undefined }

/** Runs searches; a newer search on the same document cancels the older one. */
export class SearchService {
  private readonly running = new Map<string, AbortController>();
  private readonly sessions = new Map<string, SearchSession<FindHit>>();
  private readonly events = new Emitter<SearchEvent>();

  constructor(private readonly limits: OpenLimits, private readonly scheduler: Scheduler = systemScheduler) {}

  /** Subscribes to search results. */
  onResults(listener: (e: SearchEvent) => void): Unsubscribe { return this.events.on(listener); }

  /** Searches a document; returns undefined when a newer search replaced this one. The query is never logged. */
  async search(docId: string, handle: EngineDocument, query: string, opts: ViewerFindOptions = {}, signal?: AbortSignal, accept?: (hit: FindHit) => boolean): Promise<SearchSession<FindHit> | undefined> {
    // Cancel the previous search of this document: its result would be stale
    this.running.get(docId)?.abort();
    const controller = new AbortController();
    signal?.addEventListener("abort", () => controller.abort(), { once: true });
    this.running.set(docId, controller);
    const q = normalizeQuery(query);
    // Empty query: clear results instead of matching everything
    if (!q) { this.sessions.delete(docId); this.events.emit({ docId, session: undefined }); return undefined; }
    // The anchor is ours (where stepping starts); the engine only gets its own options
    const { anchor, ...engineOptions } = opts;
    // Results are capped by the limit (and by the caller's own cap if lower)
    const capped: FindOptions = { ...engineOptions, maxResults: Math.min(opts.maxResults ?? Infinity, this.limits.maxSearchResults) };
    try {
      const hits = await withDeadline((s) => handle.find(q, capped, s), this.limits.maxOpenMillis, "find", controller.signal, this.scheduler);
      // A newer search started while this one ran: drop the result
      if (this.running.get(docId) !== controller) return undefined;
      // Hits the caller cannot show (cells in hidden rows or columns) are dropped before they are counted or stepped through
      const shown = accept ? hits.filter(accept) : hits;
      const session = new SearchSession(q, shown.slice(0, capped.maxResults));
      // Stepping starts at the anchor when there is one: the first "next" lands on the first hit at or after it
      if (anchor) session.seek((hit) => isAtOrAfter(hit, anchor));
      this.sessions.set(docId, session);
      this.events.emit({ docId, session });
      return session;
    } catch (e) {
      // Superseded searches end quietly; real errors propagate
      if (controller.signal.aborted && this.running.get(docId) !== controller) return undefined;
      throw e;
    } finally {
      if (this.running.get(docId) === controller) this.running.delete(docId);
    }
  }

  /** The current session of a document. */
  session(docId: string): SearchSession<FindHit> | undefined { return this.sessions.get(docId); }

  /** Clears results (closing the search bar or the document). */
  clear(docId: string): void {
    // Abort any running search, forget the session and tell listeners
    this.running.get(docId)?.abort();
    this.running.delete(docId);
    this.sessions.delete(docId);
    this.events.emit({ docId, session: undefined });
  }
}
