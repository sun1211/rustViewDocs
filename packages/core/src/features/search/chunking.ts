// Turning what the engine returns into passages: page text runs → lines → chunks, slides → title/body/notes/comments,
// sheet cells → row chunks that remember which cell each piece of text came from. Pure; sizes are capped.
// Reference: gitextension/docs/researchs/hybrid_search.md §4.5 (what is indexed, chunking.ts). "Index the same chunks" (§1.4).

import type { TextRun } from "../../domain/models.js";
import type { ChunkPart } from "../../domain/search.js";

/** Target size of a passage in characters: big enough for a sentence or two, small enough that a snippet explains the hit. */
export const MAX_CHUNK_CHARS = 600;
/** Separator between the cells of a row passage. */
export const CELL_SEPARATOR = " | ";

/** Replaces control characters and runs of whitespace with one space and trims. */
export function cleanText(text: string): string {
  // Control characters (tabs, form feeds, nulls from a damaged file) become spaces before the collapse
  return text.replace(/[\p{Cc}\u00a0\u2028\u2029]+/gu, " ").replace(/\s+/g, " ").trim();
}

/** Joins the text runs of one page into lines: runs on one baseline are one line; a gap wider than a space adds a space. */
export function assemblePageLines(runs: readonly TextRun[]): string[] {
  const lines: string[] = [];
  let line = "";
  let lineCenter = 0;
  let lineHeight = 0;
  let prevRight = 0;
  for (const run of runs) {
    const h = run.rect.h > 0 ? run.rect.h : 10;
    const center = run.rect.y + h / 2;
    // The same line: same vertical centre (within 60 % of the height) and not jumping back to the left (a new column or line)
    const sameLine = line !== "" && run.turn === undefined && Math.abs(center - lineCenter) <= 0.6 * Math.max(h, lineHeight) && run.rect.x >= prevRight - h;
    if (sameLine) {
      // Runs usually carry their own spaces; otherwise a gap above 15 % of the height is a word break
      const gap = run.rect.x - prevRight;
      const joined = /\s$/.test(line) || /^\s/.test(run.text) || gap <= 0.15 * h;
      line += (joined ? "" : " ") + run.text;
    } else {
      // A new line: flush the old one (turned text is always a line of its own)
      const done = cleanText(line);
      if (done !== "") lines.push(done);
      line = run.text;
      lineCenter = center;
      lineHeight = h;
    }
    // The right edge of this run is where the next run of the same line should start
    prevRight = run.rect.x + run.rect.w;
  }
  const last = cleanText(line);
  if (last !== "") lines.push(last);
  return lines;
}

/** Packs lines into passages of at most `maxChars`, breaking between lines and, for a line that is itself too long, at a space. */
export function packText(lines: readonly string[], maxChars: number = MAX_CHUNK_CHARS): string[] {
  const out: string[] = [];
  let current = "";
  for (const raw of lines) {
    const line = cleanText(raw);
    if (line === "") continue;
    // A line longer than a passage is cut first, then its pieces are packed like any other line
    for (const piece of splitLong(line, maxChars)) {
      // Pieces join with a space while they fit; a full passage is emitted and the next one starts
      if (current === "") current = piece;
      else if (current.length + 1 + piece.length <= maxChars) current += ` ${piece}`;
      else { out.push(current); current = piece; }
    }
  }
  if (current !== "") out.push(current);
  return out;
}

/** Cuts a long string into pieces of at most `maxChars`, preferably at a space, never inside a surrogate pair. */
function splitLong(text: string, maxChars: number): string[] {
  if (text.length <= maxChars) return [text];
  const pieces: string[] = [];
  let rest = text;
  while (rest.length > maxChars) {
    // Prefer the last space in the second half of the window, so pieces are not tiny
    let cut = rest.lastIndexOf(" ", maxChars);
    if (cut < maxChars / 2) cut = maxChars;
    // Do not split a surrogate pair: back up one unit if the cut falls between its halves
    const unit = rest.charCodeAt(cut - 1);
    if (unit >= 0xd800 && unit <= 0xdbff) cut -= 1;
    pieces.push(rest.slice(0, cut).trim());
    rest = rest.slice(cut).trim();
  }
  if (rest !== "") pieces.push(rest);
  return pieces.filter((p) => p !== "");
}

/** What the engine knows about one slide, reduced to text. */
export interface SlideContent {
  readonly title: string | undefined;
  /** Body lines from the slide's text runs. */
  readonly lines: readonly string[];
  readonly notes: string | undefined;
  readonly comments: readonly string[];
}

/** A passage of a slide and which part of it came from. */
export interface SlideChunk { readonly text: string; readonly part: ChunkPart }

/** Passages of one slide: title and body together, then the notes, then each comment. */
export function slideChunks(content: SlideContent): SlideChunk[] {
  const out: SlideChunk[] = [];
  // The title leads the body so a title word and a body word can be found in the same passage; most slides also
  // show the title as text, so a first line equal to the title is dropped instead of counted twice
  const title = content.title === undefined ? undefined : cleanText(content.title);
  const first = content.lines[0];
  const lines = first !== undefined && title !== undefined && cleanText(first).toLowerCase() === title.toLowerCase() ? content.lines.slice(1) : content.lines;
  const body = [...(title !== undefined && title !== "" ? [title] : []), ...lines];
  for (const text of packText(body)) out.push({ text, part: "body" });
  // Notes are separate passages: a hit there is labelled so the user knows it is not on the slide itself
  for (const text of packText((content.notes ?? "").split(/\n+/))) out.push({ text, part: "notes" });
  // Each comment is its own passage (author names are not indexed: they are personal data and not content)
  for (const comment of content.comments) for (const text of packText([comment])) out.push({ text, part: "comment" });
  return out;
}

/** One non-empty cell of a row. */
export interface RowCell { readonly col: number; readonly text: string }

/** A row passage: the cells' text and where each cell starts inside it, so a hit can land on the right cell. */
export interface RowChunk {
  readonly text: string;
  /** Column of the first cell in the passage (where a hit with no better information lands). */
  readonly col: number;
  readonly cells: ReadonlyArray<{ readonly col: number; readonly start: number }>;
}

/** Packs one row's cells into passages of at most `maxChars`; a row is one passage unless it is very wide. */
export function rowChunks(cells: readonly RowCell[], maxChars: number = MAX_CHUNK_CHARS): RowChunk[] {
  const out: RowChunk[] = [];
  let text = "";
  let starts: Array<{ col: number; start: number }> = [];
  const flush = (): void => {
    // A passage is emitted with the column of its first cell
    const first = starts[0];
    if (first !== undefined) out.push({ text, col: first.col, cells: starts });
    text = "";
    starts = [];
  };
  // Cells left to right, so offsets ascend
  for (const cell of [...cells].sort((a, b) => a.col - b.col)) {
    // A very long cell is split into several passages of its own
    for (const piece of splitLong(cleanText(cell.text), maxChars)) {
      if (piece === "") continue;
      const withSeparator = text === "" ? piece : `${text}${CELL_SEPARATOR}${piece}`;
      if (text !== "" && withSeparator.length > maxChars) flush();
      const start = text === "" ? 0 : text.length + CELL_SEPARATOR.length;
      text = text === "" ? piece : `${text}${CELL_SEPARATOR}${piece}`;
      starts.push({ col: cell.col, start });
    }
  }
  flush();
  return out;
}

/** The column whose text contains the offset `at` of a row passage (the cell a mark landed in). */
export function cellAtOffset(chunk: RowChunk, at: number): number {
  let col = chunk.col;
  // Cells ascend by start, so the last one starting at or before the offset holds it
  for (const cell of chunk.cells) if (cell.start <= at) col = cell.col;
  return col;
}
