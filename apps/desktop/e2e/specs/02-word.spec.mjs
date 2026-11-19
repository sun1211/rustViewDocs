// Word documents: pages, thumbnails, navigation, search, zoom, tiles, outline, layout modes, review markup, paper,
// links, text selection and copy, properties and the sidebar.
import { app, byId, canvasColour, check, clearClipboard, clipboardText, count, cycleMore, dismissIfOpen, expectCount, expectPage, fixtures, goHome, openAndWait, page, pagerValue, press, search, suite, test, textOf } from "../lib/harness.mjs";

/** Zoom factor of the paged viewer (the `data-zoom` attribute holds it with three decimals). */
const zoom = async () => Number(await byId("paged-viewport").getAttribute("data-zoom"));
/** Waits until the zoom differs from a previous value. */
/** The zoom once it has stopped changing: a fit mode follows a change of the viewport's width a frame or two after the width changed. */
async function settledZoom() {
  // 1. Read it again every 100 ms until two readings agree
  let last = await zoom();
  for (;;) {
    await page().waitForTimeout(100);
    // 2. Two equal readings in a row: it has settled
    const now = await zoom();
    if (now === last) return now;
    last = now;
  }
}
const zoomChanged = (from) => page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) !== z, from, { timeout: 5000 });
/** Number of dark pixels in a canvas (a page with text has plenty, a blank page none). */
const inkOf = (selector) => page().evaluate((sel) => {
  const c = document.querySelector(sel);
  const data = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
  // Count the pixels that are dark in every channel: text, not paper
  let dark = 0;
  for (let i = 0; i < data.length; i += 4) if (data[i] < 100 && data[i + 1] < 100 && data[i + 2] < 100) dark++;
  return dark;
}, selector);

await suite("Word", {}, async () => {
  await test("[F-DESK-20] opens a Word document with real page pixels, the pager, the status bar and the thumbnails", async () => {
    // The engine rasterises the page; the canvas must hold text, not just a white rectangle
    await openAndWait(fixtures().report, "Quarterly report.docx");
    check((await textOf("file-chip")).includes("View only"), "view only badge beside the name");
    check((await page().locator(".vd-pager__total").textContent()).trim() === "/ 8", "eight pages");
    check((await pagerValue()) === "1", "starts on page 1");
    check((await textOf("status-left")) === "Page 1 of 8", "status bar");
    check((await textOf("status-bar")).includes("Continuous"), "layout name in the status bar");
    check((await inkOf('[data-testid="page-canvas"]')) > 500, "the page bitmap contains text");
    // Fit width is the starting zoom (design: Word opens fitted to the window)
    check((await textOf("zoom-level")).includes("Fit width"), "fit width");
    await byId("thumbnail").first().waitFor();
    check((await byId("thumbnail").first().getAttribute("aria-current")) === "true", "page 1 is the current thumbnail");
  }, { setup: true });

  await test("[F-DESK-21] scrolling moves the page box and the current thumbnail, and the visible page is mounted", async () => {
    const viewport = byId("paged-viewport");
    // Scroll to the middle of the document like a wheel would
    await viewport.evaluate((el) => { el.scrollTop = el.scrollHeight * 0.5; });
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="pager-input"]').value) >= 4, undefined, { timeout: 5000 });
    const current = Number(await pagerValue());
    const active = await page().evaluate(() => Number(document.querySelector('[data-testid="thumbnail"][aria-current="true"]').getAttribute("aria-label").replace(/\D/g, "")));
    check(active === current, `current thumbnail ${active} follows the page box ${current}`);
    // The page under the pager has its own bitmap
    await page().waitForFunction((n) => document.querySelector(`[data-testid="page-frame"][data-page="${n - 1}"] canvas`) !== null, current, { timeout: 8000 });
    await viewport.evaluate((el) => { el.scrollTop = 0; });
    await expectPage(1);
  });

  await test("[F-DESK-22] only the pages near the viewport exist as elements, however long the document is", async () => {
    // 1. A document with many pages
    await openAndWait(fixtures().long, "Long report.docx");
    // 2. The pager tells how many pages there are
    const total = Number((await page().locator(".vd-pager__total").textContent()).replace(/\D/g, ""));
    check(total > 60, `a long document (${total} pages)`);
    // Wherever the user is, a handful of page frames and thumbnails are mounted
    for (const fraction of [0, 0.5, 0.99]) {
      await byId("paged-viewport").evaluate((el, f) => { el.scrollTop = (el.scrollHeight - el.clientHeight) * f; }, fraction);
      await page().waitForTimeout(500);
      const frames = await count("page-frame");
      const thumbs = await count("thumbnail");
      check(frames >= 1 && frames <= 9, `${frames} page frames at ${fraction}`);
      check(thumbs <= 24, `${thumbs} thumbnails at ${fraction}`);
    }
    await goHome();
  });

  await test("[F-DESK-23] thumbnails jump to their page and the page box, buttons and keys navigate", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await byId("thumbnail").nth(2).click();
    await expectPage(3);
    // Typed number, next, previous
    await byId("pager-input").fill("6");
    await press("Enter");
    await expectPage(6);
    await byId("pager-next").click();
    await expectPage(7);
    await byId("pager-previous").click();
    await expectPage(6);
    // An invalid number resets the box instead of jumping
    await byId("pager-input").fill("999");
    await press("Enter");
    await expectPage(6);
    await byId("pager-input").fill("abc");
    await press("Enter");
    await expectPage(6);
    // Keys: Home, End, PgDn, PgUp work from the page (focus on the body, not the input)
    await page().locator(".vd-canvas").click({ position: { x: 20, y: 300 } });
    await press("Home");
    await expectPage(1);
    await press("End");
    await expectPage(8);
    await press("PageUp");
    await expectPage(7);
    await press("PageDown");
    await expectPage(8);
    // At the ends the keys stop instead of wrapping
    await press("PageDown");
    await expectPage(8);
  });

  await test("[F-DESK-24] Go to (Ctrl+G) opens a popover, jumps to a page, and shakes on a wrong number", async () => {
    await press("ControlOrMeta+g");
    // 1. Open the popover; it asks for a page number
    await byId("goto-popover").waitFor();
    check((await byId("goto-input").getAttribute("placeholder")) === "Page number", "page placeholder");
    await byId("goto-input").fill("999");
    await press("Enter");
    // Invalid input: the popover stays, the field is cleared and flagged for 150 ms
    check((await count("goto-popover")) === 1, "popover stays open on invalid input");
    check((await byId("goto-input").inputValue()) === "", "field cleared");
    // 2. A valid page closes the popover and goes there
    await byId("goto-input").fill("5");
    await press("Enter");
    await byId("goto-popover").waitFor({ state: "detached" });
    await expectPage(5);
    // Escape closes it without going anywhere
    await press("ControlOrMeta+g");
    await byId("goto-popover").waitFor();
    await press("Escape");
    await byId("goto-popover").waitFor({ state: "detached" });
    await expectPage(5);
  });

  await test("[F-DESK-25] search marks every match, the current one in orange, steps with Enter and Shift+Enter and wraps", async () => {
    // 1. Search for a word that is in every paragraph
    await press("Home");
    await search("lorem");
    const total = Number((await textOf("search-count")).match(/of (\d+)/)[1]);
    check(total === 120, `120 matches in 120 paragraphs (got ${total})`);
    // 2. One mark is the current match, the rest are plain marks
    await byId("search-hit-current").first().waitFor();
    check((await count("search-hit-current")) === 1, "exactly one current mark");
    check((await count("search-hit")) >= 1, "other marks on the page");
    // Enter goes forward, Shift+Enter back, and the first previous wraps to the last match
    await press("Enter");
    await expectCount("^2 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^1 of");
    await byId("search-input").press("Shift+Enter");
    await expectCount("^120 of");
    await byId("search-next").click();
    await expectCount("^1 of");
    // The buttons do the same as the keys
    await byId("search-next").click();
    await expectCount("^2 of");
    await byId("search-previous").click();
    await expectCount("^1 of");
  });

  await test("[F-DESK-26] search scrolls to the page of the current match and marks it there", async () => {
    await search("Paragraph 119 ", "^1 of 1$");
    // The only match is on the last page: the pager follows and the mark is drawn on that page
    await byId("search-hit-current").first().waitFor({ timeout: 10000 });
    check((await pagerValue()) === "8", `page box follows the match (${await pagerValue()})`);
    const onPage = await page().evaluate(() => document.querySelector('[data-testid="search-hit-current"]').closest('[data-testid="page-frame"]').dataset.page);
    check(onPage === "7", `mark is on page 8 (data-page ${onPage})`);
  });

  await test("[F-DESK-27] Match case narrows the results, no results is said in words, and closing clears the marks", async () => {
    // 1. The text is lower case, so Match case finds nothing
    await search("LOREM", "^\\d+ of \\d+");
    await byId("search-match-case").check();
    await page().waitForFunction(() => document.querySelector('[data-testid="search-count"]').textContent === "No results", undefined, { timeout: 8000 });
    check((await byId("search-count").getAttribute("class")).includes("is-none"), "danger style for no results");
    check((await count("search-hit")) + (await count("search-hit-current")) === 0, "no marks without results");
    // 2. Without Match case every match is back
    await byId("search-match-case").uncheck();
    await page().waitForFunction(() => /^1 of 120$/.test(document.querySelector('[data-testid="search-count"]').textContent), undefined, { timeout: 8000 });
    // Closing the bar (Escape) removes the marks and empties the query
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    check((await count("search-hit-current")) === 0, "marks cleared");
    await press("ControlOrMeta+f");
    check((await byId("search-input").inputValue()) === "", "query empty when reopened");
    await press("Escape");
  });

  await test("[F-DESK-28] zoom: buttons, presets, fit modes, shortcuts and Ctrl+wheel; the limits hold", async () => {
    await press("Home");
    const fitWidth = await zoom();
    check(fitWidth > 0.5 && fitWidth < 3, `fit width zoom ${fitWidth}`);
    // Zoom in leaves fit mode and uses the next step; zoom out goes back below it
    await byId("zoom-in").click();
    await zoomChanged(fitWidth);
    const stepped = await zoom();
    check(stepped > fitWidth, `zoom in ${fitWidth} → ${stepped}`);
    check(/^\d+%$/.test((await textOf("zoom-level")).trim()), `label is a percentage (${await textOf("zoom-level")})`);
    await byId("zoom-out").click();
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) < z, stepped);
    // Presets from the dropdown, then keyboard: actual size, fit width, fit page
    await byId("zoom-level").click();
    await byId("choice-zoom-1.5").click();
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) === 1.5);
    check((await textOf("status-bar")).includes("150%"), "status bar shows the zoom");
    await press("ControlOrMeta+0");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) === 1);
    await press("ControlOrMeta+1");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit width"));
    await press("ControlOrMeta+2");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit page"));
    const fitPage = await zoom();
    check(fitPage < fitWidth, `fit page (${fitPage}) is smaller than fit width (${fitWidth}) for a tall page in a wide window`);
    // The Fit dropdown does the same
    await byId("fit-dropdown").click();
    await byId("choice-actual").click();
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) === 1);
    // Ctrl+wheel zooms continuously (what a trackpad pinch sends)
    const before = await zoom();
    await page().mouse.move(640, 400);
    await page().keyboard.down("Control");
    await page().mouse.wheel(0, -240);
    await page().keyboard.up("Control");
    await zoomChanged(before);
    check((await zoom()) > before, "wheel with Ctrl zooms in");
    // The zoom never leaves 10% .. 800%
    for (let i = 0; i < 20; i++) await press("ControlOrMeta+=");
    await page().waitForTimeout(300);
    check((await zoom()) <= 8.0001, `upper limit (${await zoom()})`);
    for (let i = 0; i < 30; i++) await press("ControlOrMeta+-");
    await page().waitForTimeout(300);
    check((await zoom()) >= 0.0999, `lower limit (${await zoom()})`);
    await press("ControlOrMeta+1");
  });

  await test("[F-DESK-29] at very high zoom the visible part of the page is drawn as sharp tiles over the base bitmap", async () => {
    await press("Home");
    for (let i = 0; i < 12; i++) await press("ControlOrMeta+=");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) >= 6, undefined, { timeout: 8000 });
    await byId("page-tile").first().waitFor({ timeout: 15000 });
    const tiles = await count("page-tile");
    // A whole page at this zoom would need hundreds of tiles; the visible part (and a small margin) needs a few dozen at most
    check(tiles >= 1 && tiles <= 40, `${tiles} tiles (only the visible part is requested)`);
    // Scrolling inside the page re-plans the tiles: the page below the first screen gets its own sharp tiles
    const firstTile = await page().evaluate(() => document.querySelector('[data-testid="page-tile"]').style.top);
    await byId("paged-viewport").evaluate((el) => { el.scrollTop += 3000; });
    await page().waitForFunction((t) => [...document.querySelectorAll('[data-testid="page-tile"]')].some((e) => e.style.top !== t), firstTile, { timeout: 10000 });
    // The page box is enormous but its bitmap is bounded: the base canvas never exceeds 4096 px a side
    const side = await page().evaluate(() => Math.max(...[...document.querySelectorAll('[data-testid="page-canvas"]')].map((c) => Math.max(c.width, c.height))));
    check(side < 5000, `base bitmap side ${side} (a whole page at this zoom would be over 6000 px)`);
    await press("ControlOrMeta+1");
  });

  await test("[F-DESK-30] the outline shows three levels, collapses and expands, follows the page, and jumps to a heading", async () => {
    await openAndWait(fixtures().guide, "Style guide.docx");
    await byId("sidebar-tab-outline").click();
    await byId("outline-row").first().waitFor();
    const rows = await byId("outline-row").evaluateAll((els) => els.map((e) => [e.textContent.trim(), [...e.classList].find((c) => c.startsWith("vd-outline__lvl"))]));
    const names = rows.map((r) => r[0]);
    check(JSON.stringify(names) === JSON.stringify(["Introduction", "Purpose", "Scope", "Limits", "Method", "Results", "Summary", "Discussion", "Appendix"]), `outline: ${names}`);
    check(rows.find((r) => r[0] === "Introduction")[1] === "vd-outline__lvl1" && rows.find((r) => r[0] === "Purpose")[1] === "vd-outline__lvl2" && rows.find((r) => r[0] === "Limits")[1] === "vd-outline__lvl3", "indented by level");
    // The chevron of a heading with children collapses its subtree
    const intro = byId("outline-row").filter({ hasText: "Introduction" });
    check((await intro.getAttribute("aria-expanded")) === "true", "expanded by default");
    await intro.locator("span[role=presentation]").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 6);
    check((await intro.getAttribute("aria-expanded")) === "false", "collapsed");
    await intro.locator("span[role=presentation]").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="outline-row"]').length === 9);
    // Clicking a heading goes to its page, and the active row follows the page
    await byId("outline-row").filter({ hasText: "Method" }).click();
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="pager-input"]').value) > 1, undefined, { timeout: 8000 });
    await page().waitForFunction(() => document.querySelector('[data-testid="outline-row"].is-active')?.textContent.trim() === "Method", undefined, { timeout: 8000 });
    await byId("outline-row").filter({ hasText: "Appendix" }).click();
    await page().waitForFunction(() => document.querySelector('[data-testid="outline-row"].is-active')?.textContent.trim() === "Appendix", undefined, { timeout: 8000 });
    check((await pagerValue()) === (await page().locator(".vd-pager__total").textContent()).replace(/\D/g, ""), "the appendix is on the last page");
    // Back to thumbnails: the same tab choice is a toggle
    await byId("sidebar-tab-thumbs").click();
    await byId("thumbnail").first().waitFor();
  });

  await test("[F-DESK-31] pages in a document can differ in size: the landscape section has a wide page and a wide thumbnail", async () => {
    // The appendix section is landscape (15840 x 12240 twips)
    // 1. Go to the last page: the appendix section is landscape
    await press("End");
    await page().waitForFunction(() => document.querySelector('[data-testid="page-frame"][data-page="8"]'), undefined, { timeout: 8000 });
    const last = await page().evaluate(() => {
      // Take the highest-numbered page frame that is mounted and measure it
      const frames = [...document.querySelectorAll('[data-testid="page-frame"]')];
      const frame = frames.sort((a, b) => Number(b.dataset.page) - Number(a.dataset.page))[0];
      const box = frame.getBoundingClientRect();
      return { w: box.width, h: box.height };
    });
    check(last.w > last.h, `last page is landscape (${last.w} x ${last.h})`);
    // 2. The first page of the portrait section is taller than wide
    const first = await page().evaluate(() => { const box = document.querySelector('[data-testid="page-frame"][data-page="0"]')?.getBoundingClientRect(); return box ? { w: box.width, h: box.height } : undefined; });
    if (first) check(first.h > first.w, "first page is portrait");
    // 3. The thumbnail of the last page keeps the wide shape too
    const thumbs = await byId("thumbnail").evaluateAll((els) => els.map((e) => { const img = e.querySelector(".vd-thumb__img"); return [Number(e.getAttribute("aria-label").replace(/\D/g, "")), img.clientHeight / img.clientWidth]; }));
    const lastThumb = thumbs.sort((a, b) => b[0] - a[0])[0];
    check(lastThumb[1] < 1, `last thumbnail is wider than tall (ratio ${lastThumb[1]})`);
  });

  await test("[F-DESK-32] links: web and mail ask first, scripts and files are blocked with a message, internal links navigate", async () => {
    // main's shell.openExternal is replaced by a recorder so nothing leaves the test
    await app().evaluate(({ shell }) => { globalThis.__opened = []; shell.openExternal = async (url) => { globalThis.__opened.push(url); }; });
    const opened = () => app().evaluate(() => globalThis.__opened);
    await press("Home");
    await page().locator('[data-testid="page-link"]').first().waitFor({ timeout: 10000 });
    const link = (label) => page().locator(`[data-testid="page-link"][aria-label="${label}"]`);
    // Web link: the dialog shows the URL; Cancel opens nothing; confirming hands the URL to the OS browser
    await link("https://example.com/guide").click({ force: true });
    await byId("link-modal").waitFor();
    check((await textOf("link-url")) === "https://example.com/guide", "the URL is shown in full");
    await byId("link-cancel").click();
    await byId("link-modal").waitFor({ state: "detached" });
    check((await opened()).length === 0, "declined: nothing opened");
    await link("https://example.com/guide").click({ force: true });
    await byId("link-open").click();
    await byId("link-modal").waitFor({ state: "detached" });
    await page().waitForFunction(() => true);
    for (let i = 0; i < 20 && (await opened()).length === 0; i++) await page().waitForTimeout(100);
    check(JSON.stringify(await opened()) === '["https://example.com/guide"]', `opened ${JSON.stringify(await opened())}`);
    // Mail links ask too
    await link("mailto:team@example.com").click({ force: true });
    await page().waitForFunction(() => document.querySelector('[data-testid="link-url"]')?.textContent === "mailto:team@example.com", undefined, { timeout: 5000 });
    await byId("link-cancel").click();
    await byId("link-modal").waitFor({ state: "detached" });
    // Script and local-file links never reach a dialog or the OS: a short message says so
    for (const blocked of ["javascript:alert(1)", "file:///etc/passwd"]) {
      await link(blocked).click({ force: true });
      await byId("toast").waitFor({ timeout: 3000 });
      check((await textOf("toast")).includes("blocked"), `blocked message for ${blocked}`);
      check((await count("link-modal")) === 0, "no dialog for a blocked link");
      await byId("toast").waitFor({ state: "detached", timeout: 9000 });
    }
    check((await opened()).length === 1, "nothing but the confirmed link was opened");
    // Internal link: goes to the appendix (last page) without asking
    await link("page").waitFor({ timeout: 5000 }).catch(() => undefined);
    await page().locator('[data-testid="page-link"]').last().click({ force: true });
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="pager-input"]').value) > 1, undefined, { timeout: 8000 });
    check((await count("link-modal")) === 0, "internal links do not ask");
  });

  await test("[F-DESK-33] selecting text and copying it puts the document's text on the clipboard", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // 1. Start with an empty clipboard so what arrives is from this copy
    await clearClipboard();
    // Select the words of the first body paragraph in the text layer (what dragging with the mouse does)
    await byId("text-layer").first().waitFor();
    const selected = await page().evaluate(() => {
      // 1. Find the run that holds the first body paragraph
      const spans = [...document.querySelectorAll('[data-testid="text-layer"] span')].filter((s) => s.textContent.includes("Paragraph 0"));
      const span = spans[0];
      // 2. Select its text the way dragging with the mouse would
      const range = document.createRange();
      range.setStart(span.firstChild, 0);
      range.setEnd(span.firstChild, span.firstChild.length);
      const selection = getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return span.textContent;
    });
    check(selected.includes("Paragraph 0"), "selected a run");
    // 2. Copy; the host reads the selection and writes it to the system clipboard
    await press("ControlOrMeta+c");
    for (let i = 0; i < 30 && (await clipboardText()) === ""; i++) await page().waitForTimeout(100);
    const copied = await clipboardText();
    check(copied.includes("Paragraph 0"), `clipboard: "${copied.slice(0, 60)}"`);
    // The text layer exists for accessibility and find: every visible page has one with runs
    check((await page().locator('[data-testid="text-layer"] span').count()) > 5, "text layer runs");
  });

  await test("[F-DESK-34] the review markup and field code switches change what the page shows", async () => {
    await openAndWait(fixtures().features, "Review draft.docx");
    const layerText = () => page().locator('[data-testid="text-layer"]').first().textContent();
    // Markup is shown by default: inserted and removed words are both visible
    await byId("text-layer").first().waitFor();
    check((await layerText()).includes("removed"), "deleted text is shown with markup on");
    await cycleMore("markup", "Off");
    await page().waitForFunction(() => !document.querySelector('[data-testid="text-layer"]')?.textContent.includes("removed"), undefined, { timeout: 8000 });
    check((await layerText()).includes("inserted"), "inserted text stays");
    await cycleMore("markup", "On");
    await page().waitForFunction(() => document.querySelector('[data-testid="text-layer"]')?.textContent.includes("removed"), undefined, { timeout: 8000 });
    // Field codes: the DATE field shows its code instead of its result
    check(!(await layerText()).includes("DATE"), "results are shown by default");
    await cycleMore("field-codes", "On");
    await page().waitForFunction(() => document.querySelector('[data-testid="text-layer"]')?.textContent.includes("DATE"), undefined, { timeout: 8000 });
    await cycleMore("field-codes", "Off");
    await page().waitForFunction(() => !document.querySelector('[data-testid="text-layer"]')?.textContent.includes("DATE"), undefined, { timeout: 8000 });
  });

  await test("[F-DESK-35] paper colours: white by default, dark and sepia on request; pages stay white when the app theme is dark", async () => {
    await page().waitForTimeout(300);
    // 1. The default paper is white
    const white = await canvasColour("page-canvas");
    check(white.every((v) => v > 245), `white paper ${white}`);
    // 2. Dark paper, then sepia paper, then back to white; each repaints the canvas
    await cycleMore("paper", "Dark");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"]'); return c && c.getContext("2d").getImageData(4, 4, 1, 1).data[0] < 80; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "Sepia");
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="page-canvas"]'); const d = c && c.getContext("2d").getImageData(4, 4, 1, 1).data; return d && d[0] > 200 && d[2] < 235 && d[0] - d[2] > 10; }, undefined, { timeout: 8000 });
    await cycleMore("paper", "White");
    // The dark app theme darkens the chrome only: the page keeps its white paper (design "Color")
    // 3. A dark app theme must not darken the page paper
    // (a new install saved Light, so one press reaches Dark and the next goes back to Light: there is no third choice)
    await cycleMore("theme", "Dark");
    check((await page().evaluate(() => document.documentElement.dataset.theme)) === "dark", "dark theme");
    check((await canvasColour("page-canvas")).every((v) => v > 245), "page still white in the dark theme");
    await cycleMore("theme", "Light");
  });

  await test("[F-DESK-36] page layout: single page shows one page at a time, two pages shows spreads, continuous scrolls", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // 1. Read to page 3 so the layout changes have a place to keep
    await byId("pager-input").fill("3");
    await press("Enter");
    await expectPage(3);
    // 2. Single page: one page at a time
    await cycleMore("layout", "Single page");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="page-frame"]').length === 1, undefined, { timeout: 8000 });
    // The current page is kept, and next/previous replace the page
    check((await pagerValue()) === "3", "page kept when the layout changes");
    check((await byId("page-frame").getAttribute("data-page")) === "2", "page 3 is shown");
    await byId("pager-next").click();
    await expectPage(4);
    check((await byId("page-frame").getAttribute("data-page")) === "3", "page 4 replaced it");
    check((await textOf("status-bar")).includes("Single page"), "status bar");
    // 3. Two pages: spreads (page 1 alone, then 2-3, 4-5…): neighbours share a row
    await cycleMore("layout", "Two pages");
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="page-frame"]').length >= 2, undefined, { timeout: 8000 });
    const rows = await page().evaluate(() => [...document.querySelectorAll('[data-testid="page-frame"]')].map((f) => [Number(f.dataset.page), f.style.top, Number.parseFloat(f.style.left)]));
    const byTop = new Map();
    for (const [n, top, left] of rows) byTop.set(top, [...(byTop.get(top) ?? []), [n, left]]);
    check([...byTop.values()].some((r) => r.length === 2 && r[0][1] !== r[1][1]), `some row holds two pages side by side: ${JSON.stringify(rows)}`);
    check((await textOf("status-bar")).includes("Two pages"), "status bar");
    // Fit width fits the whole spread: nothing is cut off at the right and the window does not scroll sideways
    const sideways = await page().evaluate(() => { const v = document.querySelector('[data-testid="paged-viewport"]'); return v.scrollWidth - v.clientWidth; });
    check(sideways <= 1, `no horizontal scrolling in the two-page layout (${sideways} px too wide)`);
    const frames = await page().evaluate(() => [...document.querySelectorAll('[data-testid="page-frame"]')].map((f) => { const r = f.getBoundingClientRect(); return [r.left, r.right]; }));
    const inner = await page().evaluate(() => { const r = document.querySelector('[data-testid="paged-viewport"]').getBoundingClientRect(); return [r.left, r.right]; });
    check(frames.every(([l, r]) => l >= inner[0] - 1 && r <= inner[1] + 1), `every page of the spread is inside the window: ${JSON.stringify(frames)} in ${JSON.stringify(inner)}`);
    // 4. Back to continuous: every page has its own row again
    await cycleMore("layout", "Continuous");
    await page().waitForFunction(() => { const tops = [...document.querySelectorAll('[data-testid="page-frame"]')].map((f) => f.style.top); return tops.length >= 2 && new Set(tops).size === tops.length; }, undefined, { timeout: 8000 });
  });

  await test("[F-DESK-37] the properties dialog shows the document's facts and closes with Escape or Done", async () => {
    // 1. The file chip opens the properties dialog, which lists the facts of the document
    await byId("file-chip").click();
    const text = await textOf("info-modal");
    for (const expected of ["Quarterly report.docx", "DOCX", "KB", "Pages", "8"]) check(text.includes(expected), `properties contain ${expected}: ${text.slice(0, 160)}`);
    check(!text.includes("Password protected"), "not protected");
    // 2. Escape closes it; so does the Done button
    await press("Escape");
    await byId("info-modal").waitFor({ state: "detached" });
    await byId("file-chip").click();
    await byId("info-done").click();
    await byId("info-modal").waitFor({ state: "detached" });
  });

  await test("[F-DESK-38] the sidebar toggles with F4 and the button, and the status bar can be hidden", async () => {
    // 1. The sidebar is open by default on a wide window; F4 and the button toggle it
    check((await count("sidebar")) === 1, "sidebar open by default on a wide window");
    await press("F4");
    await byId("sidebar").waitFor({ state: "detached" });
    check((await byId("sidebar-toggle").getAttribute("aria-pressed")) === "false", "toggle reflects the state");
    await byId("sidebar-toggle").click();
    await byId("sidebar").waitFor();
    // The canvas gets the width back when the sidebar is closed (fit width recomputes)
    // 2. Closing the sidebar gives its width to the canvas, so fit width zooms in (the zoom with the sidebar open is read once it has settled)
    const open = await settledZoom();
    await press("F4");
    await byId("sidebar").waitFor({ state: "detached" });
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) > z, open, { timeout: 5000 });
    await press("F4");
    // 3. The status bar can be hidden and shown again from the More menu
    await cycleMore("status", "Off");
    check((await count("status-bar")) === 0, "status bar hidden");
    await cycleMore("status", "On");
    await byId("status-bar").waitFor();
  });

  await test("[F-DESK-39] arrow keys scroll the focused page list natively", async () => {
    // 1. Focus the page list and note where it is scrolled
    await press("Home");
    await byId("paged-viewport").focus();
    const before = await byId("paged-viewport").evaluate((el) => el.scrollTop);
    // 2. Arrow down is not a viewer shortcut in Word, so the browser scrolls the list
    for (let i = 0; i < 5; i++) await press("ArrowDown");
    await page().waitForTimeout(200);
    check((await byId("paged-viewport").evaluate((el) => el.scrollTop)) > before, "arrow down scrolls");
    await dismissIfOpen();
    await goHome();
  });
});
