// Search result navigation (next/previous with wrap-around).

/** Holds the hits of one query and the current position. */
export class SearchSession<H> {
  private cursor = -1;
  constructor(readonly query: string, readonly hits: readonly H[]) {}
  /** The current hit, if one is selected. */
  get current(): H | undefined { return this.cursor >= 0 ? this.hits[this.cursor] : undefined; }
  /** 0-based index of the current hit, -1 before the first `next()`. */
  get position(): number { return this.cursor; }
  /** Puts the cursor just before the first hit that satisfies `isStart`, so `next()` lands on it; nothing changes when none does. */
  seek(isStart: (hit: H) => boolean): void {
    const i = this.hits.findIndex(isStart);
    // The cursor sits one before the wanted hit; before the very first hit that is "nothing selected"
    if (i >= 0) this.cursor = i - 1;
  }
  /** Moves to the next hit, wrapping at the end. */
  next(): H | undefined {
    if (this.hits.length === 0) return undefined;
    this.cursor = (this.cursor + 1) % this.hits.length;
    return this.hits[this.cursor];
  }
  /** Moves to the previous hit, wrapping at the start. */
  previous(): H | undefined {
    if (this.hits.length === 0) return undefined;
    // From "nothing selected" previous() goes to the last hit; otherwise step back with wrap-around
    this.cursor = this.cursor < 0 ? this.hits.length - 1 : (this.cursor - 1 + this.hits.length) % this.hits.length;
    return this.hits[this.cursor];
  }
}
