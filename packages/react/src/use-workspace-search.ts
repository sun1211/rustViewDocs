// Hybrid search over every open document for the palette (ADR 0025): starts the index when the palette opens, waits a
// moment after the last keystroke, lets the newest request win, and asks again when the index grows.
import { useCallback, useEffect, useMemo, useState } from "react";
import type { DocumentCoverage, SearchHit, SearchScope } from "@viewdocs/core/domain";
import { isCancelled } from "@viewdocs/core/errors";
import { useRuntime } from "./runtime.js";
import { ignoreGone } from "./is-gone.js";
import { useSnapshot } from "./use-snapshot.js";

/** Wait after the last keystroke before searching, in ms. */
const WORKSPACE_DEBOUNCE_MS = 120;
/** Results shown first, and added by each "show more". */
export const WORKSPACE_PAGE_SIZE = 20;
/** Most results ever asked for (the host clamps again to its own limit). */
const WORKSPACE_MAX_RESULTS = 200;

/** State and actions of a workspace search. */
export interface WorkspaceSearchState {
  readonly hits: readonly SearchHit[];
  /** Size of the candidate pool (what "show more" can reach). */
  readonly total: number;
  /** Documents whose index is unfinished: results may be missing. */
  readonly pending: number;
  readonly coverage: readonly DocumentCoverage[];
  readonly searching: boolean;
  /** Parts of the query that were not understood (unknown filter, bad page range). */
  readonly ignored: readonly string[];
  readonly truncatedQuery: boolean;
  /** True when the last request failed (the UI says so instead of showing stale hits as current). */
  readonly failed: boolean;
  readonly canShowMore: boolean;
  readonly showMore: () => void;
}

/** The empty state: nothing asked, nothing shown. */
const IDLE: Omit<WorkspaceSearchState, "showMore"> = { hits: [], total: 0, pending: 0, coverage: [], searching: false, ignored: [], truncatedQuery: false, failed: false, canShowMore: false };

/** Searches the open documents for `query` while `enabled` (the palette is open); results reset when it closes. */
export function useWorkspaceSearch(query: string, scope: SearchScope, enabled: boolean): WorkspaceSearchState {
  const { viewer } = useRuntime();
  // The index revision changes whenever a document's index changes state: that is the cue to ask again
  const indexRevision = useSnapshot()?.searchIndex.revision ?? 0;
  const scopeKey = scope.kind === "all" ? "all" : `doc:${scope.docId}`;
  const key = `${scopeKey}\u0000${query}`;
  const [more, setMore] = useState({ key: "", limit: WORKSPACE_PAGE_SIZE });
  const [answer, setAnswer] = useState<Omit<WorkspaceSearchState, "showMore">>(IDLE);
  // "Show more" only applies to the query it was pressed for; a new query starts at the first page again
  const limit = more.key === key ? more.limit : WORKSPACE_PAGE_SIZE;

  // 1. Opening the palette starts indexing every open document (idempotent, returns at once)
  useEffect(() => {
    if (enabled) void viewer.prepareSearch().catch(ignoreGone);
  }, [viewer, enabled]);

  // 2. Search after a pause; every change cancels the request before it
  useEffect(() => {
    // Closed or blank: show nothing and ask nothing
    if (!enabled || query.trim() === "") {
      setAnswer(IDLE);
      return undefined;
    }
    const controller = new AbortController();
    setAnswer((previous) => ({ ...previous, searching: true }));
    const timer = setTimeout(() => {
      viewer.searchAll({ query, scope, limit }, controller.signal).then((res) => {
        // A newer request replaced this one: its answer is the one to show
        if (controller.signal.aborted) return;
        setAnswer({
          hits: res.hits, total: res.total, pending: res.pending, coverage: res.coverage, searching: false, ignored: res.ignored, truncatedQuery: res.truncatedQuery, failed: false,
          canShowMore: res.offset + res.hits.length < res.total && limit < WORKSPACE_MAX_RESULTS,
        });
      }, (err: unknown) => {
        // Superseded and closed-document races end quietly; a real failure is shown as a failure
        if (isCancelled(err) || controller.signal.aborted) return;
        setAnswer({ ...IDLE, failed: true });
      });
    }, WORKSPACE_DEBOUNCE_MS);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
    // The scope object is rebuilt by callers each render; its key stands for it
  }, [viewer, enabled, query, scopeKey, limit, indexRevision]);

  const showMore = useCallback(() => { setMore({ key, limit: Math.min(limit + WORKSPACE_PAGE_SIZE, WORKSPACE_MAX_RESULTS) }); }, [key, limit]);
  return useMemo(() => ({ ...answer, showMore }), [answer, showMore]);
}
