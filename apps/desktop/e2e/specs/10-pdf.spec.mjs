// PDF documents: pages of different sizes, thumbnails, navigation, search, copy, zoom and tiles, the bookmark outline, links
// (web, mail, blocked, named destination), paper colours, layouts, properties, and the files that need care: password
// protected, repaired, damaged, and a PDF saved under another extension.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { app, byId, canvasColour, check, clearClipboard, clipboardText, count, cycleMore, dataDir, dismissIfOpen, expectCount, expectDocument, expectPage, fixtures, goHome, near, openAndWait, openFile, page, pagerValue, pixelAt, press, search, suite, test, textOf } from "../lib/harness.mjs";

/** Number of dark pixels in a canvas (a page with text has plenty, a blank page none). */
const inkOf = (selector) => page().evaluate((sel) => {
  const c = document.querySelector(sel);
  const data = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
  // Count the pixels that are dark in every channel: text, not paper
  let dark = 0;
  for (let i = 0; i < data.length; i += 4) if (data[i] < 100 && data[i + 1] < 100 && data[i + 2] < 100) dark++;
  return dark;
}, selector);

/** The text of the pager's "/ N" total. */
const totalPages = async () => (await page().locator(".vd-pager__total").textContent()).trim();

await suite("PDF", {}, async () => {
  await test("[F-PDF-01] [F-PDF-07] opens a PDF with real page pixels, the pager, the status bar and the thumbnails", async () => {
    // 1. Open the manual: the engine rasterises the page, so the canvas holds text and the red square, not just paper
    await openAndWait(fixtures().manual, "Field manual.pdf");
    check((await textOf("file-chip")).includes("View only"), "view only badge beside the name");
    check((await totalPages()) === "/ 5", "five pages");
    check((await pagerValue()) === "1", "starts on page 1");
    check((await textOf("status-left")) === "Page 1 of 5", "status bar");
    check((await textOf("status-bar")).includes("Continuous"), "layout name in the status bar");
    check((await inkOf('[data-testid="page-canvas"]')) > 500, "the page bitmap contains text");
    // 2. Fit width is the starting zoom, as for Word
    check((await textOf("zoom-level")).includes("Fit width"), "fit width");
    // 3. The red square is at x 400-500 and y 560-620 above the bottom edge of a 612 x 792 page: sample its centre
    const k = (await byId("page-canvas").first().evaluate((c) => c.getBoundingClientRect().width)) / 612;
    const red = await pixelAt("page-canvas", 450 * k, (792 - 590) * k);
    check(near(red, [255, 0, 0], 40), `the square is red (${red})`);
    // 4. Paper beside the text is white
    check((await canvasColour("page-canvas")).every((v) => v > 245), "white paper");
    // 5. Five thumbnails, the first one current
    await byId("thumbnail").first().waitFor();
    check((await count("thumbnail")) === 5, "five thumbnails");
    check((await byId("thumbnail").first().getAttribute("aria-current")) === "true", "page 1 is the current thumbnail");
  }, { setup: true });

  await test("[F-PDF-06] pages can differ in size: the landscape page is wide and so is its thumbnail", async () => {
    // 1. Go to the landscape page (the fourth) and wait until its frame is mounted
    await byId("pager-input").fill("4");
    await press("Enter");
    await expectPage(4);
    await page().waitForFunction(() => document.querySelector('[data-testid="page-frame"][data-page="3"]'), undefined, { timeout: 8000 });
    check((await textOf("status-left")) === "Page 4 of 5", "status follows");
    // 2. Its frame is wider than tall; a portrait page is taller than wide
    const shape = (n) => page().evaluate((i) => { const b = document.querySelector(`[data-testid="page-frame"][data-page="${i}"]`)?.getBoundingClientRect(); return b ? b.width / b.height : undefined; }, n);
    const landscape = await shape(3);
    check(landscape > 1, `page 4 is landscape (ratio ${landscape})`);
    const portrait = (await shape(2)) ?? (await shape(4));
    check(portrait < 1, `its neighbours are portrait (ratio ${portrait})`);
    // 3. The thumbnail of page 4 keeps the wide shape, the others are tall
    const ratios = await byId("thumbnail").evaluateAll((els) => els.map((e) => { const img = e.querySelector(".vd-thumb__img"); return img.clientHeight / img.clientWidth; }));
    check(ratios[3] < 1 && ratios[0] > 1 && ratios[4] > 1, `thumbnail shapes ${ratios.map((r) => r.toFixed(2))}`);
    // 4. Back to page 1 through its thumbnail (the pager field still has the focus, so a key would only move its caret)
    await byId("thumbnail").first().click();
    await expectPage(1);
  });

  await test("[F-PDF-19] thumbnails jump to their page; the pager, Go to and the keys navigate", async () => {
    // 1. A thumbnail and the pager buttons change the page, and the status line follows
    await byId("thumbnail").nth(2).click();
    await expectPage(3);
    check((await textOf("status-left")) === "Page 3 of 5", "status follows the thumbnail");
    await byId("pager-next").click();
    await expectPage(4);
    await byId("pager-previous").click();
    await expectPage(3);
    check((await byId("thumbnail").nth(2).getAttribute("aria-current")) === "true", "the current thumbnail follows");
    // 2. A typed number jumps; Go to opens a popover, jumps, and a wrong number does not move
    await byId("pager-input").fill("5");
    await press("Enter");
    await expectPage(5);
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("2");
    await press("Enter");
    await expectPage(2);
    await press("ControlOrMeta+g");
    // A page past the end is refused: the popover shakes and the page stays
    await byId("goto-input").fill("99");
    await press("Enter");
    await page().waitForTimeout(300);
    check((await pagerValue()) === "2", "a page number past the end stays put");
    await press("Escape");
    // 3. Home and End go to the ends of the document
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("End");
    await expectPage(5);
    await press("Home");
    await expectPage(1);
  });

  await test("[F-PDF-17] search marks every match, steps with Enter and Shift+Enter, wraps, and finds a word on a later page", async () => {
    // 1. "torque" is on every page four times: twenty matches, exactly one of them current
    await press("Home");
    await search("torque");
    const total = Number((await textOf("search-count")).match(/of (\d+)/)[1]);
    check(total === 20, `20 matches (got ${total})`);
    await byId("search-hit-current").first().waitFor();
    check((await count("search-hit-current")) === 1, "exactly one current mark");
    check((await count("search-hit")) >= 1, "other marks on the page");
    // 2. Enter goes forward, Shift+Enter back, and the first previous wraps to the last match
    await press("Enter");
    await expectCount("^2 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^1 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^20 of");
    await byId("search-next").click();
    await expectCount("^1 of");
    // 3. A word that is on page 4 only: one match, and the viewer scrolls there
    await search("Reference");
    await expectCount("^1 of 1$");
    await expectPage(4);
    await byId("search-hit-current").first().waitFor({ timeout: 8000 });
    // 4. Closing the bar removes the marks
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    check((await count("search-hit-current")) === 0, "marks cleared");
    await press("Home");
  });

  await test("[F-PDF-17] Match case narrows the results and no results is said in words", async () => {
    // 1. The text is lower case, so Match case finds nothing for an upper-case query
    await search("TORQUE", "^\\d+ of \\d+");
    await byId("search-match-case").check();
    await page().waitForFunction(() => document.querySelector('[data-testid="search-count"]').textContent === "No results", undefined, { timeout: 8000 });
    check((await byId("search-count").getAttribute("class")).includes("is-none"), "danger style for no results");
    check((await count("search-hit")) + (await count("search-hit-current")) === 0, "no marks without results");
    // 2. Without Match case every match is back
    await byId("search-match-case").uncheck();
    await page().waitForFunction(() => /^1 of 20$/.test(document.querySelector('[data-testid="search-count"]').textContent), undefined, { timeout: 8000 });
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
  });

  await test("[F-PDF-17] selecting text and copying it puts the page's text on the clipboard", async () => {
    // 1. Start with an empty clipboard so what arrives is from this copy
    await clearClipboard();
    await byId("text-layer").first().waitFor();
    // 2. Select the first body line in the text layer, the way dragging with the mouse does
    const selected = await page().evaluate(() => {
      // 1. Find the run that holds a body line
      const span = [...document.querySelectorAll('[data-testid="text-layer"] span')].find((s) => s.textContent.includes("torque"));
      // 2. Select its text through a range
      const range = document.createRange();
      range.setStart(span.firstChild, 0);
      range.setEnd(span.firstChild, span.firstChild.length);
      const selection = getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return span.textContent;
    });
    check(selected.includes("Tighten the bolt"), "selected a run");
    // 3. Copy; the host reads the selection and writes it to the system clipboard
    await press("ControlOrMeta+c");
    for (let i = 0; i < 30 && (await clipboardText()) === ""; i++) await page().waitForTimeout(100);
    const copied = await clipboardText();
    check(copied.includes("Tighten the bolt to the torque value"), `clipboard: "${copied.slice(0, 60)}"`);
    // 4. The text layer has runs for the heading, the body lines and the link labels of page 1
    check((await page().locator('[data-testid="text-layer"] span').count()) >= 10, "text layer runs");
  });

  await test("[F-PDF-18] the bookmark outline shows two levels, collapses, follows the page, and jumps through explicit and named destinations", async () => {
    // 1. Open the outline tab: Introduction (with Scope inside), Procedures and Appendix
    await byId("sidebar-tab-outline").click();
    await byId("outline-row").first().waitFor();
    const rows = await byId("outline-row").evaluateAll((els) => els.map((e) => [e.textContent.trim(), [...e.classList].find((c) => c.startsWith("vd-outline__lvl"))]));
    check(JSON.stringify(rows.map((r) => r[0])) === JSON.stringify(["Introduction", "Scope", "Procedures", "Appendix"]), `outline: ${rows.map((r) => r[0])}`);
    check(rows[0][1] === "vd-outline__lvl1" && rows[1][1] === "vd-outline__lvl2", "Scope is indented under Introduction");
    // 2. The chevron of Introduction collapses its subtree and expands it again
    const intro = byId("outline-row").filter({ hasText: "Introduction" });
    check((await intro.getAttribute("aria-expanded")) === "true", "expanded by default");
    await intro.locator("span[role=presentation]").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 3);
    await intro.locator("span[role=presentation]").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 4);
    // 3. An explicit destination (Procedures, page 3) and a named one (Appendix, page 5) go to their pages, and the row follows
    await byId("outline-row").filter({ hasText: "Procedures" }).click();
    await expectPage(3);
    await page().waitForFunction(() => document.querySelector('[data-testid="outline-row"].is-active')?.textContent.trim() === "Procedures", undefined, { timeout: 8000 });
    await byId("outline-row").filter({ hasText: "Appendix" }).click();
    await expectPage(5);
    await page().waitForFunction(() => document.querySelector('[data-testid="outline-row"].is-active')?.textContent.trim() === "Appendix", undefined, { timeout: 8000 });
    // 4. Back to the thumbnails
    await byId("sidebar-tab-thumbs").click();
    await byId("thumbnail").first().waitFor();
    await press("Home");
    await expectPage(1);
  });

  await test("[F-PDF-18] links: web and mail ask first, scripts and files are blocked, a named destination navigates, a script action is no link", async () => {
    // 1. main's shell.openExternal is replaced by a recorder so nothing leaves the test
    await app().evaluate(({ shell }) => { globalThis.__opened = []; shell.openExternal = async (url) => { globalThis.__opened.push(url); }; });
    const opened = () => app().evaluate(() => globalThis.__opened);
    await page().locator('[data-testid="page-link"]').first().waitFor({ timeout: 10000 });
    const link = (label) => page().locator(`[data-testid="page-link"][aria-label="${label}"]`);
    // The document has six link annotations, one with a script action: only five become links
    check((await count("page-link")) === 5, `five links on page 1 (got ${await count("page-link")})`);
    // 2. Web link: the dialog shows the URL; Cancel opens nothing; confirming hands the URL to the OS browser
    await link("https://example.com/manual").click({ force: true });
    await byId("link-modal").waitFor();
    check((await textOf("link-url")) === "https://example.com/manual", "the URL is shown in full");
    await byId("link-cancel").click();
    await byId("link-modal").waitFor({ state: "detached" });
    check((await opened()).length === 0, "declined: nothing opened");
    await link("https://example.com/manual").click({ force: true });
    await byId("link-open").click();
    await byId("link-modal").waitFor({ state: "detached" });
    for (let i = 0; i < 20 && (await opened()).length === 0; i++) await page().waitForTimeout(100);
    check(JSON.stringify(await opened()) === '["https://example.com/manual"]', `opened ${JSON.stringify(await opened())}`);
    // 3. Mail links ask too
    await link("mailto:team@example.com").click({ force: true });
    await page().waitForFunction(() => document.querySelector('[data-testid="link-url"]')?.textContent === "mailto:team@example.com", undefined, { timeout: 5000 });
    await byId("link-cancel").click();
    await byId("link-modal").waitFor({ state: "detached" });
    // 4. Script and local-file links never reach a dialog or the OS: a short message says so
    for (const blocked of ["javascript:alert(1)", "file:///etc/passwd"]) {
      await link(blocked).click({ force: true });
      await byId("toast").waitFor({ timeout: 3000 });
      check((await textOf("toast")).includes("blocked"), `blocked message for ${blocked}`);
      check((await count("link-modal")) === 0, "no dialog for a blocked link");
      await byId("toast").waitFor({ state: "detached", timeout: 9000 });
    }
    check((await opened()).length === 1, "nothing but the confirmed link was opened");
    // 5. The internal link carries a named destination (the appendix, page 5) and goes there without asking
    await link("page").click({ force: true });
    await expectPage(5);
    check((await count("link-modal")) === 0, "internal links do not ask");
    await press("Home");
    await expectPage(1);
  });

  await test("[F-PDF-19] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap", async () => {
    // 1. Zoom in past 600 %
    for (let i = 0; i < 12; i++) await press("ControlOrMeta+=");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) >= 6, undefined, { timeout: 8000 });
    // 2. Tiles for the visible part appear, and only a few dozen
    await byId("page-tile").first().waitFor({ timeout: 20000 });
    const tiles = await count("page-tile");
    check(tiles >= 1 && tiles <= 40, `${tiles} tiles (only the visible part is requested)`);
    // 3. The page box is enormous but its bitmap is bounded
    const side = await page().evaluate(() => Math.max(...[...document.querySelectorAll('[data-testid="page-canvas"]')].map((c) => Math.max(c.width, c.height))));
    check(side < 5000, `base bitmap side ${side}`);
    await press("ControlOrMeta+1");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) < 3, undefined, { timeout: 8000 });
  });

  await test("[F-PDF-19] paper colours: white by default, dark and sepia on request", async () => {
    await press("Home");
    await page().waitForTimeout(300);
    // 1. The default paper is white
    check((await canvasColour("page-canvas")).every((v) => v > 245), "white paper");
    // 2. Dark paper, then sepia paper, then back to white; each repaints the canvas
    await cycleMore("paper", "Dark");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] < 80; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "Sepia");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"]'); const d = c && c.getContext("2d").getImageData(4, 4, 1, 1).data; return d && d[0] > 200 && d[2] < 235 && d[0] - d[2] > 10; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "White");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] > 245; }, undefined, { timeout: 8000 });
  });

  await test("[F-PDF-19] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls", async () => {
    // 1. Read to page 3 so the layout changes have a place to keep
    await byId("pager-input").fill("3");
    await press("Enter");
    await expectPage(3);
    // 2. Single page: one page at a time, the current page kept
    await cycleMore("layout", "Single page");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="page-frame"]').length === 1, undefined, { timeout: 8000 });
    check((await pagerValue()) === "3", "page kept when the layout changes");
    check((await byId("page-frame").getAttribute("data-page")) === "2", "page 3 is shown");
    await byId("pager-next").click();
    await expectPage(4);
    check((await byId("page-frame").getAttribute("data-page")) === "3", "page 4 (landscape) replaced it");
    check((await textOf("status-bar")).includes("Single page"), "status bar");
    // 3. Two pages: neighbours share a row and nothing is cut off at the right
    await cycleMore("layout", "Two pages");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="page-frame"]').length >= 2, undefined, { timeout: 8000 });
    const rows = await page().evaluate(() => [...document.querySelectorAll('[data-testid="page-frame"]')].map((f) => [Number(f.dataset.page), f.style.top, Number.parseFloat(f.style.left)]));
    const byTop = new Map();
    for (const [n, top, left] of rows) byTop.set(top, [...(byTop.get(top) ?? []), [n, left]]);
    check([...byTop.values()].some((r) => r.length === 2 && r[0][1] !== r[1][1]), `some row holds two pages side by side: ${JSON.stringify(rows)}`);
    const sideways = await page().evaluate(() => { const v = document.querySelector('[data-testid="paged-viewport"]'); return v.scrollWidth - v.clientWidth; });
    check(sideways <= 1, `no horizontal scrolling in the two-page layout (${sideways} px too wide)`);
    // 4. Back to continuous: every page has its own row again
    await cycleMore("layout", "Continuous");
    await page().waitForFunction(() => { const tops = [...document.querySelectorAll('[data-testid="page-frame"]')].map((f) => f.style.top); return tops.length >= 2 && new Set(tops).size === tops.length; }, undefined, { timeout: 8000 });
    await press("Home");
    await expectPage(1);
  });

  await test("[F-PDF-21] the More menu of a PDF has layout and paper but no review markup or field codes; properties lists the facts", async () => {
    // 1. The menu offers what applies to fixed pages
    await byId("more-button").click();
    for (const id of ["layout", "paper", "status", "theme", "properties", "shortcuts"]) check((await count(`more-${id}`)) === 1, `More menu has ${id}`);
    for (const id of ["markup", "field-codes", "gridlines", "notes"]) check((await count(`more-${id}`)) === 0, `More menu has no ${id}`);
    await press("Escape");
    // 2. The file chip opens the properties dialog with the PDF's own facts
    await byId("file-chip").click();
    const text = await textOf("info-modal");
    for (const expected of ["Field manual.pdf", "PDF", "KB", "Pages", "5", "Field manual", "Maintenance team"]) check(text.includes(expected), `properties contain ${expected}: ${text.slice(0, 200)}`);
    check(!text.includes("Password protected"), "not protected");
    // 3. Escape closes it
    await press("Escape");
    await byId("info-modal").waitFor({ state: "detached" });
  });

  await test("[F-PDF-05] a protected PDF asks for the password, reports a wrong one in words, and opens with the right one without keeping it", async () => {
    // 1. Opening a protected file asks for the password in the same dialog Word files use
    await goHome();
    await openFile(fixtures().pdfSecret);
    await byId("password-modal").waitFor({ timeout: 10000 });
    // 2. A wrong password: the message has words, the dialog returns for another try with an empty field
    await byId("password-input").fill("nope");
    await press("Enter");
    await byId("password-wrong").waitFor({ timeout: 10000 });
    check((await textOf("password-wrong")).includes("Incorrect password. Try again."), "message text");
    // 3. The right password opens the document and nothing keeps the password
    await byId("password-input").fill("ViewDocs1");
    await byId("password-open").click();
    await expectDocument("Secret.pdf");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await inkOf('[data-testid="page-canvas"]')) > 100, "the decrypted page has text");
    check((await page().evaluate(() => document.documentElement.outerHTML.includes("ViewDocs1"))) === false, "the password is not in the page");
    check(!readFileSync(join(dataDir(), "settings.json"), "utf8").includes("ViewDocs1"), "the password is not in settings.json");
    await dismissIfOpen();
    // 4. Cancelling the dialog opens nothing and shows no error
    await goHome();
    await openFile(fixtures().pdfSecret);
    await byId("password-modal").waitFor({ timeout: 10000 });
    await byId("password-cancel").click();
    await byId("password-modal").waitFor({ state: "detached" });
    await page().waitForTimeout(400);
    check((await count("error-state")) === 0 && (await count("file-chip")) === 0, "cancelled: no error, no document");
  });

  await test("[F-PDF-03] a PDF with a wrong cross-reference table is repaired: it opens, with a notice", async () => {
    // 1. The file's offsets point nowhere; the reader scans for the objects and says so
    await openFile(fixtures().pdfRepaired);
    await expectDocument("Repaired.pdf");
    await byId("warnings-modal").waitFor({ timeout: 10000 });
    check((await textOf("warnings-modal")).includes("repaired for viewing"), `notice: ${await textOf("warnings-modal")}`);
    await dismissIfOpen();
    // 2. The page is drawn all the same
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await inkOf('[data-testid="page-canvas"]')) > 100, "the repaired page has text");
    await goHome();
  });

  await test("[F-PDF-20] a damaged PDF shows one clear message and a good file clears it; a PDF under a .docx name opens by its content", async () => {
    // 1. A header with nothing behind it: the same headline and remediation as other damaged files
    await openFile(fixtures().pdfBroken);
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-state")).includes("This file can't be opened."), "headline");
    check(/can't be opened|damaged/.test(await textOf("error-detail")), `detail: ${await textOf("error-detail")}`);
    // 2. A PDF saved as .docx is routed by its content, not its name
    await openAndWait(fixtures().pdfAsDocx, "Actually a PDF.docx");
    check((await count("error-state")) === 0, "a good file clears the error");
    check((await totalPages()) === "/ 1", "one page");
    check((await inkOf('[data-testid="page-canvas"]')) > 100, "drawn as a PDF page");
    await goHome();
  });

  await test("[F-PDF-21] the home screen lists PDF among the formats, and a recent PDF reopens from it", async () => {
    // 1. PDF is named in the format list
    check((await textOf("empty-state")).includes("PDF"), "the home screen mentions PDF");
    // 2. The manual is among the recent files and reopens through its token
    await byId("recent-item").filter({ hasText: "Field manual.pdf" }).first().click();
    await expectDocument("Field manual.pdf");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await totalPages()) === "/ 5", "five pages again");
    await dismissIfOpen();
    await goHome();
  });
});
