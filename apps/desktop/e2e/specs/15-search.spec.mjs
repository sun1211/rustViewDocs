// Search across the whole app (ADR 0025): the command palette (Ctrl/⌘ K), the text search over every open document
// (Ctrl/⌘ Shift+F) with ranked, typo-tolerant hits, choosing a hit (the document opens at it with the find bar on the matched word),
// "did you mean" in the find bar, the outline filter, the recent files filter and the palette's look.
import { byId, check, count, dismissIfOpen, expectCount, expectDocument, fixtures, goHome, openAndWait, page, pagerValue, press, resize, suite, test, textOf, visual } from "../lib/harness.mjs";

/** Starts a scenario from the home screen, whatever an earlier scenario left open. */
const fresh = async () => { await dismissIfOpen(); await goHome(); };

/** Opens the palette with its shortcut and waits for it. */
async function openPalette(shortcut = "ControlOrMeta+k") {
  await page().keyboard.press(shortcut);
  await byId("palette").waitFor({ timeout: 5000 });
}

/** The rows of the palette, as text, in order. */
const rowTexts = async () => (await page().locator('[data-testid="palette-row"]').allTextContents()).map((t) => t.replace(/\s+/g, " ").trim());

/** The place labels of the text hits ("Page 3", "Slide 1, notes", "Notes, A2"). */
const places = async () => (await page().locator('[data-group="content"] [data-testid="palette-detail"]').allTextContents()).map((t) => t.trim());

/** Types a query and waits until at least one text hit is listed for it (the documents are read in the background first). */
async function searchText(query, { min = 1, timeout = 20000 } = {}) {
  await byId("palette-input").fill(query);
  await page().waitForFunction((n) => document.querySelectorAll('[data-group="content"]').length >= n, min, { timeout });
}

/** Waits until a text hit with this place label is listed (the list keeps the previous hits until the new ones arrive, so a count alone is not proof). */
const waitPlace = (label) => page().waitForFunction((l) => [...document.querySelectorAll('[data-testid="palette-detail"]')].some((d) => d.textContent.trim() === l), label, { timeout: 20000 });

/** Waits until an excerpt marks this word (case-insensitive) in some listed hit. */
const waitMarked = (word) => page().waitForFunction((w) => [...document.querySelectorAll('[data-testid="palette-snippet"] mark')].some((m) => m.textContent.toLowerCase() === w), word, { timeout: 20000 });

/** Opens the Word report, the workbook and the deck, in this order: three documents to search across. */
async function openThree() {
  await openAndWait(fixtures().report, "Quarterly report.docx");
  await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
  await openAndWait(fixtures().deck, "Pitch deck.pptx");
}

await suite("Search", {}, async () => {
  await test("[F-DESK-184] Ctrl/⌘ K opens the palette with a short list of commands, narrows it as you type, runs one with Enter and closes with Escape", async () => {
    await fresh();
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await openPalette();
    // 1. The field has the focus and the list starts with commands and the open document
    check(await byId("palette-input").evaluate((el) => el === document.activeElement), "the field has the focus");
    const groups = await page().locator('[data-testid^="palette-group-"]').evaluateAll((els) => els.map((e) => e.dataset.testid));
    check(groups.includes("palette-group-commands") && groups.includes("palette-group-documents"), `groups: ${groups}`);
    // 2. Typing "zoom in" puts that command first; Enter runs it (the zoom leaves "Fit width") and the palette closes
    check((await textOf("zoom-level")).includes("Fit width"), "starts fitted to the width");
    await byId("palette-input").fill("zoom in");
    await page().waitForFunction(() => /zoom in/i.test(document.querySelector('[data-testid="palette-row"]')?.textContent ?? ""), undefined, { timeout: 5000 });
    await press("Enter");
    await byId("palette").waitFor({ state: "detached", timeout: 5000 });
    await page().waitForFunction(() => !/Fit width/.test(document.querySelector('[data-testid="zoom-level"]')?.textContent ?? ""), undefined, { timeout: 5000 });
    // 3. Ctrl/⌘ K again toggles it shut, Escape closes it, and the document behind is untouched
    await openPalette();
    await page().keyboard.press("ControlOrMeta+k");
    await byId("palette").waitFor({ state: "detached", timeout: 5000 });
    await openPalette();
    await press("Escape");
    await byId("palette").waitFor({ state: "detached", timeout: 5000 });
    check((await pagerValue()) === "1", "still on page 1");
    // 4. The arrow keys move the highlight
    await openPalette();
    const first = await page().locator('[role="option"][aria-selected="true"]').getAttribute("data-row");
    await press("ArrowDown");
    const second = await page().locator('[role="option"][aria-selected="true"]').getAttribute("data-row");
    check(first !== second, "ArrowDown moves the highlight");
    await press("Escape");
  }, { setup: true });

  await test("[F-DESK-185] Ctrl/⌘ Shift+F finds text in every open document: pages, slide notes and sheet cells, with excerpts, places and badges, typos included", async () => {
    await fresh();
    await openThree();
    await openPalette("ControlOrMeta+Shift+f");
    check((await byId("palette").getAttribute("data-mode")) === "content", "the content palette");
    // 1. A word in the Word document: hits on its pages, each with a place, an excerpt and the word marked
    await searchText("incididunt");
    const word = await places();
    check(word.length >= 1 && word.every((p) => /^Page \d+$/.test(p)), `word places: ${word}`);
    check((await textOf("palette-snippet")).toLowerCase().includes("incididunt"), "the excerpt shows the word");
    check((await page().locator('[data-testid="palette-snippet"] mark').first().textContent()).toLowerCase() === "incididunt", "the word is marked");
    check((await page().locator('[data-testid="palette-row"]').first().textContent()).includes("Quarterly report.docx"), "the hit names its document");
    // 2. A word in a speaker note and one in a sheet cell
    await byId("palette-input").fill("customer");
    await waitPlace("Slide 1, notes");
    await byId("palette-input").fill("dollars");
    await waitPlace("Notes, A2");
    // 3. A typo is found too and says it was found as a similar word
    await byId("palette-input").fill("incididnt");
    await page().waitForFunction(() => document.querySelector('[data-testid="palette-signals"]')?.textContent === "Similar", undefined, { timeout: 20000 });
    // 4. A filter narrows it; a part that is not understood is shown
    await searchText("incididunt kind:xlsx", { min: 0 });
    await byId("palette-none").waitFor({ timeout: 8000 });
    await byId("palette-input").fill("incididunt kind:nonsense");
    await page().waitForFunction(() => (document.querySelector('[data-testid="palette-status"]')?.textContent ?? "").includes("kind:nonsense"), undefined, { timeout: 8000 });
    await press("Escape");
    // 5. Searching changed nothing: three documents still open
    check((await count("doc-tab")) === 3, "three tabs");
  });

  await test("[F-DESK-186] choosing a hit opens its document at the place with the find bar on the matched word: a note's slide, a sheet's cell, a Word page", async () => {
    await fresh();
    await openThree();
    // 1. A sheet cell: the workbook comes back on its Notes sheet with that cell selected
    await openPalette("ControlOrMeta+Shift+f");
    await byId("palette-input").fill("dollars");
    await waitPlace("Notes, A2");
    await press("Enter");
    await expectDocument("Budget 2026.xlsx");
    await byId("sheet-canvas").waitFor();
    await page().waitForFunction(() => document.querySelector('[data-testid="cell-address"]')?.textContent?.trim() === "A2", undefined, { timeout: 8000 });
    check((await byId("search-input").inputValue()).toLowerCase() === "dollars", "the find bar holds the matched word");
    // A sheet names the sheet of the hit after the count ("1 of 1 in Notes")
    await expectCount("^1 of 1");
    check((await byId("sheet-tab").evaluateAll((els) => els.filter((e) => e.getAttribute("aria-selected") === "true").map((e) => e.textContent.trim())))[0] === "Notes", "the Notes sheet is shown");
    // 2. A speaker note: the deck is shown on that slide
    await openPalette("ControlOrMeta+Shift+f");
    await byId("palette-input").fill("customer");
    await waitPlace("Slide 1, notes");
    await press("Enter");
    await expectDocument("Pitch deck.pptx");
    await page().waitForFunction(() => /Slide 1 of/.test(document.querySelector('[data-testid="status-left"]')?.textContent ?? ""), undefined, { timeout: 8000 });
    // 3. A Word page far from the first: the document shows that page, the find bar is open on the word, and Enter steps on from there
    await openPalette("ControlOrMeta+Shift+f");
    await byId("palette-input").fill("labore");
    await waitMarked("labore");
    const target = (await places()).find((p) => /^Page ([4-9])$/.test(p));
    check(target !== undefined, `a hit on page 4 or later: ${await places()}`);
    const wanted = Number(target.replace(/\D/g, ""));
    const row = page().locator('[data-group="content"]').filter({ hasText: target }).first();
    await row.click();
    await expectDocument("Quarterly report.docx");
    await byId("search-bar").waitFor({ timeout: 8000 });
    check((await byId("search-input").inputValue()).toLowerCase() === "labore", "the find bar holds the matched word");
    await page().waitForFunction((n) => document.querySelector('[data-testid="pager-input"]')?.value === String(n), wanted, { timeout: 8000 });
    await expectCount("^\\d+ of \\d+$");
    // 4. The palette is closed and nothing else changed
    check((await count("palette")) === 0, "the palette closed");
    check((await count("doc-tab")) === 3, "three tabs");
    await press("Escape");
  });

  await test("[F-DESK-187] the find bar offers the document's own words when nothing was found, and clicking one runs the corrected search", async () => {
    // 1. A word of the document with a typo: the find bar finds nothing, then offers the document's own word
    // The document is read in the background first, so the suggestion appears a moment after "No results"
    await fresh();
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await page().keyboard.press("ControlOrMeta+f");
    await byId("search-input").fill("incididnt");
    await expectCount("^No results$");
    await byId("search-suggestion").first().waitFor({ timeout: 15000 });
    check((await textOf("search-suggestions")).includes("Did you mean"), "the suggestion is introduced");
    check((await byId("search-suggestion").first().textContent()) === "incididunt", "the suggestion is the document's own word");
    await byId("search-suggestion").first().click();
    await expectCount("^\\d+ of \\d+$");
    check((await byId("search-input").inputValue()) === "incididunt", "the corrected word is in the field");
    check((await count("search-suggestions")) === 0, "the suggestions go away with the note");
    await press("Escape");
  });

  await test("[F-DESK-188] the outline filter keeps the matching headings and their parents, forgives typos, and says when none match", async () => {
    await fresh();
    await openAndWait(fixtures().guide, "Style guide.docx");
    await byId("sidebar-tab-outline").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length >= 6, undefined, { timeout: 8000 });
    const rows = async () => (await page().locator('[data-testid="outline-row"]').allTextContents()).map((t) => t.trim());
    const all = await rows();
    // 1. A heading and, because it is nested, its parent
    await byId("outline-filter").fill("summary");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 2, undefined, { timeout: 5000 });
    check(JSON.stringify(await rows()) === JSON.stringify(["Results", "Summary"]), `rows: ${await rows()}`);
    // 2. A typo of a heading
    await byId("outline-filter").fill("discusion");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 1, undefined, { timeout: 5000 });
    check((await rows())[0] === "Discussion", `typo row: ${await rows()}`);
    // 3. Clicking a filtered heading still goes to its page
    await byId("outline-row").first().click();
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="pager-input"]').value) > 1, undefined, { timeout: 8000 });
    // 4. No match: a note; clearing the field brings the whole outline back
    await byId("outline-filter").fill("zzzzzz");
    await byId("outline-filter-none").waitFor({ timeout: 5000 });
    await byId("outline-filter").fill("");
    await page().waitForFunction((n) => document.querySelectorAll('[data-testid="outline-row"]').length === n, all.length, { timeout: 5000 });
  });

  await test("[F-DESK-189] the home screen filters the remembered files by name, typos included, once more are remembered than listed", async () => {
    await fresh();
    // Seven distinct files make seven recent entries (the home list shows five)
    const files = [[fixtures().report, "Quarterly report.docx", "page-canvas"], [fixtures().budget, "Budget 2026.xlsx", "sheet-canvas"], [fixtures().deck, "Pitch deck.pptx", "page-canvas"],
      [fixtures().guide, "Style guide.docx", "page-canvas"], [fixtures().features, "Review draft.docx", "page-canvas"], [fixtures().manual, "Field manual.pdf", "page-canvas"], [fixtures().tall, "Tall sheet.xlsx", "sheet-canvas"]];
    for (const [path, name, selector] of files) await openAndWait(path, name, selector);
    await goHome();
    check((await count("recent-item")) === 5, "five recent files are listed");
    await byId("recent-filter").waitFor({ timeout: 5000 });
    // A typo finds a file the list of five hides (the oldest one)
    await byId("recent-filter").fill("quartrly");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="recent-item"]').length === 1, undefined, { timeout: 5000 });
    check((await textOf("recent-item")).startsWith("Quarterly report.docx"), "the hidden file is found");
    await byId("recent-filter").fill("zzzz");
    await byId("recent-filter-none").waitFor({ timeout: 5000 });
    // Choosing a match opens it
    await byId("recent-filter").fill("manual");
    await byId("recent-item").first().click();
    await expectDocument("Field manual.pdf");
    await goHome();
  });

  await test("[F-DESK-190] the palette is a panel near the top with a field and grouped rows, in the light and the dark theme", async () => {
    await fresh();
    // Three documents are open so the palette has tabs to list and text hits from a deck
    await resize(1280, 800);
    await openThree();
    for (const mode of ["light", "dark"]) {
      await page().emulateMedia({ colorScheme: mode });
      await page().waitForFunction((m) => document.documentElement.dataset.theme === m, mode, { timeout: 5000 });
      // 1. Before typing: commands, open documents, recent files
      await openPalette();
      await visual(`palette-default.${mode}`);
      // 2. With text hits: a hit in each kind of document
      await byId("palette-input").fill("customer");
      await waitPlace("Slide 1, notes");
      await page().waitForFunction(() => !document.querySelector('[data-testid="palette-status"]'), undefined, { timeout: 8000 });
      await visual(`palette-hits.${mode}`);
      await press("Escape");
    }
    await page().emulateMedia({ colorScheme: "light" });
    await goHome();
  });

  await test("[F-DESK-191] at phone width the palette fits the window and its rows stay readable", async () => {
    await fresh();
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // 1. A narrow window: the panel is a fixed-width box with a margin, so it must shrink, not overflow
    // 2. It still lists rows (the default commands and the open document)
    await resize(480, 800);
    await openPalette();
    const box = await byId("palette").boundingBox();
    check(box.x >= 0 && box.x + box.width <= 480, `the panel fits the window (${Math.round(box.x)} + ${Math.round(box.width)})`);
    check((await rowTexts()).length > 0, "rows are listed");
    await press("Escape");
    await resize(1280, 800);
  });
});
