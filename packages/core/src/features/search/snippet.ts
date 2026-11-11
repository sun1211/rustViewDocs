// Snippets: a short excerpt around the densest matches, with the matched ranges as data. Never HTML (the UI renders spans
// and React escapes the text), so document text can carry markup without it ever being interpreted.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.9 (HTML-escape highlights; ranges and spans).

import type { Snippet, TextRange } from "../../domain/search.js";
import { tokenize } from "./tokenizer.js";

/** Default snippet length in characters. */
export const SNIPPET_CHARS = 160;
/** How far before the first match the excerpt starts, so the match has some context. */
const LEAD_CHARS = 48;
/** Most ranges one text yields (a very repetitive passage would otherwise produce thousands of spans). */
export const MAX_MARKS = 200;

/** Sorts ranges and merges those that overlap or touch. */
export function mergeRanges(ranges: readonly TextRange[]): TextRange[] {
  // Sorted by start, a single pass can merge neighbours
  const sorted = [...ranges].sort((a, b) => a.start - b.start || a.end - b.end);
  const out: TextRange[] = [];
  for (const r of sorted) {
    if (r.end <= r.start) continue;
    const last = out[out.length - 1];
    // Overlapping or touching ranges become one mark
    if (last && r.start <= last.end) out[out.length - 1] = { start: last.start, end: Math.max(last.end, r.end) };
    else out.push(r);
  }
  return out;
}

/**
 * Ranges of the tokens of `text` whose folded term is in `terms` (offsets are in the original text). A compound reached only through
 * a near word (a prefix or a typo) is dropped when one of its own parts matched too: typing "leas" marks "Lease" in "Lease.docx", not the
 * whole file name. Terms the user actually typed (`typed`, default all of `terms`) keep their whole compound.
 */
export function highlightRanges(text: string, terms: ReadonlySet<string>, typed: ReadonlySet<string> = terms): TextRange[] {
  // Every token whose folded term was asked for is a candidate range in the original text
  const matched = tokenize(text).filter((token) => terms.has(token.term));
  const ranges: TextRange[] = [];
  for (const token of matched) {
    // A near-word compound that contains a shorter matched token is covered by that token's own range
    const covers = !typed.has(token.term) && matched.some((o) => o !== token && o.start >= token.start && o.end <= token.end && o.end - o.start < token.end - token.start);
    if (covers) continue;
    ranges.push({ start: token.start, end: token.end });
    // A very repetitive passage cannot produce an unbounded number of marks
    if (ranges.length >= MAX_MARKS) break;
  }
  return mergeRanges(ranges);
}

/** Cuts an excerpt of at most `maxChars` that holds as many marks as possible, on word boundaries where it can. */
export function buildSnippet(text: string, ranges: readonly TextRange[], maxChars: number = SNIPPET_CHARS): Snippet {
  const marks = mergeRanges(ranges);
  // Short text: show it whole
  if (text.length <= maxChars) return { text, marks, cutBefore: false, cutAfter: false };
  // 1. Choose the window start: the match start (minus some lead) whose window covers the most marks
  let start = 0;
  let best = -1;
  for (const mark of marks) {
    const from = Math.max(0, mark.start - LEAD_CHARS);
    const covered = marks.filter((m) => m.start >= from && m.end <= from + maxChars).length;
    // The first window with the highest count wins, so the earliest dense match is shown
    if (covered > best) { best = covered; start = from; }
  }
  // 2. Move the edges to word boundaries when a space is close, so words are not cut in half
  let from = start;
  if (from > 0) {
    const space = text.indexOf(" ", from);
    if (space >= 0 && space - from < 12) from = space + 1;
  }
  let to = Math.min(text.length, from + maxChars);
  if (to < text.length) {
    const space = text.lastIndexOf(" ", to);
    if (space > from + maxChars / 2) to = space;
  }
  // 3. Marks are clipped to the window and moved to its own coordinates
  const clipped: TextRange[] = [];
  for (const m of marks) {
    if (m.end <= from || m.start >= to) continue;
    clipped.push({ start: Math.max(m.start, from) - from, end: Math.min(m.end, to) - from });
  }
  return { text: text.slice(from, to), marks: clipped, cutBefore: from > 0, cutAfter: to < text.length };
}
