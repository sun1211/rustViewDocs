// Bidirectional text (UAX #9, reduced) and right-to-left Word paragraphs.
import { describe, expect, it } from "vitest";
import type { WordHandle } from "@viewdocs/core";
import { bidiClass, bidiLevels, needsBidi, reverseRun, visualOrder } from "../src/fonts/bidi.js";
import { openBytes } from "./helpers.js";
import { docxBody } from "./fixtures/ooxml.js";

/** Classes of a string. */
const classes = (s: string) => [...s].map((c) => bidiClass(c.codePointAt(0) ?? 0));
/** A string in visual order at paragraph level `para` (RTL runs reversed, as drawn). */
function visual(s: string, para: 0 | 1): string {
  const chars = [...s], lv = bidiLevels(classes(s), para);
  return visualOrder(lv).map((i) => (lv[i]! % 2 ? reverseRun(chars[i]!) : chars[i]!)).join("");
}

describe("bidi", () => {
  it("[F-WORD-26] classifies characters and resolves levels", () => {
    expect(classes("aא١1 ,%")).toEqual(["L", "R", "AN", "EN", "WS", "CS", "ET"]);
    expect(bidiClass(0x0627)).toBe("AL");
    expect(bidiClass(0x05b0)).toBe("NSM");
    expect(needsBidi("plain text 123")).toBe(false);
    expect(needsBidi("abc שלום")).toBe(true);
    // Hebrew inside English: the Hebrew word is level 1, the spaces between follow the paragraph
    expect(bidiLevels(classes("ab אב cd"), 0)).toEqual([0, 0, 0, 1, 1, 0, 0, 0]);
    // Numbers in a right-to-left paragraph stay left-to-right (level 2) and keep their % sign
    expect(bidiLevels(classes("אב 50%"), 1)).toEqual([1, 1, 1, 2, 2, 2]);
    // Trailing spaces return to the paragraph level
    expect(bidiLevels(classes("אב  "), 0)).toEqual([1, 1, 0, 0]);
  });

  it("[F-WORD-26] orders lines visually and mirrors brackets", () => {
    expect(visual("abc אבג def", 0)).toBe("abc גבא def");
    expect(visual("אבג def", 1)).toBe("def גבא");
    // A number inside right-to-left text reads left to right
    expect(visual("שנה 2024 טובה", 1)).toBe("הבוט 2024 הנש");
    // Brackets resolved right-to-left are mirrored; marks stay after their base letter
    expect(reverseRun("(אב)")).toBe("(בא)");
    expect(reverseRun("אְב")).toBe("באְ");
  });

  it("[F-WORD-26] lays out right-to-left Word paragraphs from the right margin", async () => {
    const body = `<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>שלום עולם</w:t></w:r></w:p><w:p><w:r><w:t>Hello שלום world</w:t></w:r></w:p>`;
    const h = (await openBytes("rtl.docx", docxBody(body))) as WordHandle;
    const runs = h.textRuns(0);
    // The right-to-left paragraph: the first word drawn rightmost, the line ending at the right margin (540 pt)
    const rtl = runs.find((r) => r.text.includes("םלוע"))!;
    expect(rtl.text).toBe("םלוע םולש");
    expect(rtl.rect.x + rtl.rect.w).toBeCloseTo(540, 0);
    // A left-to-right paragraph keeps its order; only the Hebrew word is reversed
    const mixed = runs.find((r) => r.text.startsWith("Hello"))!;
    expect(mixed.text).toBe("Hello םולש world");
    expect(mixed.rect.x).toBeCloseTo(72, 0);
  });
});
