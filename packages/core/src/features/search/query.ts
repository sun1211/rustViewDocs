// Query handling shared by engines and services.

import type { FindOptions } from "../../domain/models.js";

/** Longest query accepted (longer input is cut). */
export const MAX_QUERY_LENGTH = 256;

/** Collapses whitespace, trims and caps the length. */
export function normalizeQuery(q: string): string {
  return q.replace(/\s+/g, " ").trim().slice(0, MAX_QUERY_LENGTH);
}

/** Start offsets of non-overlapping matches of `query` in `text`. */
export function findInText(text: string, query: string, opts: FindOptions = {}): readonly number[] {
  const q = normalizeQuery(query);
  // An empty query matches nothing, not everything
  if (!q) return [];
  // Case-insensitive search lowercases both sides once
  const hay = opts.matchCase ? text : text.toLowerCase();
  const needle = opts.matchCase ? q : q.toLowerCase();
  const out: number[] = [];
  const isWord = (ch: string | undefined): boolean => !!ch && /[\p{L}\p{N}_]/u.test(ch);
  for (let i = hay.indexOf(needle); i >= 0; i = hay.indexOf(needle, i + needle.length)) {
    // Whole-word mode rejects matches touching letters or digits on either side
    if (opts.wholeWord && (isWord(hay[i - 1]) || isWord(hay[i + needle.length]))) continue;
    out.push(i);
    // Stop at the caller's cap
    if (opts.maxResults !== undefined && out.length >= opts.maxResults) break;
  }
  return out;
}
