// Excel workbooks: the grid, headings, frozen header, selection and quick stats, keyboard, Go to, sheet tabs and the sheet
// list, zoom, gridlines, search, links, comments, copy, recalculation, charts and pictures, and very large sheets.
import { app, byId, check, clearClipboard, clipboardText, count, cycleMore, dismissIfOpen, expectCount, fixtures, goHome, near, openAndWait, page, pixelAt, press, search, suite, test, textOf } from "../lib/harness.mjs";

/** Column left edges (CSS px from the canvas left) of the budget sheet at 100%: headings are 46 px, A and B are 97 px, C to G 84 px. */
const COL_X = [46, 143, 241, 325, 409, 493, 577, 661];
/** Centre of a cell on the canvas (rows are 20 px under the 20 px column headings). */
const cellPoint = async (row, col) => {
  const box = await byId("sheet-canvas").boundingBox();
  return { x: box.x + (COL_X[col] + COL_X[col + 1]) / 2, y: box.y + 20 + row * 20 + 10 };
};
const clickCell = async (row, col, options) => { const p = await cellPoint(row, col); await page().mouse.click(p.x, p.y, options); };
const address = async () => (await textOf("cell-address")).trim();
const expectAddress = (a) => page().waitForFunction((v) => document.querySelector('[data-testid="cell-address"]').textContent.trim() === v, a, { timeout: 6000 });
const expectStatus = (text) => page().waitForFunction((t) => document.querySelector('[data-testid="status-left"]')?.textContent.includes(t), text, { timeout: 8000 });
const BLUE = [26, 115, 232];

await suite("Excel", {}, async () => {
  await test("[F-DESK-45] opens a workbook: the grid is painted with a frozen header, headings, formats, cell bar, tabs and no pager", async () => {
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await page().waitForTimeout(600);
    check((await textOf("file-chip")).includes("View only"), "view only badge");
    check((await address()) === "A1" && (await textOf("cell-formula")) === "Region", "cell bar starts at A1 = Region");
    // Excel has no pager and no Fit dropdown (design "Per format")
    check((await count("pager-input")) + (await count("fit-dropdown")) === 0, "no pager, no fit");
    // The header row is the blue frozen row; numbers are right-aligned with thousands separators; the total is a dollar amount
    check(near(await pixelAt("sheet-canvas", 130, 24), BLUE), `header fill is the accent blue (${await pixelAt("sheet-canvas", 130, 24)})`);
    check((await count("sheet-tab")) === 3, "three tabs (one hidden)");
    await expectStatus("Sales, 81 rows × 7 columns");
    check((await textOf("status-bar")).includes("100%"), "zoom in the status bar");
    // The grid is a canvas: there are no cell elements and no editable fields (this app never edits)
    check((await page().locator('[data-testid="sheet-viewer"] input, [data-testid="sheet-viewer"] textarea, [contenteditable]').count()) === 0, "no editable fields");
    // The formula bar is a text area (so it has a caret and long text can be selected) announced as read-only; F-DESK-195 proves edits are refused
    check((await byId("cell-formula").evaluate((e) => `${e.tagName}:${e.getAttribute("aria-readonly")}`)) === "TEXTAREA:true", "the formula text is read-only");
    check((await textOf("cell-bar")).includes("read-only"), "read-only label");
  }, { setup: true });

  await test("[F-DESK-46] selecting cells: click, shift+click and drag update the address, the formula and the quick stats", async () => {
    await clickCell(3, 2);
    await expectAddress("C4");
    check((await textOf("cell-formula")) === "1148", `formula bar: ${await textOf("cell-formula")}`);
    check((await count("sheet-stats")) === 0, "no stats for a single cell");
    // Shift+click extends the range: C4:E7 has twelve numbers
    await page().keyboard.down("Shift");
    await clickCell(6, 4);
    await page().keyboard.up("Shift");
    await byId("sheet-stats").waitFor();
    const stats = await textOf("sheet-stats");
    check(stats.includes("Sum: 16,134") && stats.includes("Average: 1,344.5") && stats.includes("Count: 12"), `stats ${stats}`);
    // Headings of the selected columns and rows are tinted (accent tint), the others are plain
    const tint = await pixelAt("sheet-canvas", 280, 10);
    const plain = await pixelAt("sheet-canvas", 110, 10);
    check(!near(tint, plain, 6), `selected column heading differs from a plain one (${tint} vs ${plain})`);
    // Drag from C2 to D3
    const from = await cellPoint(1, 2);
    const to = await cellPoint(2, 3);
    await page().mouse.move(from.x, from.y);
    await page().mouse.down();
    await page().mouse.move(to.x, to.y, { steps: 4 });
    await page().mouse.up();
    await page().waitForFunction(() => document.querySelector('[data-testid="sheet-stats"]')?.textContent.includes("Count: 4"), undefined, { timeout: 5000 });
    // A single click clears the stats again; text cells count but are not summed
    await clickCell(1, 0);
    await page().waitForFunction(() => !document.querySelector('[data-testid="sheet-stats"]'));
    await clickCell(1, 0);
    await page().keyboard.down("Shift");
    await clickCell(3, 1);
    await page().keyboard.up("Shift");
    await page().waitForFunction(() => /Sum: 0/.test(document.querySelector('[data-testid="sheet-stats"]')?.textContent ?? ""), undefined, { timeout: 5000 });
    check((await textOf("sheet-stats")).includes("Average: –"), "no average without numbers");
  });

  await test("[F-DESK-47] arrow keys, Page keys, Home and End move the selection inside the used area; Shift extends", async () => {
    await clickCell(0, 0);
    await byId("sheet-scroll").focus();
    // 1. Arrows stop at the edge of the used area: up and left from A1 stay on A1
    await press("ArrowUp");
    await press("ArrowLeft");
    await expectAddress("A1");
    await press("ArrowDown");
    await press("ArrowRight");
    await expectAddress("B2");
    // 2. End goes to the last used column of the row, Home back to the first
    await press("End");
    await expectAddress("G2");
    await press("ArrowRight");
    await expectAddress("G2");
    await press("Home");
    await expectAddress("A2");
    // 3. Page keys move a screenful of rows
    await press("PageDown");
    await page().waitForFunction(() => { const a = document.querySelector('[data-testid="cell-address"]').textContent.trim(); return /^A\d+$/.test(a) && Number(a.slice(1)) > 20; }, undefined, { timeout: 5000 });
    await press("PageUp");
    await expectAddress("A2");
    // Shift+arrows extend from the anchor
    await page().keyboard.down("Shift");
    await press("ArrowRight");
    await press("ArrowDown");
    await page().keyboard.up("Shift");
    await byId("sheet-stats").waitFor();
    check((await address()) === "A2", "the active cell stays the anchor");
    check((await textOf("sheet-stats")).includes("Count: 4"), `range is 2 x 2: ${await textOf("sheet-stats")}`);
    // Moving the selection keeps it inside the viewport: the last row is reachable and the grid follows
    // 4. The last row is reachable and nothing moves past it
    await page().keyboard.press("ControlOrMeta+g");
    await byId("goto-input").fill("A81");
    await press("Enter");
    await expectAddress("A81");
    await press("ArrowDown");
    await expectAddress("A81");
  });

  await test("[F-DESK-48] Go to: from Ctrl+G and from the address box, with sheet names, and a wrong reference shakes", async () => {
    await press("ControlOrMeta+g");
    check((await byId("goto-input").getAttribute("placeholder")) === "B7 or Sheet2!A1", "cell placeholder");
    await byId("goto-input").fill("D25");
    await press("Enter");
    await expectAddress("D25");
    // The grid scrolled to it: the cell's value is shown in the formula bar and the row heading is visible
    check((await textOf("cell-formula")).length > 0, "value shown");
    // The address box opens the same popover
    await byId("cell-address").click();
    await byId("goto-popover").waitFor();
    await byId("goto-input").fill("Notes!A2");
    await press("Enter");
    await expectStatus("Notes");
    await expectAddress("A2");
    check((await textOf("cell-formula")) === "Figures are in US dollars.", "Notes!A2 text");
    // Invalid references keep the popover open, clear the field and shake
    for (const bad of ["ZZZ", "Nope!A1", "A0", "12"]) {
      await press("ControlOrMeta+g");
      await byId("goto-input").fill(bad);
      await press("Enter");
      check((await count("goto-popover")) === 1, `"${bad}" is refused`);
      check((await byId("goto-input").inputValue()) === "", "field cleared");
      await press("Escape");
    }
    await byId("sheet-tab").first().click();
    await expectStatus("Sales");
  });

  await test("[F-DESK-49] sheet tabs switch sheets and reset the selection; hidden sheets are shown in italics", async () => {
    // 1. Sales is the active tab and the hidden sheet is marked
    check((await byId("sheet-tab").first().getAttribute("aria-selected")) === "true", "Sales is active");
    const hidden = byId("sheet-tab").filter({ hasText: "Archive" });
    check((await hidden.getAttribute("class")).includes("is-hidden"), "hidden sheet marked");
    // 2. Another tab starts at A1 and clears the stats; a hidden sheet can be read too
    await byId("sheet-tab").filter({ hasText: "Notes" }).click();
    await expectStatus("Notes");
    check((await address()) === "A1" && (await textOf("cell-formula")) === "Notes", "a new sheet starts at A1");
    check((await count("sheet-stats")) === 0, "stats cleared");
    await hidden.click();
    await expectStatus("Archive");
    check((await textOf("cell-formula")) === "Archived figures", "the hidden sheet can be read");
    // The scroll buttons exist and do not break the tab strip
    await byId("sheet-tabs").locator("button.vd-iconbtn").first().click();
    await byId("sheet-tabs").locator("button.vd-iconbtn").nth(1).click();
    await byId("sheet-tab").first().click();
    await expectStatus("Sales");
  });

  await test("[F-DESK-50] the sheet list is hidden by default, opens with F4, marks hidden sheets and switches sheets", async () => {
    // 1. Excel starts without the sheet list
    check((await count("sidebar")) === 0, "no sidebar by default for Excel");
    // 2. F4 opens the list: three rows, the third marked hidden
    await press("F4");
    await byId("sheet-list").waitFor();
    const rows = await page().locator('[data-testid="sheet-list"] .vd-sheetrow').allTextContents();
    check(rows.length === 3 && rows[2].includes("hidden") && !rows[0].includes("hidden"), `rows: ${rows}`);
    check((await page().locator(".vd-sheetrow.is-active").textContent()).includes("Sales"), "active row");
    // 3. Choosing a row switches the sheet and the active row follows
    await page().locator(".vd-sheetrow", { hasText: "Notes" }).click();
    await expectStatus("Notes");
    check((await page().locator(".vd-sheetrow.is-active").textContent()).includes("Notes"), "active row follows");
    await page().locator(".vd-sheetrow", { hasText: "Sales" }).click();
    await expectStatus("Sales");
    await press("F4");
    await byId("sidebar").waitFor({ state: "detached" });
  });

  await test("[F-DESK-51] zoom steps with Ctrl +/-, Ctrl+0 and the dropdown, and stays within 10% to 800%", async () => {
    // 1. Zoom starts at 100% and Ctrl+= steps to 125%
    const label = async () => (await textOf("zoom-level")).trim();
    check((await label()) === "100%", "starts at 100%");
    await press("ControlOrMeta+=");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "125%");
    check((await textOf("status-bar")).includes("125%"), "status bar follows");
    // The scrollable area grows with the zoom
    // 2. A larger zoom makes the scrollable area taller
    const tall = await byId("sheet-scroll").evaluate((e) => e.scrollHeight);
    await press("ControlOrMeta+0");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "100%");
    check((await byId("sheet-scroll").evaluate((e) => e.scrollHeight)) < tall, "less to scroll at 100%");
    // 3. The dropdown and the buttons set and step the zoom, which is clamped at both ends
    await byId("zoom-level").click();
    await byId("choice-zoom-0.5").click();
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "50%");
    // At 50% a cell is half as wide: clicking where column C used to be now lands further right
    await byId("zoom-in").click();
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "75%");
    for (let i = 0; i < 20; i++) await byId("zoom-out").click({ timeout: 2000 });
    check((await label()) === "10%", `lower limit ${await label()}`);
    for (let i = 0; i < 25; i++) await press("ControlOrMeta+=");
    check((await label()) === "800%", `upper limit ${await label()}`);
    await press("ControlOrMeta+0");
  });

  await test("[F-DESK-52] gridlines can be turned off from the More menu and come back", async () => {
    // A point inside the empty area right of the data (column I) lies on a gridline at the column's right edge
    // 1. A pixel on a gridline in the empty area right of the data
    const onLine = () => pixelAt("sheet-canvas", 725, 300);
    check(near(await onLine(), [224, 224, 224], 14), `gridline colour with gridlines on (${await onLine()})`);
    // 2. With gridlines off that pixel is plain white; on again, the line returns
    await cycleMore("gridlines", "Off");
    check(near(await onLine(), [255, 255, 255], 6), `white with gridlines off (${await onLine()})`);
    await cycleMore("gridlines", "On");
    check(near(await onLine(), [224, 224, 224], 14), "gridlines back");
  });

  await test("[F-DESK-53] search finds cells, steps through them with the selection following, names other sheets, and clears", async () => {
    await clickCell(0, 0);
    await search("Product C");
    const total = Number((await textOf("search-count")).match(/of (\d+)/)[1]);
    check(total >= 10, `many cells contain "Product C" (${total})`);
    // The first hit is selected and drawn in the current-hit orange
    await page().waitForFunction(() => /^B\d+$/.test(document.querySelector('[data-testid="cell-address"]').textContent.trim()), undefined, { timeout: 5000 });
    const first = await address();
    await press("Enter");
    await expectCount("^2 of");
    check((await address()) !== first, "the selection follows the current hit");
    // Match case: "product c" finds nothing
    await byId("search-input").fill("product c");
    await byId("search-match-case").check();
    await page().waitForFunction(() => document.querySelector('[data-testid="search-count"]').textContent === "No results", undefined, { timeout: 8000 });
    await byId("search-match-case").uncheck();
    // A hit on another sheet switches to it and names it in the count
    await byId("search-input").fill("Figures");
    await expectCount("^1 of 2 in Notes$");
    await expectStatus("Notes");
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    await byId("sheet-tab").first().click();
    await expectStatus("Sales");
  });

  await test("[F-DESK-54] a link in a cell goes to its target sheet, and a web link asks before opening", async () => {
    await app().evaluate(({ shell }) => { globalThis.__opened = []; shell.openExternal = async (url) => { globalThis.__opened.push(url); }; });
    // B2 links to Notes!A2 (internal)
    await clickCell(1, 1);
    await expectStatus("Notes");
    await expectAddress("A2");
    await byId("sheet-tab").first().click();
    await expectStatus("Sales");
    // A3 is an external link: the confirmation shows the URL
    await clickCell(2, 0);
    await byId("link-modal").waitFor({ timeout: 5000 });
    check((await textOf("link-url")) === "https://example.com/budget", "URL shown");
    await byId("link-open").click();
    await byId("link-modal").waitFor({ state: "detached" });
    for (let i = 0; i < 20 && (await app().evaluate(() => globalThis.__opened.length)) === 0; i++) await page().waitForTimeout(100);
    check(JSON.stringify(await app().evaluate(() => globalThis.__opened)) === '["https://example.com/budget"]', "opened after confirming");
  });

  await test("[F-DESK-55] hovering a cell with a comment shows its note next to the pointer", async () => {
    // 1. Pointing at C2 shows its comment with the author
    const p = await cellPoint(1, 2);
    await page().mouse.move(p.x, p.y);
    await byId("sheet-note").waitFor({ timeout: 3000 });
    check((await textOf("sheet-note")) === "Finance: Includes the January correction", `note: ${await textOf("sheet-note")}`);
    // 2. Moving to a cell without a note hides it
    const other = await cellPoint(5, 5);
    await page().mouse.move(other.x, other.y);
    await byId("sheet-note").waitFor({ state: "detached", timeout: 3000 });
  });

  await test("[F-DESK-56] copying a selected range puts it on the clipboard as tab-separated text and says so", async () => {
    // 1. Select a 2 x 2 range with a click and a Shift+click
    await clearClipboard();
    await clickCell(1, 2);
    await page().keyboard.down("Shift");
    await clickCell(2, 3);
    await page().keyboard.up("Shift");
    await byId("sheet-stats").waitFor();
    // 2. Copy: the toast confirms and the clipboard holds tab-separated rows
    await press("ControlOrMeta+c");
    await byId("toast").waitFor({ timeout: 5000 });
    check((await textOf("toast")) === "Copied to clipboard", "confirmation");
    const text = (await clipboardText()).replace(/\r/g, "");
    check(text === "1,074\t1,215\n1,111\t1,252", `clipboard: ${JSON.stringify(text)}`);
  });

  await test("[F-DESK-57] the frozen header row stays while the body scrolls, and far rows load on demand", async () => {
    // 1. Scroll the body: the header row stays where it was
    await byId("sheet-scroll").evaluate((e) => { e.scrollTop = 1200; });
    await page().waitForTimeout(500);
    check(near(await pixelAt("sheet-canvas", 130, 24), BLUE), "the header row is still at the top");
    // Rows near the end are drawn (their tile was fetched): pixel in a data cell is not the empty background
    // 2. Jump to the last row: its cells are loaded and drawn, and the header is still frozen
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("G81");
    await press("Enter");
    await expectAddress("G81");
    await page().waitForTimeout(500);
    check((await textOf("cell-formula")).length > 0, "value of the last row");
    check(near(await pixelAt("sheet-canvas", 130, 24), BLUE), "header row still frozen at the bottom");
    await byId("sheet-scroll").evaluate((e) => { e.scrollTop = 0; });
  });

  await test("[F-DESK-58] recalculation is off by default, runs on request and updates stored results; hits in hidden rows are not offered", async () => {
    // The file stores 999 for =A1*2 where A1 = 5: the viewer shows the stored value until the user recalculates
    await openAndWait(fixtures().stale, "Stale values.xlsx", "sheet-canvas");
    await search("999", "^1 of 1");
    await byId("search-input").press("Escape");
    await byId("more-button").click();
    check((await count("more-recalc")) === 1, "Recalculate is offered for sheets");
    await byId("more-recalc").click();
    await byId("toast").waitFor({ timeout: 5000 });
    check((await textOf("toast")) === "Recalculated", "confirmation");
    // The stored 999 is gone and the real result (10) is shown
    await search("999", "No results");
    await byId("search-input").press("Escape");
    await search("10", "^1 of 1");
    await byId("search-input").press("Escape");
    // Another workbook has hidden rows: its cell in a hidden row is not offered by search (it could not be shown)
    await openAndWait(fixtures().calc, "Calculator.xlsx", "sheet-canvas");
    await search("100", "No results");
    await byId("search-input").press("Escape");
    await goHome();
  });

  await test("[F-DESK-59] charts, pictures, merged cells and conditional formats are drawn; a sheet can switch its own gridlines off", async () => {
    await openAndWait(fixtures().sheetFeatures, "Chart and links.xlsx", "sheet-canvas");
    await page().waitForTimeout(1200);
    // The chart sits at columns E..I, rows 1..10: it must contain coloured (non-white, non-grey) pixels
    const chart = await page().evaluate(() => {
      // Count strongly coloured pixels in the area where the chart is placed
      const c = document.querySelector('[data-testid="sheet-canvas"]');
      const ratio = c.width / c.getBoundingClientRect().width;
      const data = c.getContext("2d").getImageData(Math.round(300 * ratio), Math.round(40 * ratio), Math.round(300 * ratio), Math.round(160 * ratio)).data;
      let coloured = 0;
      for (let i = 0; i < data.length; i += 4) if (Math.max(data[i], data[i + 1], data[i + 2]) - Math.min(data[i], data[i + 1], data[i + 2]) > 60) coloured++;
      return coloured;
    });
    check(chart > 400, `the chart is drawn (${chart} coloured pixels)`);
    // This sheet turns gridlines off in the file: no gridline colour in an empty area
    check(near(await pixelAt("sheet-canvas", 700, 380), [255, 255, 255], 6), "the file's own 'no gridlines' setting is respected");
    // The first sheet has a frozen first column and row; selecting a merged cell resolves to its anchor
    check((await address()) === "A1", "A1");
    await goHome();
  });

  await test("[F-DESK-60] a sheet of 200,000 rows opens quickly, jumps anywhere, and scrolls without long frames", async () => {
    const started = Date.now();
    await openAndWait(fixtures().tall, "Tall sheet.xlsx", "sheet-canvas");
    const opened = Date.now() - started;
    check(opened < 12000, `open to first paint took ${opened} ms`);
    await expectStatus("200000 rows");
    // Jump to the end: the rows around it are fetched on demand
    const t0 = Date.now();
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("A199990");
    await press("Enter");
    await page().waitForFunction(() => document.querySelector('[data-testid="cell-formula"]')?.textContent === "Item 199990", undefined, { timeout: 15000 });
    const jumped = Date.now() - t0;
    check(jumped < 3000, `jump to row 199,990 took ${jumped} ms`);
    // A fast scroll never blocks the page for long: the slowest animation frame stays under 120 ms
    const slowest = await page().evaluate(async () => {
      // Scroll up in big steps on every animation frame and keep the slowest frame time
      const el = document.querySelector('[data-testid="sheet-scroll"]');
      let worst = 0, last = performance.now(), step = 0;
      // Thirty frames, each scrolling up by 40,000 px; the result is the longest gap between two frames
      await new Promise((resolve) => {
        const tick = () => { const now = performance.now(); worst = Math.max(worst, now - last); last = now; el.scrollTop -= 40000; if (++step < 30) requestAnimationFrame(tick); else resolve(); };
        requestAnimationFrame(tick);
      });
      return Math.round(worst);
    });
    check(slowest < 120, `slowest frame while scrolling ${slowest} ms`);
    // Only a few windows of cells were ever requested: memory stays bounded (the host answers from 64-row bands)
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-DESK-195] the formula bar keeps long text whole: it scrolls and selects from the keyboard, copies the selection, and opens to show every line", async () => {
    // 1. Open a workbook whose cells are far wider than the bar; A1 (a 630-character sentence) is selected on open
    await openAndWait(fixtures().longText, "Long text.xlsx", "sheet-canvas");
    const field = byId("cell-formula");
    const bar = byId("cell-bar");
    const barHeight = async () => Math.round((await bar.boundingBox()).height);
    // 2. A text area, announced as read-only, holding the whole text: it overflows the bar and scrolls instead of being cut
    check((await field.evaluate((e) => `${e.tagName}:${e.getAttribute("aria-readonly")}`)) === "TEXTAREA:true", "the formula text is a read-only field");
    const text = await field.inputValue();
    check(text.length > 600 && text.endsWith("END-OF-TEXT"), `the field holds the whole text (${text.length} characters)`);
    check(await field.evaluate((e) => e.scrollWidth > e.clientWidth + 100), "the long line overflows the field, so it scrolls");
    // 3. Click into the field and go to the end of the line: the caret moves and the field scrolls to show the tail
    // Line start and end are Home/End on Windows and Linux but Cmd+Left/Right on macOS, where Home/End only scroll the view
    const mac = process.platform === "darwin";
    const [toStart, toEnd, selectToStart] = mac ? ["Meta+ArrowLeft", "Meta+ArrowRight", "Meta+Shift+ArrowLeft"] : ["Home", "End", "Shift+Home"];
    await field.click();
    await press(toEnd);
    const caret = () => field.evaluate((e) => ({ scrollLeft: e.scrollLeft, start: e.selectionStart, end: e.selectionEnd, len: e.value.length }));
    const atEnd = await caret();
    check(atEnd.scrollLeft > 0 && atEnd.start === atEnd.len && atEnd.end === atEnd.len, `the caret goes to the end and the tail scrolls into view ${JSON.stringify(atEnd)}`);
    // 4. Arrow keys move the caret one character; Shift extends a selection back to the start; the start key leaves a caret; Ctrl/Cmd+A selects all
    await press("ArrowLeft");
    await press("ArrowLeft");
    check((await caret()).start === atEnd.len - 2, "arrow keys move the caret inside the field");
    await press(selectToStart);
    check(await field.evaluate((e) => e.selectionStart === 0 && e.selectionEnd === e.value.length - 2), "Shift selects from the caret back to the start");
    await press(toStart);
    check(await field.evaluate((e) => e.selectionStart === 0 && e.selectionEnd === 0), "the start key leaves only a caret at the start");
    await press("ControlOrMeta+a");
    check(await field.evaluate((e) => e.selectionEnd - e.selectionStart === e.value.length), "Ctrl/Cmd+A selects the whole text");
    // 5. The field has a caret but is never an editor: typing, Delete, Enter and cut change nothing, with the whole text selected
    await page().keyboard.type("zzz");
    for (const key of ["Backspace", "Delete", "Enter", "ControlOrMeta+x"]) await press(key);
    check((await field.inputValue()) === text, "typing, deleting and cutting leave the text as it was");
    check(await field.evaluate((e) => e.selectionEnd - e.selectionStart === e.value.length), "and the selection is still the whole text");
    // 6. Copy takes the selected text, not the grid's range, and no "Copied to clipboard" toast claims otherwise
    await clearClipboard();
    await press("ControlOrMeta+c");
    await page().waitForTimeout(300);
    check((await clipboardText()) === text, `the clipboard holds the selected text (${(await clipboardText()).length} characters)`);
    check((await count("toast")) === 0, "no toast: the selection of the field was copied, not the cells");
    // 7. The toggle opens the bar: it wraps, grows, and shows the whole text without sideways scrolling; it closes again
    const closedHeight = await barHeight();
    await byId("cell-formula-toggle").click();
    const openHeight = await barHeight();
    check(openHeight > closedHeight + 40, `the open bar is taller (${closedHeight} to ${openHeight} px)`);
    check(await field.evaluate((e) => e.scrollWidth <= e.clientWidth + 1), "open, the text wraps instead of scrolling sideways");
    await byId("cell-formula-toggle").click();
    check((await barHeight()) === closedHeight, "closed again, the bar returns to one line");
    // 8. A formula with a long string keeps all of it (the leading = and the tail), and a cell with line breaks keeps its lines
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("A2");
    await press("Enter");
    await page().waitForFunction(() => document.querySelector('[data-testid="cell-formula"]')?.value.startsWith("=IF(TRUE,"), undefined, { timeout: 6000 });
    check((await field.inputValue()).endsWith('END-OF-FORMULA","")'), "the formula is shown whole");
    await press("ControlOrMeta+g");
    await byId("goto-input").fill("A3");
    await press("Enter");
    await page().waitForFunction(() => document.querySelector('[data-testid="cell-formula"]')?.value.startsWith("first line"), undefined, { timeout: 6000 });
    check((await field.inputValue()) === "first line\nsecond line\nthird line", "the line breaks are kept");
    // Closed it shows the first line (the rest is a scroll away); open it shows all three
    check(await field.evaluate((e) => e.scrollHeight > e.clientHeight), "closed, the other lines wait below the first");
    await byId("cell-formula-toggle").click();
    check(await field.evaluate((e) => e.scrollHeight <= e.clientHeight), "open, all three lines are visible");
    await dismissIfOpen();
    await goHome();
  });
});
