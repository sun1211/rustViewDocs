// VectorCraft documents: artboards as pages of different sizes, real pixels (gradient, shapes, clip, glow, blend mode, text, repeat, envelope,
// blend, image), thumbnails, navigation, search, copy, the artboard outline, paper colours, properties, and the files that need care:
// compressed, the old format name, damaged, too new, and a VectorCraft file saved under another extension.
import { byId, check, clearClipboard, clipboardText, count, cycleMore, dismissIfOpen, expectCount, expectDocument, expectPage, fixtures, goHome, near, openAndWait, openFile, page, pagerValue, press, search, suite, test, textOf } from "../lib/harness.mjs";

/** The text of the pager's "/ N" total. */
const totalPages = async () => (await page().locator(".vd-pager__total").textContent()).trim();

/** Pixels per point of the canvas of page `n` (1-based) when the page is `widthPt` points wide. */
const scaleOf = async (widthPt, n = 1) => (await canvasOf(n).evaluate((c) => c.getBoundingClientRect().width)) / widthPt;

/** The canvas of page `n` (1-based). */
const canvasOf = (n) => page().locator(`[data-testid="page-frame"][data-page="${n - 1}"] [data-testid="page-canvas"]`).first();

/** Colour of the pixel at (x, y) points of page `n`, with `k` CSS pixels per point (the canvas may have more device pixels than CSS pixels). */
const colourAt = (k, x, y, n = 1) => canvasOf(n).evaluate((c, [px, py]) => {
  // CSS position to canvas pixel
  const r = c.width / c.getBoundingClientRect().width;
  return Array.from(c.getContext("2d").getImageData(Math.floor(px * r), Math.floor(py * r), 1, 1).data).slice(0, 3);
}, [x * k, y * k]);

/** Number of pixels inside the box (points) of page 1 for which `test` (a function source over r, g, b) holds. */
const countIn = (k, box, test) => canvasOf(1).evaluate((c, { k, box, test }) => {
  const fn = new Function("r", "g", "b", `return ${test};`);
  // CSS position to canvas pixels, then the region's pixels
  const r = c.width / c.getBoundingClientRect().width;
  const d = c.getContext("2d").getImageData(Math.round(box[0] * k * r), Math.round(box[1] * k * r), Math.max(1, Math.round((box[2] - box[0]) * k * r)), Math.max(1, Math.round((box[3] - box[1]) * k * r))).data;
  // Count the pixels of the region that satisfy the predicate
  let n = 0;
  for (let i = 0; i < d.length; i += 4) if (fn(d[i], d[i + 1], d[i + 2])) n++;
  return n;
}, { k, box, test });

/** Waits until the frame of page `n` (1-based) is mounted and its canvas has been painted. */
const showPage = async (n) => {
  await byId("pager-input").fill(String(n));
  // Perform the next awaited step
  await press("Enter");
  await expectPage(n);
  await page().waitForFunction((i) => { const c = document.querySelector(`[data-testid="page-frame"][data-page="${i}"] [data-testid="page-canvas"]`); return c && c.getContext("2d").getImageData(2, 2, 1, 1).data[3] > 0; }, n - 1, { timeout: 10000 });
};

await suite("Vector", {}, async () => {
  await test("[F-VEC-01] [F-VEC-03] [F-VEC-04] [F-VEC-05] [F-VEC-07] opens a VectorCraft document with one page per artboard, real pixels, the pager and the thumbnails", async () => {
    // 1. Open the poster: three artboards, the first one drawn by the engine (gradient sky, red disc), not just paper
    await openAndWait(fixtures().poster, "Field poster.vectorcraft");
    check((await textOf("file-chip")).includes("View only"), "view only badge beside the name");
    check((await totalPages()) === "/ 3", "three artboards");
    check((await pagerValue()) === "1", "starts on artboard 1");
    check((await textOf("status-left")) === "Page 1 of 3", "status bar");
    check((await textOf("zoom-level")).includes("Fit page"), "fit page is the starting zoom for artboards");
    // 2. Pixels: navy at the top of the sky, yellow at the bottom, a red disc in the middle
    const k = await scaleOf(600);
    check(near(await colourAt(k, 580, 4), [0, 0, 96], 30), `navy sky at the top (${await colourAt(k, 580, 4)})`);
    check(near(await colourAt(k, 580, 796), [255, 204, 0], 30), `yellow at the bottom (${await colourAt(k, 580, 796)})`);
    check(near(await colourAt(k, 300, 400), [255, 0, 0], 20), `red disc (${await colourAt(k, 300, 400)})`);
    // 3. Three thumbnails, the first current
    await byId("thumbnail").first().waitFor();
    check((await count("thumbnail")) === 3, "three thumbnails");
    check((await byId("thumbnail").first().getAttribute("aria-current")) === "true", "artboard 1 is the current thumbnail");
  }, { setup: true });

  await test("[F-VEC-08] [F-VEC-09] [F-VEC-10] [F-VEC-16] clip groups, blend modes, outer glow and text are drawn on the first artboard", async () => {
    // 1. The green panel is clipped to a circle: green at the circle's centre, sky just outside it
    const k = await scaleOf(600);
    check(near(await colourAt(k, 100, 650), [0, 200, 0], 20), `green panel inside the clip (${await colourAt(k, 100, 650)})`);
    const outside = await colourAt(k, 30, 620);
    check(!(outside[1] > 150 && outside[0] < 80), `no green outside the clip (${outside})`);
    // 2. Multiply: yellow and cyan overlap to green; the yellow alone stays yellow
    check(near(await colourAt(k, 200, 110), [0, 255, 0], 25), `multiply overlap is green (${await colourAt(k, 200, 110)})`);
    check(near(await colourAt(k, 60, 60), [255, 255, 0], 20), `yellow alone (${await colourAt(k, 60, 60)})`);
    // 3. The glow tints the sky around the white square: magenta-ish just outside its edge, the square itself white
    check(near(await colourAt(k, 490, 140), [255, 255, 255], 20), "the square is white");
    const glow = await colourAt(k, 536, 140), sky = await colourAt(k, 590, 140);
    check(glow[0] > sky[0] + 20 && glow[2] > sky[2] + 15 && glow[1] < sky[1], `magenta glow beside the square (${glow}, sky ${sky})`);
    // 4. Text: white glyph pixels fill the line "Torque specification" (white is not part of the navy-to-yellow sky there)
    const white = await countIn(k, [40, 250, 330, 290], "r > 235 && g > 235 && b > 235");
    check(white > 150, `white text pixels (${white})`);
  });

  await test("[F-VEC-03] artboards can differ in size: the second is wide and so is its thumbnail", async () => {
    // 1. Go to the landscape artboard and wait for its frame
    await showPage(2);
    check((await textOf("status-left")) === "Page 2 of 3", "status follows");
    // 2. Its frame is wider than tall, the first one taller than wide
    const shape = (n) => page().evaluate((i) => { const b = document.querySelector(`[data-testid="page-frame"][data-page="${i}"]`)?.getBoundingClientRect(); return b ? b.width / b.height : undefined; }, n);
    check((await shape(1)) > 1, "artboard 2 is landscape");
    // 3. The thumbnails keep the shapes: portrait, landscape, square
    const ratios = await byId("thumbnail").evaluateAll((els) => els.map((e) => { const img = e.querySelector(".vd-thumb__img"); return img.clientHeight / img.clientWidth; }));
    check(ratios[0] > 1 && ratios[1] < 1 && Math.abs(ratios[2] - 1) < 0.1, `thumbnail shapes ${ratios.map((r) => r.toFixed(2))}`);
  });

  await test("[F-VEC-11] [F-VEC-12] [F-VEC-13] [F-VEC-14] live blend, radial repeat, envelope warp and an embedded image are drawn on the second artboard", async () => {
    // 1. The artboard background and a radial repeat of six squares around (200, 300): copies above and below the centre
    const k = await scaleOf(800, 2);
    check(near(await colourAt(k, 5, 5, 2), [30, 30, 60], 12), "dark background");
    check(near(await colourAt(k, 200, 180, 2), [255, 128, 0], 25), `repeat copy above the centre (${await colourAt(k, 200, 180, 2)})`);
    check(near(await colourAt(k, 200, 420, 2), [255, 128, 0], 25), `repeat copy below the centre (${await colourAt(k, 200, 420, 2)})`);
    check(near(await colourAt(k, 200, 300, 2), [30, 30, 60], 12), "nothing at the centre");
    // 2. The flag envelope bends the green bar (80 points tall) by a quarter of its height: its left quarter rises, its right quarter drops
    check(near(await colourAt(k, 520, 70, 2), [0, 255, 0], 30), `left part raised (${await colourAt(k, 520, 70, 2)})`);
    check(near(await colourAt(k, 680, 170, 2), [0, 255, 0], 30), `right part lowered (${await colourAt(k, 680, 170, 2)})`);
    check(near(await colourAt(k, 520, 170, 2), [30, 30, 60], 15), "the raised part leaves the bottom empty");
    // 3. The live blend: the third of six steps between red and blue is purple
    check(near(await colourAt(k, 564, 320, 2), [153, 0, 102], 20), `blend step (${await colourAt(k, 564, 320, 2)})`);
    // 4. The image's quadrants show its four pixels
    const quad = [await colourAt(k, 485, 445, 2), await colourAt(k, 535, 445, 2), await colourAt(k, 485, 495, 2), await colourAt(k, 535, 495, 2)];
    check(quad[0][0] > 200 && quad[1][1] > 200 && quad[2][2] > 200 && quad[3].every((v) => v > 200), `image quadrants ${JSON.stringify(quad)}`);
  });

  await test("[F-VEC-19] thumbnails jump to their artboard; the pager, Go to and the keys navigate", async () => {
    // 1. A thumbnail and the pager buttons change the page, and the status line follows
    await byId("thumbnail").nth(2).click();
    // Checks: Go to
    await expectPage(3);
    check((await textOf("status-left")) === "Page 3 of 3", "status follows the thumbnail");
    await byId("pager-previous").click();
    await expectPage(2);
    check((await byId("thumbnail").nth(1).getAttribute("aria-current")) === "true", "the current thumbnail follows");
    // 2. Go to opens a popover and jumps; a number past the end stays put
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("1");
    await press("Enter");
    await expectPage(1);
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("99");
    await press("Enter");
    await page().waitForTimeout(300);
    check((await pagerValue()) === "1", "a number past the end stays put");
    await press("Escape");
  });

  await test("[F-VEC-17] search marks every match across artboards, steps, wraps, and finds a word on a later artboard", async () => {
    // 1. "torque" is three times on the first artboard: three matches, one of them current
    await showPage(1);
    await search("torque");
    const total = Number((await textOf("search-count")).match(/of (\d+)/)[1]);
    check(total === 3, `3 matches (got ${total})`);
    await byId("search-hit-current").first().waitFor();
    check((await count("search-hit-current")) === 1, "exactly one current mark");
    // 2. Enter goes forward, Shift+Enter back and wraps
    await press("Enter");
    await expectCount("^2 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^1 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^3 of");
    // 3. A word that is on artboard 3 only: one match, and the viewer goes there
    await search("Reference");
    await expectCount("^1 of 1$");
    await expectPage(3);
    // 4. Match case narrows; closing the bar clears the marks
    await search("REFERENCE");
    await byId("search-match-case").check();
    await page().waitForFunction(() => document.querySelector('[data-testid="search-count"]').textContent === "No results", undefined, { timeout: 8000 });
    await byId("search-match-case").uncheck();
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    check((await count("search-hit-current")) === 0, "marks cleared");
    await showPage(1);
  });

  await test("[F-VEC-17] selecting text and copying it puts the artboard's text on the clipboard", async () => {
    // 1. Select the text layer's run for the heading through a range
    await clearClipboard();
    // Checks: copying it puts the artboard's text on the clipboard
    await byId("text-layer").first().waitFor({ state: "attached", timeout: 10000 });
    const selected = await page().evaluate(() => {
      const span = [...document.querySelectorAll('[data-testid="text-layer"] span')].find((s) => s.textContent.includes("specification"));
      // Prepare range
      const range = document.createRange();
      range.setStart(span.firstChild, 0);
      range.setEnd(span.firstChild, span.firstChild.length);
      // Prepare selection
      const selection = getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return span.textContent;
    });
    check(selected.includes("Torque specification"), "selected a run");
    // 2. Copy: the host reads the selection and writes it to the system clipboard
    await press("ControlOrMeta+c");
    for (let i = 0; i < 30 && (await clipboardText()) === ""; i++) await page().waitForTimeout(100);
    check((await clipboardText()).includes("Torque specification"), `clipboard: "${(await clipboardText()).slice(0, 60)}"`);
  });

  await test("[F-VEC-18] the outline lists the artboards by name, follows the page and jumps to one", async () => {
    // 1. Open the outline tab: Front, Back and Notes
    await byId("sidebar-tab-outline").click();
    await byId("outline-row").first().waitFor();
    const rows = await byId("outline-row").evaluateAll((els) => els.map((e) => e.textContent.trim()));
    check(JSON.stringify(rows) === JSON.stringify(["Front", "Back", "Notes"]), `outline: ${rows}`);
    // 2. Clicking an artboard goes to its page
    await byId("outline-row").filter({ hasText: "Notes" }).click();
    await expectPage(3);
    await byId("outline-row").filter({ hasText: "Front" }).click();
    await expectPage(1);
    await byId("sidebar-tab-thumbs").click();
  });

  await test("[F-VEC-19] paper colours: dark and sepia on request, white again after", async () => {
    // 1. Artboard 3 is mostly paper (a dashed frame and one word): its corner shows the paper theme
    await showPage(3);
    // Checks: sepia on request
    check((await colourAt(1, 4, 4, 3)).every((v) => v > 245), "white paper");
    await cycleMore("paper", "Dark");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-frame"][data-page="2"] [data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] < 80; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "Sepia");
    await cycleMore("paper", "White");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-frame"][data-page="2"] [data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] > 245; }, undefined, { timeout: 8000 });
    await showPage(1);
  });

  await test("[F-VEC-21] the More menu of a VectorCraft document has layout and paper but no review markup or field codes; properties lists the facts", async () => {
    // 1. The menu offers what applies to fixed pages
    await byId("more-button").click();
    for (const id of ["layout", "paper", "status", "theme", "properties", "shortcuts"]) check((await count(`more-${id}`)) === 1, `More menu has ${id}`);
    for (const id of ["markup", "field-codes", "gridlines", "notes"]) check((await count(`more-${id}`)) === 0, `More menu has no ${id}`);
    await press("Escape");
    // 2. The file chip opens the properties dialog with the document's own facts
    await byId("file-chip").click();
    const text = await textOf("info-modal");
    for (const expected of ["Field poster.vectorcraft", "VECTORCRAFT", "KB", "Pages", "3", "Field poster"]) check(text.includes(expected), `properties contain ${expected}: ${text.slice(0, 200)}`);
    // 3. Escape closes it
    await press("Escape");
    await byId("info-modal").waitFor({ state: "detached" });
  });

  await test("[F-VEC-01] a compressed document and one under the old .drawcraft name open", async () => {
    // 1. Gzip data is unpacked by the engine: the red square and the text are drawn
    await openAndWait(fixtures().vecPacked, "Packed art.vectorcraft");
    check((await totalPages()) === "/ 1", "one artboard");
    const k = await scaleOf(200);
    check(near(await colourAt(k, 40, 40), [255, 0, 0], 20), `red square (${await colourAt(k, 40, 40)})`);
    check((await countIn(k, [30, 90, 170, 130], "r > 235 && g > 235 && b > 235")) > 60, "white text on the square");
    // 2. The old format name still opens
    await openAndWait(fixtures().vecOld, "Old art.drawcraft");
    const k2 = await scaleOf(200);
    check(near(await colourAt(k2, 100, 100), [0, 0, 255], 20), `blue square (${await colourAt(k2, 100, 100)})`);
    await goHome();
  });

  await test("[F-VEC-20] damaged and too-new documents show one clear message, and a VectorCraft file under a .docx name opens by its content", async () => {
    // 1. A truncated document: the same headline and remediation as other damaged files
    await openFile(fixtures().vecBroken);
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-state")).includes("This file can't be opened."), "headline");
    // 2. A file from a newer VectorCraft says it cannot be opened too
    await openFile(fixtures().vecNewer);
    await page().waitForFunction(() => /newer|can't be opened|supported/i.test(document.querySelector('[data-testid="error-state"]')?.textContent ?? ""), undefined, { timeout: 10000 });
    // 3. A VectorCraft file saved as .docx is routed by its content, not its name
    await openAndWait(fixtures().vecAsDocx, "Actually vector.docx");
    check((await count("error-state")) === 0, "a good file clears the error");
    check((await totalPages()) === "/ 1", "one artboard");
    const k = await scaleOf(200);
    check(near(await colourAt(k, 100, 100), [255, 0, 0], 20), "drawn as a vector document");
    await goHome();
  });

  await test("[F-VEC-21] the home screen lists VectorCraft among the formats, and a recent document reopens from it", async () => {
    // 1. The format list names VectorCraft
    check((await textOf("empty-state")).includes("VectorCraft"), "the home screen mentions VectorCraft");
    // 2. The poster is among the recent files and reopens through its token
    await byId("recent-item").filter({ hasText: "Field poster.vectorcraft" }).first().click();
    await expectDocument("Field poster.vectorcraft");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await totalPages()) === "/ 3", "three artboards again");
    await dismissIfOpen();
    await goHome();
  });
});
