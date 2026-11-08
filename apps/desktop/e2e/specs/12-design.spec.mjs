// FigCraft documents: screens as pages of different sizes (the top-level frames of every document page), real pixels (gradient, rounded card with a drop
// shadow, ellipses, strokes, a boolean, a background blur, text, an instance), thumbnails, navigation, search, copy, the outline of document pages and screens,
// paper colours, properties, and the files that need care: bare JSON, damaged, too new, and a FigCraft file saved under another extension.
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

/** Number of pixels inside the box (points) of page `n` for which `test` (a function source over r, g, b) holds. */
const countIn = (k, box, test, n = 1) => canvasOf(n).evaluate((c, { k, box, test }) => {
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

await suite("Design", {}, async () => {
  await test("[F-FIG-01] [F-FIG-03] opens a FigCraft document with one page per screen, the pager, the status bar and the thumbnails", async () => {
    // 1. Open the file: three screens (Wide on page "Specs", Home and Detail on page "App"), the first one drawn by the engine
    await openAndWait(fixtures().design, "Trail app.figcraft");
    check((await textOf("file-chip")).includes("View only"), "view only badge beside the name");
    check((await totalPages()) === "/ 3", "three screens");
    check((await pagerValue()) === "1", "starts on screen 1");
    check((await textOf("status-left")) === "Page 1 of 3", "status bar");
    check((await textOf("zoom-level")).includes("Fit page"), "fit page is the starting zoom for screens");
    // 2. The wide screen: its dark fill, with white text in the top left corner
    const k = await scaleOf(800);
    check(near(await colourAt(k, 700, 250), [30, 30, 60], 8), `dark fill (${await colourAt(k, 700, 250)})`);
    check((await countIn(k, [40, 40, 300, 80], "r > 235 && g > 235 && b > 235")) > 100, "white text pixels");
    // 3. Three thumbnails, the first current
    await byId("thumbnail").first().waitFor();
    check((await count("thumbnail")) === 3, "three thumbnails");
    check((await byId("thumbnail").first().getAttribute("aria-current")) === "true", "screen 1 is the current thumbnail");
  }, { setup: true });

  await test("[F-FIG-04] [F-FIG-05] [F-FIG-06] [F-FIG-07] [F-FIG-09] [F-FIG-10] [F-FIG-11] gradient, rounded card with its shadow, donut, inside stroke, boolean, background blur and text are drawn on Home", async () => {
    // 1. Home: navy at the top of the gradient, yellow at the bottom, a red disc, a white rounded card with its corner cut away
    await showPage(2);
    const k = await scaleOf(390, 2);
    check(near(await colourAt(k, 380, 4, 2), [0, 0, 96], 30), `navy at the top (${await colourAt(k, 380, 4, 2)})`);
    check(near(await colourAt(k, 380, 838, 2), [255, 204, 0], 30), `yellow at the bottom (${await colourAt(k, 380, 838, 2)})`);
    check(near(await colourAt(k, 80, 360, 2), [255, 0, 0], 20), `red disc (${await colourAt(k, 80, 360, 2)})`);
    check(near(await colourAt(k, 195, 200, 2), [255, 255, 255], 6), "the card is white");
    const corner = await colourAt(k, 22, 122, 2);
    check(!(corner[0] > 240 && corner[1] > 240 && corner[2] > 240), `the card's rounded corner shows the gradient (${corner})`);
    // 2. The drop shadow darkens the gradient below the card compared with the same height at the far left
    const shadow = await colourAt(k, 195, 288, 2), plain = await colourAt(k, 4, 288, 2);
    check(shadow[0] < plain[0] - 20, `shadow below the card (${shadow} against ${plain})`);
    // 3. The donut has a hole at its centre and green on its ring; the inside stroke is black at the edge and clear in the middle
    check(!near(await colourAt(k, 200, 360, 2), [0, 160, 0], 20), "the donut's centre is empty");
    check(near(await colourAt(k, 200, 318, 2), [0, 160, 0], 20), `donut ring (${await colourAt(k, 200, 318, 2)})`);
    check(near(await colourAt(k, 275, 360, 2), [0, 0, 0], 20), `inside stroke (${await colourAt(k, 275, 360, 2)})`);
    check(!near(await colourAt(k, 320, 360, 2), [0, 0, 0], 40), "the stroke stays at the edge");
    // 4. The subtracted boolean: magenta where only the first square is, the gradient where the second takes it away
    check(near(await colourAt(k, 40, 450, 2), [255, 0, 255], 20), `boolean: first square only (${await colourAt(k, 40, 450, 2)})`);
    check(!near(await colourAt(k, 80, 490, 2), [255, 0, 255], 60), `boolean: the overlap is cut away (${await colourAt(k, 80, 490, 2)})`);
    // 5. The frosted panel blurs the stripe boundary under it, the stripes beside it stay sharp
    const inside = await colourAt(k, 190, 620, 2);
    check(inside[0] < 235 && inside[2] > 40, `blurred boundary under the panel (${inside})`);
    check(near(await colourAt(k, 20, 620, 2), [255, 0, 0], 12), "red stripe outside the panel stays red");
    // 6. White text pixels fill the heading's line
    const white = await countIn(k, [20, 30, 250, 66], "r > 235 && g > 235 && b > 235", 2);
    check(white > 150, `white heading pixels (${white})`);
    await showPage(1);
  });

  await test("[F-FIG-03] screens can differ in size: the first is wide and so is its thumbnail", async () => {
    // 1. The first screen's frame is wider than tall, the second one taller than wide
    const shape = (n) => page().evaluate((i) => { const b = document.querySelector(`[data-testid="page-frame"][data-page="${i}"]`)?.getBoundingClientRect(); return b ? b.width / b.height : undefined; }, n);
    check((await shape(0)) > 1, "screen 1 is wide");
    // 2. The thumbnails keep the shapes: wide, tall, tall
    const ratios = await byId("thumbnail").evaluateAll((els) => els.map((e) => { const img = e.querySelector(".vd-thumb__img"); return img.clientHeight / img.clientWidth; }));
    check(ratios[0] < 1 && ratios[1] > 1 && ratios[2] > 1, `thumbnail shapes ${ratios.map((r) => r.toFixed(2))}`);
  });

  await test("[F-FIG-12] instances draw their stored children and the second screen shows its own colours", async () => {
    // 1. Detail (the third screen) is light grey with a blue instance holding a yellow child
    await showPage(3);
    const k = await scaleOf(390, 3);
    check(near(await colourAt(k, 300, 300, 3), [240, 240, 240], 8), `grey screen (${await colourAt(k, 300, 300, 3)})`);
    check(near(await colourAt(k, 100, 200, 3), [0, 120, 200], 15), `instance fill (${await colourAt(k, 100, 200, 3)})`);
    check(near(await colourAt(k, 50, 140, 3), [255, 255, 0], 15), `the instance's child (${await colourAt(k, 50, 140, 3)})`);
    await showPage(1);
  });

  await test("[F-FIG-15] thumbnails jump to their screen; the pager, Go to and the keys navigate", async () => {
    // 1. A thumbnail and the pager buttons change the page, and the status line follows
    await byId("thumbnail").nth(2).click();
    await expectPage(3);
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

  await test("[F-FIG-13] search marks every match across screens, steps, wraps, and finds a word on a later screen", async () => {
    // 1. "trail" is in two lines of Home and one of Detail: three matches, one current
    await search("trail");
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
    // 3. A word that is on the first screen only: one match, and the viewer goes there
    await showPage(3);
    await search("Reference");
    await expectCount("^1 of 1$");
    await expectPage(1);
    // 4. Match case narrows; closing the bar clears the marks
    await search("REFERENCE");
    await byId("search-match-case").check();
    await page().waitForFunction(() => document.querySelector('[data-testid="search-count"]').textContent === "No results", undefined, { timeout: 8000 });
    await byId("search-match-case").uncheck();
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    check((await count("search-hit-current")) === 0, "marks cleared");
    await showPage(2);
  });

  await test("[F-FIG-13] selecting text and copying it puts the screen's text on the clipboard", async () => {
    // 1. Home (the second screen) has the heading: select the text layer's run for it through a range
    await showPage(2);
    await clearClipboard();
    // Checks: copying it puts the screen's text on the clipboard
    await byId("text-layer").first().waitFor({ state: "attached", timeout: 10000 });
    const selected = await page().evaluate(() => {
      const span = [...document.querySelectorAll('[data-testid="text-layer"] span')].find((s) => s.textContent.includes("Trail guide"));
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
    check(selected.includes("Trail guide"), "selected a run");
    // 2. Copy: the host reads the selection and writes it to the system clipboard
    await press("ControlOrMeta+c");
    for (let i = 0; i < 30 && (await clipboardText()) === ""; i++) await page().waitForTimeout(100);
    check((await clipboardText()).includes("Trail guide"), `clipboard: "${(await clipboardText()).slice(0, 60)}"`);
  });

  await test("[F-FIG-14] the outline lists the document pages with their screens, follows the page and jumps to one", async () => {
    // 1. Open the outline tab: Specs (Wide) and App (Home, Detail)
    await byId("sidebar-tab-outline").click();
    await byId("outline-row").first().waitFor();
    const rows = await byId("outline-row").evaluateAll((els) => els.map((e) => e.textContent.trim()));
    check(JSON.stringify(rows) === JSON.stringify(["Specs", "Wide", "App", "Home", "Detail"]), `outline: ${rows}`);
    // 2. Clicking a screen goes to its page
    await byId("outline-row").filter({ hasText: "Detail" }).click();
    await expectPage(3);
    await byId("outline-row").filter({ hasText: "Home" }).click();
    await expectPage(2);
    await byId("sidebar-tab-thumbs").click();
  });

  await test("[F-FIG-15] paper colours: dark and sepia on request, white again after", async () => {
    // 1. Detail (the third screen) is light grey: its corner shows the paper theme
    await showPage(3);
    // Light paper keeps the document's own light grey
    const corner = await colourAt(1, 4, 4, 3);
    check(corner.every((v) => v > 200), `light paper (${corner})`);
    await cycleMore("paper", "Dark");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-frame"][data-page="2"] [data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] < 120; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "Sepia");
    await cycleMore("paper", "White");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-frame"][data-page="2"] [data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] > 200; }, undefined, { timeout: 8000 });
    await showPage(1);
  });

  await test("[F-FIG-17] the More menu of a FigCraft document has layout and paper but no review markup or field codes; properties lists the facts", async () => {
    // 1. The menu offers what applies to fixed pages
    await byId("more-button").click();
    for (const id of ["layout", "paper", "status", "theme", "properties", "shortcuts"]) check((await count(`more-${id}`)) === 1, `More menu has ${id}`);
    for (const id of ["markup", "field-codes", "gridlines", "notes"]) check((await count(`more-${id}`)) === 0, `More menu has no ${id}`);
    await press("Escape");
    // 2. The file chip opens the properties dialog with the document's own facts
    await byId("file-chip").click();
    const text = await textOf("info-modal");
    for (const expected of ["Trail app.figcraft", "FIGCRAFT", "KB", "Pages", "3", "Trail app"]) check(text.includes(expected), `properties contain ${expected}: ${text.slice(0, 200)}`);
    // 3. Escape closes it
    await press("Escape");
    await byId("info-modal").waitFor({ state: "detached" });
  });

  await test("[F-FIG-01] a bare document.json opens like the archive", async () => {
    // 1. The JSON alone: one screen, a red frame
    await openAndWait(fixtures().designBare, "Bare design.figcraft");
    check((await totalPages()) === "/ 1", "one screen");
    const k = await scaleOf(200);
    check(near(await colourAt(k, 100, 100), [255, 0, 0], 20), `red frame (${await colourAt(k, 100, 100)})`);
    await goHome();
  });

  await test("[F-FIG-16] damaged and too-new documents show one clear message, and a FigCraft file under a .docx name opens by its content", async () => {
    // 1. A zip without document.json: the same headline and remediation as other damaged files
    await openFile(fixtures().designBroken);
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-state")).includes("This file can't be opened."), "headline");
    // 2. A file from a newer FigCraft says it cannot be opened too
    await openFile(fixtures().designNewer);
    await page().waitForFunction(() => /newer|can't be opened|supported/i.test(document.querySelector('[data-testid="error-state"]')?.textContent ?? ""), undefined, { timeout: 10000 });
    // 3. A FigCraft file saved as .docx is routed by its content, not its name
    await openAndWait(fixtures().designAsDocx, "Actually a design.docx");
    check((await count("error-state")) === 0, "a good file clears the error");
    check((await totalPages()) === "/ 1", "one screen");
    const k = await scaleOf(200);
    check(near(await colourAt(k, 100, 100), [255, 0, 0], 20), "drawn as a design document");
    await goHome();
  });

  await test("[F-FIG-17] the home screen lists Figma among the formats, and a recent document reopens from it", async () => {
    // 1. The format list names the design kind: Figma (a short label, so the row of formats stays on one line)
    check((await textOf("empty-state")).includes("Figma"), "the home screen mentions Figma");
    // 2. The app is among the recent files and reopens through its token
    await byId("recent-item").filter({ hasText: "Trail app.figcraft" }).first().click();
    await expectDocument("Trail app.figcraft");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await totalPages()) === "/ 3", "three screens again");
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-FIG-18] [F-FIG-19] [F-FIG-20] [F-FIG-21] opens a Figma .fig: screens, stored outlines, a component override and property, stored text and search", async () => {
    // 1. The file opens like any design: two screens (the frame and the component), view only
    await openAndWait(fixtures().figma, "Wallet screens.fig");
    check((await textOf("file-chip")).includes("View only"), "view only badge beside the name");
    check((await totalPages()) === "/ 2", "two screens");
    // 2. Pixels of the first screen: the red square, the instance whose fill is overridden to blue, the instance whose square a property hides, the stored glyphs
    const k = await scaleOf(300);
    check(near(await colourAt(k, 40, 40), [255, 0, 0], 20), `red square (${await colourAt(k, 40, 40)})`);
    check(near(await colourAt(k, 120, 40), [0, 0, 255], 20), `overridden instance is blue (${await colourAt(k, 120, 40)})`);
    check(near(await colourAt(k, 180, 40), [255, 255, 255], 20), `hidden layer leaves white (${await colourAt(k, 180, 40)})`);
    check((await countIn(k, [20, 100, 140, 130], "r < 60 && g < 60 && b < 60")) > 300, "the word is drawn from the stored glyphs");
    // 3. The component itself is the second screen, drawn with its default (visible) square
    await showPage(2);
    check(near(await colourAt(await scaleOf(40, 2), 20, 20, 2), [0, 255, 0], 20), "the component's own square is green");
    // 4. The stored text is searchable
    await search("hello");
    await expectCount("^1 of 1");
    await dismissIfOpen();
    await goHome();
  });
});
