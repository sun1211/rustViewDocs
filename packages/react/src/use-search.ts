// Search state for one document: debounced queries, cancellation of stale ones, next/previous with the host's cursor.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ChunkLocation, FindHit } from "@viewdocs/core/domain";
import { isCancelled } from "@viewdocs/core/errors";
import { ignoreGone } from "./is-gone.js";
import { useRuntime } from "./runtime.js";
import { useSnapshot } from "./use-snapshot.js";

/** Wait after the last keystroke before searching, in ms. */
const SEARCH_DEBOUNCE_MS = 150;

/** State and actions of a search. */
export interface SearchState {
  readonly query: string;
  readonly matchCase: boolean;
  readonly hits: readonly FindHit[];
  readonly total: number;
  /** 0-based position of the current hit; -1 when there is none. */
  readonly position: number;
  readonly current: FindHit | undefined;
  readonly searching: boolean;
  /** Alternative spellings when the finished search found nothing (words of this document that are close to the query). */
  readonly suggestions: readonly string[];
  readonly setQuery: (query: string) => void;
  /** Sets the query and starts stepping at `anchor` (the place of a palette result) instead of at the first hit of the document. */
  readonly start: (query: string, anchor: ChunkLocation) => void;
  readonly setMatchCase: (matchCase: boolean) => void;
  readonly next: () => void;
  readonly previous: () => void;
  readonly clear: () => void;
}

/** Searches the document `docId`; results reset when the document or its layout revision changes. */
export function useSearch(docId: string | undefined, revision: number): SearchState {
  // Query, option and results are separate states so typing never waits for the host
  // Results are replaced as a whole when a search finishes
  const { viewer } = useRuntime();
  const [query, setQueryState] = useState("");
  const [matchCase, setMatchCase] = useState(false);
  const [hits, setHits] = useState<readonly FindHit[]>([]);
  const [position, setPosition] = useState(-1);
  const [searching, setSearching] = useState(false);
  const running = useRef<AbortController | undefined>(undefined);
  // The anchor of the next search only: it is used once and forgotten, so later typing starts from the top again
  const anchorRef = useRef<ChunkLocation | undefined>(undefined);
  // Starting the same query again must still run it, so each start changes this counter
  const [startCount, setStartCount] = useState(0);
  // The query the last finished search answered: suggestions are only offered for a query that really found nothing
  const [answered, setAnswered] = useState("");
  const [suggestions, setSuggestions] = useState<readonly string[]>([]);
  // The index revision changes when a document's index changes state: the cue to ask for suggestions again
  const indexRevision = useSnapshot()?.searchIndex.revision ?? 0;

  // Run the search after a pause; every new input cancels the previous request on the way
  useEffect(() => {
    // Nothing to search: reset
    if (docId === undefined || query.trim() === "") {
      setHits([]);
      setPosition(-1);
      setSearching(false);
      setAnswered("");
      if (docId !== undefined) void viewer.clearSearch(docId);
      return undefined;
    }
    const controller = new AbortController();
    running.current = controller;
    setSearching(true);
    // The anchor stays until a search has answered with it (an effect that runs twice must not lose it)
    const anchor = anchorRef.current;
    const timer = setTimeout(() => {
      viewer.search(docId, query, { matchCase, ...(anchor ? { anchor } : {}) }, controller.signal).then(async (outcome) => {
        // Moving the cursor is a host call; its answer holds the new position
        if (controller.signal.aborted) return;
        setHits(outcome.hits);
        setSearching(false);
        setAnswered(query);
        // The anchor has been used: later searches (more typing, match case) start from the top again
        anchorRef.current = undefined;
        // Jump to the first match like every viewer does
        if (outcome.hits.length === 0) {
          setPosition(-1);
          return;
        }
        const step = await viewer.searchStep(docId, "next");
        if (!controller.signal.aborted) setPosition(step.position);
      }, (err: unknown) => {
        // Superseded and cancelled searches end quietly
        if (!isCancelled(err) && !controller.signal.aborted) setSearching(false);
      });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [viewer, docId, revision, query, matchCase, startCount]);

  // When a finished search found nothing, offer the document's own words that are close to what was typed
  useEffect(() => {
    if (docId === undefined || answered !== query || query.trim() === "" || hits.length > 0) {
      setSuggestions([]);
      return undefined;
    }
    // A newer query or a closed document makes this answer stale; `current` drops it
    let current = true;
    viewer.suggest(docId, query).then((found) => { if (current) setSuggestions(found); }, (err: unknown) => {
      // The document closed meanwhile: nothing to suggest. Real failures are reported like every other call
      if (current) setSuggestions([]);
      ignoreGone(err);
    });
    return () => { current = false; };
  }, [viewer, docId, query, answered, hits.length, indexRevision]);

  const step = useCallback((direction: "next" | "previous") => {
    if (docId === undefined) return;
    void viewer.searchStep(docId, direction).then((s) => { setPosition(s.position); });
  }, [viewer, docId]);
  const next = useCallback(() => { step("next"); }, [step]);
  const previous = useCallback(() => { step("previous"); }, [step]);
  const clear = useCallback(() => { setQueryState(""); }, []);
  // Typing starts from the top of the document: it drops an anchor that was never used
  const setQuery = useCallback((q: string) => { anchorRef.current = undefined; setQueryState(q); }, []);
  const start = useCallback((q: string, anchor: ChunkLocation) => {
    anchorRef.current = anchor;
    setQueryState(q);
    setStartCount((n) => n + 1);
  }, []);
  const current = position >= 0 ? hits[position] : undefined;
  return useMemo(
    () => ({ query, matchCase, hits, total: hits.length, position, current, searching, suggestions, setQuery, start, setMatchCase, next, previous, clear }),
    [query, matchCase, hits, position, current, searching, suggestions, setQuery, start, next, previous, clear],
  );
}

/** Groups paged hits by page or slide index for the overlay layer. */
export function hitsByPage(hits: readonly FindHit[]): ReadonlyMap<number, readonly (FindHit & { readonly kind: "paged" })[]> {
  // Hits are grouped once and read per page by the overlay layer
  const byPage = new Map<number, (FindHit & { readonly kind: "paged" })[]>();
  for (const hit of hits) {
    // Cell hits belong to sheets and are shown by the grid instead
    if (hit.kind !== "paged") continue;
    const list = byPage.get(hit.index) ?? [];
    list.push(hit);
    byPage.set(hit.index, list);
  }
  return byPage;
}
