// What the settings sheet's About group is built from (plan MOB-27): the bundled fonts, read from the font pack's own manifest, and the
// version constant that the release script keeps in step with the platform projects.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { fontCredits } from "../src/adapters/font-credits.js";
import { APP_VERSION } from "../src/app-version.js";

describe("about data", () => {
  it("[F-MOB-13] the credits list each bundled family once, with how many styles ship, its licence and what it stands in for", () => {
    // 1. The real manifest: seven families, in the order the pack names them
    const credits = fontCredits();
    expect(credits.map((c) => c.family)).toEqual(["Caladea", "Carlito", "Liberation Mono", "Liberation Sans", "Liberation Serif", "Noto Sans Symbols 2", "Noto Sans Math"]);
    // 2. Four styles for a text family, one for each symbol font, and the styles add up to the files the pack carries
    expect(credits.find((c) => c.family === "Carlito")?.styles).toBe(4);
    expect(credits.find((c) => c.family === "Noto Sans Math")?.styles).toBe(1);
    expect(credits.reduce((sum, c) => sum + c.styles, 0)).toBe(22);
    // 3. Carlito names what it stands in for; a symbol fallback stands in for nothing; every licence is named
    expect(credits.find((c) => c.family === "Carlito")?.substitutes).toContain("Calibri");
    expect(credits.find((c) => c.family === "Noto Sans Math")?.substitutes).toEqual([]);
    expect(credits.every((c) => c.licence.length > 0)).toBe(true);
  });

  it("[F-MOB-13] a later style of a known family adds to its count and keeps the first row's licence and substitutes", () => {
    // Two rows of one family and one of another: grouping must not split or lose them
    // The third row repeats family A with other values, which must be ignored (only the first row of a family names its licence)
    const credits = fontCredits([
      { family: "A", licence: "OFL-1.1", substitutes: ["X"] },
      { family: "B", licence: "MIT" },
      { family: "A", licence: "ignored", substitutes: ["ignored"] },
    ]);
    // A keeps its place (first seen), counts both styles, and B follows with a default empty substitute list
    expect(credits).toEqual([
      { family: "A", styles: 2, licence: "OFL-1.1", substitutes: ["X"] },
      { family: "B", styles: 1, licence: "MIT", substitutes: [] },
    ]);
  });

  it("[F-MOB-14] the version the app shows is the Android versionName, so the sheet never says something the store does not", () => {
    // The release script writes this constant together with the platform versions; this guards a hand edit of any of them
    const gradle = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "../android/app/build.gradle"), "utf8");
    const name = /^\s*versionName\s+"([^"]*)"/m.exec(gradle)?.[1];
    expect(name).toBeDefined();
    expect(APP_VERSION).toBe(name);
  });
});
