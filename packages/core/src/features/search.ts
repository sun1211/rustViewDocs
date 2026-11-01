// Query handling shared by engines and UI.

export const MAX_QUERY = 256;

export function normalizeQuery(q: string): string {
  return q.replace(/\s+/g, " ").trim().slice(0, MAX_QUERY);
}

/** Start offsets of every non-overlapping match. */
export function findInText(text: string, query: string, matchCase = false): number[] {
  // Normalise first so " a  b " and "a b" are the same query
  const q = normalizeQuery(query);
  // An empty query matches nothing (not everything)
  if (!q) return [];
  // Case-insensitive search lowercases both sides once instead of per comparison
  const hay = matchCase ? text : text.toLowerCase();
  const needle = matchCase ? q : q.toLowerCase();
  const out: number[] = [];
  // Collect each non-overlapping match start by jumping past the previous match
  for (let i = hay.indexOf(needle); i >= 0; i = hay.indexOf(needle, i + needle.length)) out.push(i);
  return out;
}

export class SearchSession<H> {
  private cursor = -1;
  constructor(readonly query: string, readonly hits: readonly H[]) {}
  get current(): H | undefined { return this.cursor >= 0 ? this.hits[this.cursor] : undefined; }
  get position(): number { return this.cursor; }
  next(): H | undefined {
    if (this.hits.length === 0) return undefined;
    this.cursor = (this.cursor + 1) % this.hits.length;
    return this.hits[this.cursor];
  }
  prev(): H | undefined {
    if (this.hits.length === 0) return undefined;
    this.cursor = (this.cursor - 1 + this.hits.length) % this.hits.length;
    return this.hits[this.cursor];
  }
}
