import type { FontSpec, TextMeasurer } from "@viewdocs/core";

/**
 * Heuristic metrics for a generic proportional font (close to Calibri/Arial averages).
 * Hosts with a canvas should inject a real measurer; this keeps the engine deterministic and dependency-free.
 */
export class HeuristicMeasurer implements TextMeasurer {
  measure(text: string, font: FontSpec): number {
    let w = 0;
    // Sum per-character advances (in em units)
    for (const ch of text) w += this.charWidth(ch);
    // Monospace families use a fixed 0.6 em advance
    const mono = /mono|courier|consolas/i.test(font.family);
    const base = mono ? text.length * 0.6 : w;
    return base * font.size * (font.bold ? 1.05 : 1);
  }
  private charWidth(ch: string): number {
    const c = ch.codePointAt(0)!;
    // CJK and full-width characters are one em wide
    if (c >= 0x2e80) return 1; // CJK and full-width
    // Rough advance widths for common character classes in a generic proportional font
    if (ch === " ") return 0.28;
    if ("il.,;:'|!".includes(ch)) return 0.25;
    if ("fjtrI()[]-".includes(ch)) return 0.33;
    if ("mwMW@%".includes(ch)) return 0.82;
    if (ch >= "A" && ch <= "Z") return 0.62;
    if (ch >= "0" && ch <= "9") return 0.5;
    return 0.5;
  }
}
