// Search state for one document: debounced queries, cancellation of stale ones, next/previous with the host's cursor.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FindHit } from "@viewdocs/core/domain";
import { isCancelled } from "@viewdocs/core/errors";
import { useRuntime } from "./runtime.js";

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
  readonly setQuery: (query: string) => void;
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

  // Run the search after a pause; every new input cancels the previous request on the way
  useEffect(() => {
    // Nothing to search: reset
    if (docId === undefined || query.trim() === "") {
      setHits([]);
      setPosition(-1);
      setSearching(false);
      if (docId !== undefined) void viewer.clearSearch(docId);
      return undefined;
    }
    const controller = new AbortController();
    running.current = controller;
    setSearching(true);
    const timer = setTimeout(() => {
      viewer.search(docId, query, { matchCase }, controller.signal).then(async (outcome) => {
        // Moving the cursor is a host call; its answer holds the new position
        if (controller.signal.aborted) return;
        setHits(outcome.hits);
        setSearching(false);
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
  }, [viewer, docId, revision, query, matchCase]);

  const step = useCallback((direction: "next" | "previous") => {
    if (docId === undefined) return;
    void viewer.searchStep(docId, direction).then((s) => { setPosition(s.position); });
  }, [viewer, docId]);
  const next = useCallback(() => { step("next"); }, [step]);
  const previous = useCallback(() => { step("previous"); }, [step]);
  const clear = useCallback(() => { setQueryState(""); }, []);
  const current = position >= 0 ? hits[position] : undefined;
  return useMemo(
    () => ({ query, matchCase, hits, total: hits.length, position, current, searching, setQuery: setQueryState, setMatchCase, next, previous, clear }),
    [query, matchCase, hits, position, current, searching, next, previous, clear],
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
