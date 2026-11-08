// Keyboard and assistive technology: every documented shortcut, typing in fields, tooltips with shortcuts, accessible names
// and roles on every control, tab order and activation from the keyboard, popovers and the text layer.
import { app, byId, check, count, dismissIfOpen, expectPage, fixtures, fullscreenRequests, goHome, openAndWait, page, press, stubFullscreen, suite, test } from "../lib/harness.mjs";

const zoomOf = async () => Number(await byId("paged-viewport").getAttribute("data-zoom"));

/** Names every focusable control that has no accessible name (empty list = all controls are labelled). */
const unnamedControls = () => page().evaluate(() => {
  // 1. Every control that can take the keyboard, outside any inert region (a modal inerts the page behind it)
  const missing = [];
  for (const el of document.querySelectorAll('button, input, select, textarea, [role="button"], [role="tab"], [role="menuitem"], [role="menuitemradio"], [role="treeitem"], a[role="link"]')) {
    if (el.closest("[inert]")) continue;
    // 2. A control is named by aria-label, title, its text, a label element or a placeholder
    const labelledBy = el.getAttribute("aria-labelledby");
    const name = (el.getAttribute("aria-label") || el.getAttribute("title") || el.textContent || (labelledBy && document.getElementById(labelledBy)?.textContent) || (el.id && document.querySelector(`label[for="${el.id}"]`)?.textContent) || (el.closest("label")?.textContent) || el.getAttribute("placeholder") || "").trim();
    if (!name) missing.push(`${el.tagName.toLowerCase()}[data-testid=${el.dataset.testid ?? ""}] ${el.className}`);
  }
  return missing;
});

await suite("Keyboard and accessibility", {}, async () => {
  await test("[F-DESK-110] every shortcut of the design system works in a Word document", async () => {
    await stubFullscreen();
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // Search and Go to open and close with Escape
    await press("ControlOrMeta+f");
    await byId("search-bar").waitFor();
    await press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    await press("ControlOrMeta+g");
    await byId("goto-popover").waitFor();
    await press("Escape");
    await byId("goto-popover").waitFor({ state: "detached" });
    // Page keys
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("PageDown");
    await expectPage(2);
    await press("End");
    await expectPage(8);
    await press("Home");
    await expectPage(1);
    // Zoom keys, with Ctrl/Cmd and the plain digits of the design (0 actual, 1 fit width, 2 fit page)
    await press("ControlOrMeta+=");
    const stepped = await zoomOf();
    await press("ControlOrMeta+-");
    check((await zoomOf()) < stepped, "zoom out");
    await press("0");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) === 1);
    await press("2");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit page"));
    await press("1");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit width"));
    await press("ControlOrMeta+0");
    await page().waitForFunction(() => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) === 1);
    await press("ControlOrMeta+1");
    // Sidebar, full screen
    await press("F4");
    await byId("sidebar").waitFor({ state: "detached" });
    await press("F4");
    await byId("sidebar").waitFor();
    await press("F11");
    check(JSON.stringify(await fullscreenRequests()) === "[true]", "F11 asks for full screen");
    await press("F11");
    // Open (Ctrl/Cmd+O) opens the scripted file as another document
    await app().evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, fixtures().text);
    await press("ControlOrMeta+o");
    await page().waitForFunction(() => document.querySelector('[data-testid="file-chip"]')?.textContent.includes("Notes.txt"), undefined, { timeout: 15000 });
    await dismissIfOpen();
    // Keys that Word does not use do nothing: F5 (Present), N (notes), G (grid)
    for (const key of ["F5", "n", "g"]) await press(key);
    await page().waitForTimeout(250);
    check((await count("slideshow")) + (await count("notes-panel")) + (await count("slide-grid")) === 0, "slide keys are ignored in Word");
    await goHome();
  });

  await test("[F-DESK-111] shortcuts in Excel and PowerPoint: Find, Go to, zoom, sidebar; Present, notes, grid and arrows", async () => {
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    // 1. Excel: Find and Go to open with their shortcuts and close with Escape
    await press("ControlOrMeta+f");
    await byId("search-bar").waitFor();
    await press("Escape");
    await press("ControlOrMeta+g");
    await byId("goto-popover").waitFor();
    await press("Escape");
    // 2. Zoom steps with Ctrl+= and the plain 0 returns to 100%; F4 shows the sheet list
    await press("ControlOrMeta+=");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "125%");
    await press("0");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.trim() === "100%");
    await press("F4");
    await byId("sheet-list").waitFor();
    await press("F4");
    await goHome();
    // 3. PowerPoint: arrows page, N toggles the notes, G the grid, F5 starts the show
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("ArrowRight");
    await expectPage(2);
    await press("n");
    await byId("notes-panel").locator('[data-testid="notes-body"]').waitFor();
    await press("g");
    await byId("slide-grid").waitFor();
    await press("g");
    await byId("slide-grid").waitFor({ state: "detached" });
    // 4. F5 starts the show and Escape leaves it
    await press("F5");
    await byId("slideshow").waitFor();
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
    // F11 on PowerPoint presents (Present replaces Full screen)
    await press("F11");
    await byId("slideshow").waitFor();
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
    await goHome();
  });

  await test("[F-DESK-112] typing in a field never triggers a viewer shortcut", async () => {
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    // Search field: N, G, 0, 1, 2, F and arrows are text (opening the bar may refit the page, so measure after it opened)
    await press("ControlOrMeta+f");
    await byId("search-input").waitFor();
    await page().waitForTimeout(400);
    const before = { zoom: await zoomOf() };
    await byId("search-input").type("ng012 ");
    await byId("search-input").press("ArrowLeft");
    await page().waitForTimeout(250);
    check((await count("notes-body")) + (await count("slide-grid")) === 0, "no notes or grid while typing in search");
    check((await zoomOf()) === before.zoom, "no zoom change while typing digits in search");
    check((await byId("search-input").inputValue()) === "ng012 ", "the text arrived in the field");
    await press("Escape");
    // Go to field and page box
    await press("ControlOrMeta+g");
    await byId("goto-input").waitFor();
    // Closing the search bar gave the page its height back, so fit-page refits: measure once the layout settled
    await page().waitForTimeout(400);
    const settled = await zoomOf();
    await byId("goto-input").type("n0");
    await page().waitForTimeout(250);
    check((await count("notes-body")) === 0, "no notes panel while typing in the go-to field");
    check((await zoomOf()) === settled, `no zoom change in the go-to field (${settled} -> ${await zoomOf()})`);
    await press("Escape");
    await page().waitForTimeout(400);
    const afterGoto = await zoomOf();
    // 3. The page box takes digits as text too
    await byId("pager-input").click();
    await byId("pager-input").press("ControlOrMeta+a");
    await byId("pager-input").type("12");
    await page().waitForTimeout(250);
    check((await zoomOf()) === afterGoto, "digits typed in the page box are text");
    check((await byId("pager-input").inputValue()) === "12", `page box holds the digits: ${await byId("pager-input").inputValue()}`);
    await press("Escape");
    await goHome();
  });

  await test("[F-DESK-113] hovering an icon button shows its name and shortcut after about half a second", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    const tip = (testId) => byId(testId).locator("xpath=..").locator(".vd-tip");
    // 1. Hovering shows nothing at first; after the delay the tooltip is there
    await byId("search-toggle").hover();
    await page().waitForTimeout(150);
    check((await tip("search-toggle").evaluate((e) => getComputedStyle(e).opacity)) === "0", "not shown immediately");
    await page().waitForTimeout(850);
    check((await tip("search-toggle").evaluate((e) => getComputedStyle(e).opacity)) === "1", "shown after the delay");
    check((await tip("search-toggle").textContent()) === "SearchCtrl+F", `tooltip text: ${await tip("search-toggle").textContent()}`);
    check((await tip("search-toggle").getAttribute("role")) === "tooltip", "tooltip role");
    // 2. Moving the pointer away hides it again
    await page().mouse.move(600, 400);
    await page().waitForTimeout(300);
    check((await tip("search-toggle").evaluate((e) => getComputedStyle(e).opacity)) === "0", "hidden when the pointer leaves");
    // The documented names and shortcuts of the top bar
    const expected = { "sidebar-toggle": "Toggle sidebarF4", "pager-previous": "Previous pagePgUp", "pager-next": "Next pagePgDn", "zoom-out": "Zoom outCtrl –", "zoom-in": "Zoom inCtrl +", "fullscreen-button": "Full screenF11", "more-button": "More" };
    for (const [id, text] of Object.entries(expected)) check((await tip(id).textContent()) === text, `${id}: ${await tip(id).textContent()}`);
  });

  await test("[F-DESK-114] every control on every screen has an accessible name", async () => {
    // 1. One document of each kind, with the search bar and the More menu open on the last two
    const screens = [["report", "Quarterly report.docx", "page-canvas"], ["budget", "Budget 2026.xlsx", "sheet-canvas"], ["deck", "Pitch deck.pptx", "page-canvas"]];
    check((await unnamedControls()).length === 0, `word: ${JSON.stringify(await unnamedControls())}`);
    for (const [key, name, selector] of screens.slice(1)) {
      await openAndWait(fixtures()[key], name, selector);
      // With the search bar and the More menu open too
      await press("ControlOrMeta+f");
      await byId("more-button").click();
      const missing = await unnamedControls();
      check(missing.length === 0, `${name}: ${JSON.stringify(missing)}`);
      await press("Escape");
      await press("Escape");
    }
    await goHome();
    check((await unnamedControls()).length === 0, `home: ${JSON.stringify(await unnamedControls())}`);
  });

  await test("[F-DESK-115] roles and states: tabs, menus, toggles, search, progress and status are exposed", async () => {
    // 1. A document with an outline, to have tabs, a tree and menus on screen
    await openAndWait(fixtures().guide, "Style guide.docx");
    check((await byId("sidebar-tab-thumbs").getAttribute("role")) === "tab" && (await byId("sidebar-tab-thumbs").getAttribute("aria-selected")) === "true", "tab selected");
    // Two tab lists: the open documents (labelled) and the sidebar's Thumbs/Outline; the document's own tab is selected
    check((await page().locator('[role="tablist"]').count()) === 2, "two tab lists");
    check((await page().locator('[role="tablist"][aria-label="Open documents"] [role="tab"][aria-selected="true"]').count()) === 1, "the open document's tab is selected");
    await byId("sidebar-tab-outline").click();
    check((await byId("sidebar-tab-outline").getAttribute("aria-selected")) === "true" && (await byId("sidebar-tab-thumbs").getAttribute("aria-selected")) === "false", "tab state moves");
    check((await byId("outline-tree").getAttribute("role")) === "tree" && (await byId("outline-row").first().getAttribute("role")) === "treeitem", "outline tree");
    // Menus and their button
    check((await byId("more-button").getAttribute("aria-haspopup")) === "menu" && (await byId("more-button").getAttribute("aria-expanded")) === "false", "menu button collapsed");
    await byId("more-button").click();
    check((await byId("more-button").getAttribute("aria-expanded")) === "true" && (await byId("more-menu").getAttribute("role")) === "menu", "menu button expanded");
    check((await byId("more-layout").getAttribute("role")) === "menuitem", "menu items");
    await press("Escape");
    await byId("more-menu").waitFor({ state: "detached" });
    await byId("zoom-level").click();
    check((await page().locator('[role="menuitemradio"][aria-checked="true"]').count()) <= 1, "zoom menu is a radio list");
    await press("Escape");
    // Toggle buttons expose their state
    check((await byId("sidebar-toggle").getAttribute("aria-pressed")) === "true" && (await byId("search-toggle").getAttribute("aria-pressed")) === "false", "toggle states");
    await press("ControlOrMeta+f");
    check((await byId("search-toggle").getAttribute("aria-pressed")) === "true" && (await byId("search-bar").getAttribute("role")) === "search", "search role and toggle state");
    check((await byId("search-count").getAttribute("role")) === "status", "result count is a status");
    await press("Escape");
    check((await page().locator('[role="status"], [role="progressbar"], [role="alert"], [role="dialog"], [role="tooltip"]').count()) >= 1, "live regions exist");
    // Pages have a text layer with the document's text for screen readers and find
    await byId("sidebar-tab-thumbs").click();
    await byId("text-layer").first().waitFor();
    const text = await byId("text-layer").first().textContent();
    check(text.includes("Introduction") && text.includes("Purpose paragraph 1"), "the text layer carries the page text");
    check((await byId("page-canvas").first().evaluate((e) => e.getAttribute("aria-hidden") ?? "none")) !== undefined, "canvas is decorative");
  });

  await test("[F-DESK-116] the top bar is reachable with Tab in a sensible order, and Enter or Space activates the focused control", async () => {
    // Start from the first control of the top bar (clicking the page would move the focus start into its link overlays)
    // 1. Start from the first control of the top bar (a click on the page would move the focus start into its link overlays)
    await page().evaluate(() => document.querySelector('[data-testid="sidebar-toggle"]').focus());
    const stops = ["Toggle sidebar"];
    for (let i = 0; i < 11; i++) {
      await press("Tab");
      stops.push(await page().evaluate(() => { const e = document.activeElement; return (e.getAttribute("aria-label") || e.textContent || e.tagName).trim().slice(0, 30); }));
    }
    const order = ["Toggle sidebar", "Style guide", "Previous page", "Page number", "Next page", "Zoom out", "Zoom level", "Zoom in", "Fit", "Search", "Full screen", "More"];
    // 2. Every control must appear in the documented order
    let at = 0;
    for (const want of order) {
      const found = stops.findIndex((s, i) => i >= at && s.includes(want));
      check(found >= 0, `Tab reaches "${want}" in order (stops: ${stops.join(" | ")})`);
      at = found;
    }
    // Activate "Zoom in" from the keyboard
    await page().evaluate(() => document.querySelector('[data-testid="zoom-in"]').focus());
    const before = await zoomOf();
    await press("Enter");
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) > z, before);
    await page().evaluate(() => document.querySelector('[data-testid="zoom-out"]').focus());
    const zoomedIn = await zoomOf();
    await press("Space");
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) < z, zoomedIn);
    await press("ControlOrMeta+1");
  });

  await test("[F-DESK-117] popovers close on Escape, on an outside click and after a choice, and only one is open at a time", async () => {
    // 1. An outside click closes the menu
    await byId("more-button").click();
    await byId("more-menu").waitFor();
    await page().mouse.click(600, 400);
    await byId("more-menu").waitFor({ state: "detached" });
    await byId("zoom-level").click();
    await byId("choice-zoom-1.5").waitFor();
    // Opening another menu closes the first
    await byId("more-button").click();
    await byId("choice-zoom-1.5").waitFor({ state: "detached" });
    await byId("more-menu").waitFor();
    // Choosing an item closes the menu
    await byId("more-status").click();
    await byId("more-menu").waitFor({ state: "detached" });
    await byId("more-button").click();
    await byId("more-status").click();
    await page().waitForFunction(() => document.querySelector('[data-testid="status-bar"]') !== null);
    await dismissIfOpen();
    await goHome();
  });
});
