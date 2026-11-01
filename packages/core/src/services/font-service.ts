// Font registration and missing-font reporting (architect §4.7, ADR 0012).
// Engine: $DECKCRAFT engine/src/fonts.rs install_embedded_fonts / missing_fonts; $WORDCRAFT fonts substitution.

import type { FontFile } from "../domain/models.js";
import type { DocumentEngine } from "../interfaces/document-engine.js";
import type { FontProvider } from "../interfaces/platform.js";

/** Registers the bundled pack and (where available) system fonts with the engine. */
export class FontService {
  private registered = new Set<string>();

  constructor(private readonly engine: DocumentEngine, private readonly provider?: FontProvider) {}

  /** Registers fonts not registered before (ids make it idempotent). */
  async register(fonts: readonly FontFile[]): Promise<number> {
    // Only ids not registered yet go to the engine
    const fresh = fonts.filter((f) => !this.registered.has(f.id));
    if (fresh.length === 0) return 0;
    await this.engine.registerFonts(fresh);
    for (const f of fresh) this.registered.add(f.id);
    return fresh.length;
  }

  /** Registers the requested system families (desktop). Families the provider lacks are skipped. */
  async registerSystem(families: readonly string[]): Promise<number> {
    // System fonts come from the optional provider, all four styles per family
    const p = this.provider;
    // Web and mobile have no provider: the bundled pack is all there is
    if (!p) return 0;
    const out: FontFile[] = [];
    for (const family of families) {
      for (const style of ["regular", "bold", "italic", "bold-italic"] as const) {
        const bytes = await p.fontBytes(family, style);
        if (bytes) out.push({ id: `system:${family}:${style}`, family, style, bytes });
      }
    }
    return this.register(out);
  }

  /** Number of fonts registered so far. */
  get count(): number { return this.registered.size; }
}
