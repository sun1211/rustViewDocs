// Document tabs (design "DocumentTabs"): one tab per open file in a 36 px strip above the top bar, the "+" that opens the picker, switching by click, arrows and
// Ctrl/⌘ Tab, closing by ×, middle click, Ctrl/⌘ W (the tab that slides into its place takes over), the spinner and changed-on-disk dot, and the strip at phone width.
import { copyFileSync } from "node:fs";
import { join } from "node:path";
import { app, byId, check, count, dismissIfOpen, expectDocument, fixtures, goHome, openAndWait, page, press, resize, suite, test, textOf } from "../lib/harness.mjs";

/** The names on the tabs, in order. */
const tabNames = async () => (await page().locator('[data-testid="doc-tab"] .vd-doctab__name').allTextContents()).map((n) => n.trim());

/** The name on the active tab. */
const activeName = async () => ((await page().locator('[data-testid="doc-tab"][data-active="true"] .vd-doctab__name').textContent()) ?? "").trim();

/** Scripts the file picker: the next picker answer is this path ("" = cancelled). */
const setPick = (path) => app().evaluate((_electron, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, path);

/** Waits until the top bar names this document. */
const shows = (name) => expectDocument(name);

/** Waits until the active tab carries this name (the selection comes back from the host asynchronously). */
const expectActive = (name) => page().waitForFunction((n) => document.querySelector('[data-testid="doc-tab"][data-active="true"] .vd-doctab__name')?.textContent?.trim() === n, name, { timeout: 8000 });

/** Starts a scenario from the home screen, whatever an earlier scenario left open. */
const fresh = async () => { await dismissIfOpen(); await goHome(); };

/** Opens the three documents most scenarios need: a Word file, a workbook and a deck, in this order. */
async function openThree() {
  await openAndWait(fixtures().report, "Quarterly report.docx");
  await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
  await openAndWait(fixtures().deck, "Pitch deck.pptx");
}

await suite("Document tabs", {}, async () => {
  await test("[F-DESK-170] each open file is a tab in a 48 px strip above the top bar: format icon, name, the active one marked, the full name as tooltip", async () => {
    await fresh();
    // 1. The home screen has no strip: there is nothing to switch between
    check((await count("tab-strip")) === 0, "no tab strip on the home screen");
    // 2. Three files, three tabs in the order they were opened, the newest one active
    await openThree();
    check(JSON.stringify(await tabNames()) === JSON.stringify(["Quarterly report.docx", "Budget 2026.xlsx", "Pitch deck.pptx"]), `tabs: ${await tabNames()}`);
    check((await activeName()) === "Pitch deck.pptx", `active tab: ${await activeName()}`);
    // 3. The strip is 48 px high (an 8 px gap, then 40 px pills) and sits directly above the top bar's 8 px margin
    const strip = await byId("tab-strip").boundingBox();
    const top = await page().locator(".vd-topbar").boundingBox();
    check(Math.round(strip.height) === 48, `strip height ${strip.height}`);
    check(Math.abs(strip.y + strip.height + 8 - top.y) <= 1, "the strip is directly above the top bar (its 8 px margin between)");
    // 4. Each tab shows its format icon; exactly one is selected; the tooltip is the full name
    check((await page().locator('[data-testid="doc-tab"] .vd-icon').count()) >= 3, "an icon on every tab");
    const selected = await page().locator('[data-testid="doc-tab-select"]').evaluateAll((els) => els.map((e) => e.getAttribute("aria-selected")));
    check(JSON.stringify(selected) === JSON.stringify(["false", "false", "true"]), `aria-selected: ${selected}`);
    check((await byId("doc-tab-select").first().getAttribute("title")) === "Quarterly report.docx", "the tooltip is the full file name");
    // 5. The active tab wears the brand gradient (the design's one exception to the accent-tint rule); the others are plain panel pills
    check((await page().locator(".vd-doctab.is-active").count()) === 1, "one active tab");
    const gradient = await page().locator(".vd-doctab.is-active").evaluate((e) => getComputedStyle(e).backgroundImage);
    check(gradient.startsWith("linear-gradient"), `the active tab is drawn with the brand gradient (${gradient.slice(0, 40)})`);
    check((await page().locator(".vd-doctab:not(.is-active)").first().evaluate((e) => getComputedStyle(e).backgroundImage)) === "none", "an inactive tab has no gradient");
    await goHome();
    check((await count("tab-strip")) === 0, "the strip goes away with the last document");
  });

  await test("[F-DESK-171] a click, the arrow keys in the strip and Ctrl/⌘ Tab switch documents; stepping wraps around both ends", async () => {
    await fresh();
    // 1. Click the first tab: the Word document comes back with its pager
    await openThree();
    await byId("doc-tab-select").first().click();
    await shows("Quarterly report.docx");
    check((await count("pager-input")) === 1, "back in the Word screen");
    // 2. Ctrl/⌘ Tab goes forward through the tabs and wraps from the last to the first
    await press("ControlOrMeta+Tab");
    await shows("Budget 2026.xlsx");
    await press("ControlOrMeta+Tab");
    await shows("Pitch deck.pptx");
    await press("ControlOrMeta+Tab");
    await shows("Quarterly report.docx");
    // 3. Shift reverses it and wraps from the first to the last
    await press("ControlOrMeta+Shift+Tab");
    await shows("Pitch deck.pptx");
    // 4. In the strip the arrows move the selection and focus, Home and End jump to the ends
    await page().locator('[data-testid="doc-tab-select"][aria-selected="true"]').focus();
    await press("ArrowLeft");
    await expectActive("Budget 2026.xlsx");
    await press("Home");
    await expectActive("Quarterly report.docx");
    await press("End");
    await expectActive("Pitch deck.pptx");
    await goHome();
  });

  await test("[F-DESK-172] the + after the last tab and Ctrl/⌘ T show the file picker, and each chosen file becomes a new tab", async () => {
    await fresh();
    // 1. One document, and the "+" sits right after its tab
    await openAndWait(fixtures().report, "Quarterly report.docx");
    const add = byId("tab-add");
    const tab = await byId("doc-tab").last().boundingBox();
    const plus = await add.boundingBox();
    check(plus.x >= tab.x + tab.width - 1 && plus.x - (tab.x + tab.width) <= 24, `the + follows the last tab (gap ${plus.x - (tab.x + tab.width)})`);
    check((await add.getAttribute("aria-label")) === "Open a file in a new tab", "the + is named");
    // 2. The + opens the (scripted) picker: the chosen workbook is a second tab and becomes active
    await setPick(fixtures().budget);
    await add.click();
    await shows("Budget 2026.xlsx");
    check((await tabNames()).length === 2 && (await activeName()) === "Budget 2026.xlsx", `tabs: ${await tabNames()}`);
    // 3. Ctrl/⌘ T does the same: a new tab is always a new file
    await setPick(fixtures().deck);
    await press("ControlOrMeta+t");
    await shows("Pitch deck.pptx");
    check((await tabNames()).length === 3, "three tabs");
    // 4. A cancelled picker changes nothing and says nothing
    await setPick("");
    await add.click();
    await page().waitForTimeout(400);
    check((await tabNames()).length === 3 && (await activeName()) === "Pitch deck.pptx" && (await count("toast")) === 0, "cancelling is silent");
    await goHome();
  });

  await test("[F-DESK-173] closing: the tab that slides into its place takes over, the last tab falls back to its left neighbour; ×, middle click and Ctrl/⌘ W close; the last close shows the home screen", async () => {
    await fresh();
    // 1. Three tabs, the first active: Ctrl/⌘ W closes it and its right neighbour slides into its place
    await openThree();
    await byId("doc-tab-select").first().click();
    await shows("Quarterly report.docx");
    await press("ControlOrMeta+w");
    await shows("Budget 2026.xlsx");
    check(JSON.stringify(await tabNames()) === JSON.stringify(["Budget 2026.xlsx", "Pitch deck.pptx"]), `after Ctrl+W: ${await tabNames()}`);
    // 2. The last tab has no right neighbour: closing it selects the one on its left
    await byId("doc-tab-select").last().click();
    await shows("Pitch deck.pptx");
    await press("ControlOrMeta+w");
    await shows("Budget 2026.xlsx");
    check(JSON.stringify(await tabNames()) === JSON.stringify(["Budget 2026.xlsx"]), `after closing the last: ${await tabNames()}`);
    // 3. A middle click closes a tab without activating it: the active document stays
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await byId("doc-tab").first().click({ button: "middle" });
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="doc-tab"]').length === 1);
    check((await activeName()) === "Quarterly report.docx", `middle click kept the active tab: ${await activeName()}`);
    // 4. The × of the last tab returns to the home screen
    await byId("doc-tab-close").first().click();
    await byId("empty-state").waitFor({ timeout: 8000 });
    check((await count("tab-strip")) === 0 && (await count("file-chip")) === 0, "home screen, no strip");
    // 5. With no document the keys do nothing
    await press("ControlOrMeta+w");
    await press("ControlOrMeta+Tab");
    check((await count("empty-state")) === 1, "still the home screen");
  });

  await test("[F-DESK-174] a spinner tab while a file is still opening, and a dot on a tab whose file changed on disk (with a tooltip that says so)", async () => {
    await fresh();
    // 1. A document is open; opening the 200,000-row workbook shows a busy placeholder after its tab
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await setPick(fixtures().tall);
    await byId("tab-add").click();
    await byId("doc-tab-pending").waitFor({ timeout: 6000 });
    // The placeholder is busy, shows a spinner and the file name, and is not a control yet
    check((await byId("doc-tab-pending").getAttribute("aria-busy")) === "true", "the placeholder is busy");
    check((await page().locator('[data-testid="doc-tab-pending"] .vd-spinner').count()) === 1, "a spinner");
    check((await textOf("doc-tab-pending")).includes("Tall sheet.xlsx"), "it names the file");
    check((await byId("doc-tab-pending").locator('[role="tab"], button').count()) === 0, "a file that is still opening cannot be selected or closed");
    await shows("Tall sheet.xlsx");
    await byId("sheet-canvas").waitFor({ timeout: 20000 });
    check((await count("doc-tab-pending")) === 0, "the placeholder is gone once it opened");
    await goHome();
    // 2. A copy of the report is open on a background tab; overwriting it puts a dot on that tab
    const live = join(fixtures().text, "..", "Live.docx");
    copyFileSync(fixtures().report, live);
    await openAndWait(live, "Live.docx");
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    copyFileSync(fixtures().features, live);
    await byId("doc-tab-changed").waitFor({ timeout: 15000 });
    check((await page().locator('[data-testid="doc-tab"].is-changed').count()) === 1, "one tab is marked");
    check(((await byId("doc-tab-select").first().getAttribute("title")) ?? "").includes("changed on disk"), "the tooltip says the file changed");
    // 3. Switching to it shows the banner; Reload clears the dot
    await byId("doc-tab-select").first().click();
    await byId("banner").waitFor({ timeout: 5000 });
    await byId("banner-action").click();
    await page().waitForFunction(() => document.querySelectorAll('[data-testid="doc-tab-changed"]').length === 0, undefined, { timeout: 15000 });
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-DESK-175] at phone width the strip scrolls inside itself: the page never scrolls sideways, the + stays reachable and its tooltip stays inside the window", async () => {
    await fresh();
    // 1. Five documents: more than 480 px of tabs at their minimum width
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await openAndWait(fixtures().features, "Review draft.docx");
    await openAndWait(fixtures().guide, "Style guide.docx");
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    await resize(480, 800);
    // 2. Nothing makes the page wider than the window, hidden tooltips included
    const wide = await page().evaluate(() => ({ doc: document.documentElement.scrollWidth, inner: window.innerWidth }));
    check(wide.doc <= wide.inner, `no horizontal page scroll (${wide.doc} px in ${wide.inner} px)`);
    // 3. The + is inside the window, and the active tab was scrolled into view
    const plus = await byId("tab-add").boundingBox();
    check(plus.x >= 0 && plus.x + plus.width <= 480, `the + is inside the window (x ${plus.x})`);
    const list = await page().locator(".vd-tabstrip__list").boundingBox();
    const active = await page().locator('[data-testid="doc-tab"][data-active="true"]').boundingBox();
    check(active.x >= list.x - 1 && active.x + active.width <= list.x + list.width + 1, "the active tab is visible in the strip");
    // 4. Hovering the + shows its tooltip, and the tooltip does not leave the window
    await byId("tab-add").hover();
    await page().waitForTimeout(900);
    const tip = await byId("tab-add").locator("xpath=..").locator(".vd-tip").boundingBox();
    check(tip.x >= 0 && tip.x + tip.width <= 480, `tooltip inside the window (${Math.round(tip.x)} to ${Math.round(tip.x + tip.width)})`);
    await resize(1280, 860);
    await goHome();
  });
});
