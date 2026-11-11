// Query syntax: `renewal notice "written notice" -draft in:contract kind:word page:2-5 sheet:totals`.
// Free words are ORed and ranked, quoted phrases are required, `-word` excludes, `key:value` narrows. Everything is capped.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.3 (query-parser), §1.4 (OR the terms), §4.9 (cap the terms).

import { DOCUMENT_KINDS, type DocumentKind } from "../../domain/models.js";
import type { PageRange, SearchFilters } from "../../domain/search.js";
import { foldText, phraseText } from "./fold.js";
import { MAX_QUERY_LENGTH } from "./query.js";
import { tokenize } from "./tokenizer.js";

/** Most distinct terms a query contributes (compound words add their parts); the rest is dropped and `truncated` is set. */
export const MAX_QUERY_TERMS = 48;
/** Most quoted phrases kept. */
export const MAX_PHRASES = 8;
/** Most exclusions (`-word`, `-"phrase"`) kept. */
export const MAX_EXCLUSIONS = 16;
/** Most values kept per filter key. */
export const MAX_FILTER_VALUES = 8;

/** A phrase compared as folded words, with the terms a chunk must contain to possibly hold it. */
export interface PhraseQuery {
  /** `phraseText` key of the phrase. */
  readonly key: string;
  /** Terms of the phrase (compounds and parts); a chunk without all of them cannot contain it. */
  readonly terms: readonly string[];
}

/** A query split into what each signal needs. */
export interface ParsedQuery {
  /** The normalised query text. */
  readonly raw: string;
  /** Distinct folded terms of free words and quoted phrases, in order: what BM25 scores. */
  readonly terms: readonly string[];
  /** Quoted phrases: every one is required. */
  readonly phrases: readonly PhraseQuery[];
  /** The free words as one phrase (the exact signal looks for it), or undefined when there are none. */
  readonly freePhrase: PhraseQuery | undefined;
  /** Terms of the last free word while the user is still typing it (no trailing space): prefix matching applies to them. */
  readonly prefixTerms: readonly string[];
  /** Excluded phrases; a single excluded word is a one-word phrase. */
  readonly excludes: readonly PhraseQuery[];
  readonly filters: SearchFilters;
  /** True when something can be matched positively (an exclusion-only query matches nothing). */
  readonly hasPositive: boolean;
  /** Query parts that were not understood. */
  readonly ignored: readonly string[];
  /** True when a cap dropped part of the query. */
  readonly truncated: boolean;
}

/** One lexical item of a query: optional minus, optional `key:`, then a quoted string or a run of non-space characters. */
const ITEM = /(-?)(?:([A-Za-z]+):)?(?:"([^"]*)"|(\S+))/gu;
/** Names accepted for a document kind in `kind:`. */
const KIND_ALIASES: Readonly<Record<string, DocumentKind>> = {
  word: "word", doc: "word", docx: "word", document: "word", text: "word",
  sheet: "sheet", xlsx: "sheet", excel: "sheet", spreadsheet: "sheet", xls: "sheet", csv: "sheet",
  slides: "slides", slide: "slides", pptx: "slides", deck: "slides", powerpoint: "slides", ppt: "slides",
  pdf: "pdf", vector: "vector", design: "design", figma: "design", fig: "design",
};

/** Parses a query. Never throws: whatever cannot be understood is listed in `ignored`. */
export function parseSearchQuery(input: string): ParsedQuery {
  // 1. Normalise and cap the length; remember whether the user may still be typing the last word
  const collapsed = input.replace(/\s+/g, " ").trim();
  const raw = collapsed.slice(0, MAX_QUERY_LENGTH);
  const typing = input !== "" && !/\s$/.test(input);
  const state = newState();
  state.truncated = collapsed.length > MAX_QUERY_LENGTH;
  // 2. Walk the items left to right; each is a filter, an exclusion, a quoted phrase or a free word
  let lastFree: string | undefined;
  for (const m of raw.matchAll(ITEM)) {
    const negative = m[1] === "-";
    const key = m[2];
    const quoted = m[3];
    const bare = m[4];
    const value = quoted ?? bare;
    // Only a free word can be "still being typed", so every other kind of item resets it
    lastFree = undefined;
    if (key !== undefined && value !== undefined && isFilterKey(key)) {
      // A negated filter has no meaning here; it is reported instead of silently inverted
      if (negative) state.ignored.push(m[0]);
      else addFilter(state, key.toLowerCase(), value, m[0]);
      continue;
    }
    // Not a filter: "https://x" is one word, so the `key:` part goes back into the text
    if (quoted !== undefined) {
      addPhrase(state, quoted, negative);
      continue;
    }
    lastFree = addWord(state, `${key !== undefined ? `${key}:` : ""}${bare ?? ""}`, negative);
  }
  // 3. Assemble: the free words as one phrase for the exact signal, the last word's terms for prefix matching
  const freeKey = phraseText(state.freeWords.join(" "));
  const freePhrase = freeKey === "" ? undefined : toPhrase(freeKey);
  const prefixTerms = typing && lastFree !== undefined ? tokenize(lastFree).map((t) => t.term) : [];
  return {
    raw, terms: state.terms, phrases: state.phrases, freePhrase, prefixTerms: [...new Set(prefixTerms)], excludes: state.excludes,
    filters: { docs: state.docs, kinds: state.kinds, pages: state.pages, sheets: state.sheets },
    hasPositive: state.terms.length > 0 || state.phrases.length > 0,
    ignored: state.ignored, truncated: state.truncated,
  };
}

/** Mutable parse state, local to one call (the module itself holds none). */
interface ParseState {
  terms: string[];
  phrases: PhraseQuery[];
  excludes: PhraseQuery[];
  freeWords: string[];
  docs: string[];
  kinds: DocumentKind[];
  sheets: string[];
  pages: PageRange | undefined;
  ignored: string[];
  truncated: boolean;
}

/** An empty parse state. */
function newState(): ParseState {
  return { terms: [], phrases: [], excludes: [], freeWords: [], docs: [], kinds: [], sheets: [], pages: undefined, ignored: [], truncated: false };
}

/** True for the filter keys the syntax knows (anything else with a colon is ordinary text). */
function isFilterKey(key: string): boolean {
  return ["in", "kind", "type", "page", "slide", "sheet"].includes(key.toLowerCase());
}

/** A phrase key with its terms. */
function toPhrase(key: string): PhraseQuery {
  // The terms come from the key itself, so a phrase and the text it is compared with are tokenised alike
  return { key, terms: [...new Set(tokenize(key).map((t) => t.term))] };
}

/** Adds the terms of a text to the BM25 term list, deduplicated and capped. */
function addTerms(state: ParseState, text: string): void {
  for (const token of tokenize(text)) {
    if (state.terms.includes(token.term)) continue;
    // Past the cap the rest of the query is dropped and the caller is told
    if (state.terms.length >= MAX_QUERY_TERMS) { state.truncated = true; return; }
    state.terms.push(token.term);
  }
}

/** A free word or an excluded word. Returns the word when it was kept as a positive free word. */
function addWord(state: ParseState, word: string, negative: boolean): string | undefined {
  // A word with no letters or digits (a lone quote, dashes) says nothing
  const key = phraseText(word);
  if (key === "") return undefined;
  if (negative) {
    // An excluded word is a one-word phrase, so it is checked the same way as an excluded phrase
    if (state.excludes.length >= MAX_EXCLUSIONS) state.truncated = true;
    else state.excludes.push(toPhrase(key));
    return undefined;
  }
  state.freeWords.push(word);
  addTerms(state, word);
  return word;
}

/** A quoted phrase: required when positive, excluded when negated. */
function addPhrase(state: ParseState, text: string, negative: boolean): void {
  const key = phraseText(text);
  if (key === "") return;
  if (negative) {
    if (state.excludes.length >= MAX_EXCLUSIONS) state.truncated = true;
    else state.excludes.push(toPhrase(key));
    return;
  }
  // Past the cap the phrase is dropped and the caller is told the query was cut
  if (state.phrases.length >= MAX_PHRASES) { state.truncated = true; return; }
  state.phrases.push(toPhrase(key));
  // The phrase's words are also scored, so the best passages rise even among those that contain it
  addTerms(state, text);
}

/** Applies one `key:value` filter, or reports it as ignored when the value is unusable. */
function addFilter(state: ParseState, key: string, value: string, original: string): void {
  // A quoted value arrives with its quotes; they are not part of the name
  const clean = value.replace(/^"|"$/g, "");
  const folded = foldText(clean).trim();
  if (folded === "") { state.ignored.push(original); return; }
  switch (key) {
    case "in":
      pushLimited(state, state.docs, folded);
      return;
    case "sheet":
      pushLimited(state, state.sheets, folded);
      return;
    case "kind":
    case "type": {
      // Unknown kinds are reported: silently matching everything would hide the typo
      const kind = KIND_ALIASES[folded];
      if (kind === undefined || !DOCUMENT_KINDS.includes(kind)) { state.ignored.push(original); return; }
      if (!state.kinds.includes(kind) && state.kinds.length < MAX_FILTER_VALUES) state.kinds.push(kind);
      return;
    }
    default: {
      // `page:` and `slide:` take a number or a range "3-5"
      const pages = parsePageRange(folded);
      if (pages === undefined) state.ignored.push(original);
      else state.pages = pages;
    }
  }
}

/** Adds a filter value unless the list is full. */
function pushLimited(state: ParseState, list: string[], value: string): void {
  if (list.includes(value)) return;
  if (list.length >= MAX_FILTER_VALUES) { state.truncated = true; return; }
  list.push(value);
}

/** Parses "3" or "3-5" into an inclusive 1-based range, or undefined when it is not one. */
function parsePageRange(value: string): PageRange | undefined {
  // Matches one number or two numbers joined by a dash; the bounds keep the values sane
  const m = /^(\d{1,7})(?:-(\d{1,7}))?$/.exec(value);
  if (!m) return undefined;
  const from = Number(m[1]);
  const to = m[2] === undefined ? from : Number(m[2]);
  // Pages start at 1 and a range runs forward
  if (from < 1 || to < from) return undefined;
  return { from, to };
}
