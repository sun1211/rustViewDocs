// Visual regression (convention §15): the screens, menus, dialogs and responsive layouts compared with pixel baselines for
// this platform, in the light and the dark theme. A baseline is written with `--update-baselines` after a human reviewed the
// images; any other run fails when more than 0.4 % of a picture's pixels differ.
import { app, byId, cycleMore, dismissIfOpen, fixtures, goHome, openAndWait, openFile, page, press, resize, search, stubFullscreen, suite, test, visual } from "../lib/harness.mjs";

const DESKTOP = [1280, 800];
const TABLET = [800, 1000];
const PHONE = [480, 800];
const MODES = ["light", "dark"];

/** Switches the system colour scheme (the app's Auto theme follows it) and waits until the document wears the theme. */
async function setMode(mode) {
  await page().emulateMedia({ colorScheme: mode });
  await page().waitForFunction((m) => document.documentElement.dataset.theme === m, mode, { timeout: 5000 });
  await page().waitForTimeout(200);
}

/** Compares the current screen in the light and then the dark theme: `name.light` and `name.dark`. */
async function both(name, target) {
  // One picture per theme: switch the system scheme, then compare `name.<mode>` with its baseline
  for (const mode of MODES) {
    await setMode(mode);
    await visual(`${name}.${mode}`, target);
  }
}

/** Compares the current screen in the light theme only (states that do not depend on the theme). */
async function light(name, target) {
  await setMode("light");
  await visual(`${name}.light`, target);
}

/** Takes the focus off whatever has it: closing a menu with Escape hands the focus (and its tooltip) back to the button. */
const calm = () => page().evaluate(() => { document.activeElement?.blur(); });

/** Opens a menu button, compares, and closes the menu again. */
async function withOpen(openId, name, target) {
  // 1. Open the menu and compare it in both themes
  await byId(openId).click();
  await both(name, target);
  // 2. Close it and take the focus (and its tooltip) off the button, so the next picture is clean
  await press("Escape");
  await calm();
}

await suite("Visual baselines: home and errors", {}, async () => {
  await test("[F-DESK-140] home screen, empty and with recent files, light and dark", async () => {
    // 1. The empty home screen first
    await resize(...DESKTOP);
    await both("home-empty");
    // 2. Open four documents so the home screen has recent files, then go back to it
    for (const [key, name] of [["report", "Quarterly report.docx"], ["text", "Notes.txt"], ["budget", "Budget 2026.xlsx"], ["deck", "Pitch deck.pptx"]]) await openAndWait(fixtures()[key], name, key === "budget" ? "sheet-canvas" : "page-canvas");
    await goHome();
    await byId("recent-list").waitFor();
    await both("home-recents");
  });

  await test("[F-DESK-141] the drop veil over an open document", async () => {
    // 1. A document is open and a file is dragged over the window
    await openAndWait(fixtures().text, "Notes.txt");
    const cdp = await page().context().newCDPSession(page());
    await cdp.send("Input.dispatchDragEvent", { type: "dragEnter", x: 640, y: 420, data: { items: [], files: [fixtures().report], dragOperationsMask: 1 } });
    await byId("drop-veil").waitFor({ timeout: 3000 });
    // 2. The veil that says "Release to open" is compared, then the drag is cancelled
    await both("drop-veil");
    await cdp.send("Input.dispatchDragEvent", { type: "dragCancel", x: 640, y: 420, data: { items: [], files: [], dragOperationsMask: 1 } });
    await byId("drop-veil").waitFor({ state: "detached", timeout: 3000 }).catch(() => undefined);
    await goHome();
  });

  await test("[F-DESK-142] the error screen for a file that cannot be read", async () => {
    // 1. A file that cannot be read gives the full-screen error
    await openFile(fixtures().broken);
    await byId("error-state").waitFor({ timeout: 10000 });
    await both("error-corrupt");
    // 2. Choose another file (scripted to cancel) returns to the home screen
    await app().evaluate(() => { process.env.VIEWDOCS_E2E_PICK = ""; });
    await byId("error-choose").click();
    await byId("empty-state").waitFor({ timeout: 5000 });
  });
});

await suite("Visual baselines: Word", {}, async () => {
  await test("[F-DESK-143] Word: continuous view with thumbnails, the outline, search highlights", async () => {
    // 1. The report: continuous view with the thumbnail sidebar
    await resize(...DESKTOP);
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await both("word-continuous");
    await goHome();
    // 2. The guide: its outline tab, then a search with highlighted matches
    await openAndWait(fixtures().guide, "Style guide.docx");
    await byId("sidebar-tab-outline").click();
    await byId("outline-row").first().waitFor();
    await both("word-outline");
    await byId("sidebar-tab-thumbs").click();
    await search("Purpose");
    await both("word-search");
    await press("Escape");
  });

  await test("[F-DESK-144] Word: single page, two pages, dark and sepia paper, the status bar", async () => {
    // Every picture is taken at the same window size, whichever tests ran before
    await resize(...DESKTOP);
    // 1. The three page layouts
    await cycleMore("layout", "Single page");
    await calm();
    await both("word-single");
    await cycleMore("layout", "Two pages");
    await calm();
    await both("word-facing");
    await cycleMore("layout", "Continuous");
    // 2. Dark and sepia paper (the app theme does not matter for these)
    await cycleMore("paper", "Dark");
    await calm();
    await light("word-paper-dark");
    await cycleMore("paper", "Sepia");
    await calm();
    await light("word-paper-sepia");
    await cycleMore("paper", "White");
    // 3. The status bar, shown if it is not already
    if ((await byId("status-bar").count()) === 0) {
      // Make sure the status bar is on before the picture
      await byId("more-button").click();
      await byId("more-status").click();
    }
    await byId("status-bar").waitFor();
    await calm();
    await both("word-status-bar");
  });

  await test("[F-DESK-145] Word: the zoom menu, the More menu, the Go to popover", async () => {
    // Every picture is taken at the same window size, whichever tests ran before
    await resize(...DESKTOP);
    // 1. The zoom menu and the More menu, open
    await withOpen("zoom-level", "word-zoom-menu");
    await withOpen("more-button", "word-more-menu");
    // 2. The Go to popover
    await press("ControlOrMeta+g");
    await byId("goto-popover").waitFor();
    await both("word-goto");
    await press("Escape");
  });
});

await suite("Visual baselines: Excel and PowerPoint", {}, async () => {
  await test("[F-DESK-146] Excel: a workbook, a selection, a chart workbook, search, the More menu", async () => {
    await resize(...DESKTOP);
    // 1. The workbook, a selected cell, a search with highlights and the More menu
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await both("sheet-budget");
    const box = await byId("sheet-canvas").first().boundingBox();
    await page().mouse.click(box.x + 220, box.y + 90);
    await page().waitForTimeout(150);
    await both("sheet-selection");
    await search("Product C");
    await both("sheet-search");
    await press("Escape");
    await withOpen("more-button", "sheet-more-menu");
    await goHome();
    // 2. The workbook with a chart, links and number formats
    await openAndWait(fixtures().sheetFeatures, "Chart and links.xlsx", "sheet-canvas");
    await both("sheet-features");
  });

  await test("[F-DESK-147] PowerPoint: the slide, notes, the slide grid, the slide show", async () => {
    // The show asks the window for full screen, which would make the picture as big as the screen: record the request instead
    await stubFullscreen();
    await resize(...DESKTOP);
    await goHome();
    // 1. The slide view, with notes, and the slide grid
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    await both("slides-deck");
    // Notes strip open
    await press("n");
    await byId("notes-body").waitFor();
    await both("slides-notes");
    await press("n");
    await press("g");
    await byId("slide-grid").waitFor();
    await both("slides-grid");
    await press("g");
    // 2. The slide show (the stage is black in both themes, so only one picture)
    await press("F5");
    await byId("slideshow").waitFor();
    await light("slides-show");
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
  });
});

await suite("Visual baselines: dialogs", {}, async () => {
  // Every dialog the app shows is compared as a clip of its own element (the scrim only once)
  await test("[F-DESK-148] dialogs: password (also wrong), link, font notice, properties, shortcuts", async () => {
    await resize(...DESKTOP);
    // 1. The password dialog over its scrim, as a clip, and after a wrong password
    await openFile(fixtures().secret);
    await byId("password-modal").waitFor({ timeout: 10000 });
    await both("dialog-password-scrim");
    await both("dialog-password", byId("password-modal"));
    await byId("password-input").fill("not the password");
    await press("Enter");
    await byId("password-wrong").waitFor({ timeout: 10000 });
    await both("dialog-password-wrong", byId("password-modal"));
    await byId("password-cancel").click();
    await byId("password-modal").waitFor({ state: "detached" });
    // 2. The font notice appears right after a document opens
    await openFile(fixtures().report);
    await byId("warnings-modal").waitFor({ timeout: 10000 });
    await both("dialog-warnings", byId("warnings-modal"));
    await byId("warnings-ok").click();
    // 3. The properties and the shortcut list
    await byId("file-chip").click();
    await byId("info-modal").waitFor();
    await both("dialog-info", byId("info-modal"));
    await byId("info-done").click();
    await byId("more-button").click();
    await byId("more-shortcuts").click();
    await byId("shortcuts-modal").waitFor();
    await both("dialog-shortcuts", byId("shortcuts-modal"));
    await byId("shortcuts-done").click();
    await app().evaluate(({ shell }) => { shell.openExternal = async () => undefined; });
    // 4. The link question, with the browser stubbed so nothing opens
    await goHome();
    await openAndWait(fixtures().guide, "Style guide.docx");
    await byId("page-link").first().waitFor({ timeout: 10000 });
    await page().locator('[data-testid="page-link"][aria-label="https://example.com/guide"]').click({ force: true });
    await byId("link-modal").waitFor();
    await both("dialog-link", byId("link-modal"));
    await byId("link-cancel").click();
    await goHome();
  });
});

await suite("Visual baselines: large file", { env: { VIEWDOCS_E2E_LIMITS: JSON.stringify({ softFileBytes: 1000, maxFileBytes: 60000 }) } }, async () => {
  await test("[F-DESK-149] the large-file question", async () => {
    await resize(...DESKTOP);
    // 1. With a 1 KB soft limit the report asks before it opens
    await openFile(fixtures().report);
    await byId("large-file-modal").waitFor({ timeout: 10000 });
    // The question names the size of the file and offers Cancel and Open anyway
    await both("dialog-large", byId("large-file-modal"));
    // 2. Cancelling is not an error
    await byId("large-cancel").click();
    await byId("large-file-modal").waitFor({ state: "detached" });
  });
});

await suite("Visual baselines: tablet and phone", {}, async () => {
  await test("[F-DESK-150] tablet: Word with the sidebar drawer, a workbook, a deck", async () => {
    // 1. The tablet width: the Word page, its sidebar drawer, the home screen, a workbook and a deck
    await resize(...TABLET);
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await both("tablet-word");
    // 2. The sidebar is a drawer over the page; a tap on the scrim closes it
    await byId("sidebar-toggle").click();
    await byId("sidebar").waitFor();
    await both("tablet-word-drawer");
    await page().mouse.click(TABLET[0] - 40, 400);
    await goHome();
    // The home screen at tablet width
    await both("tablet-home");
    // 3. A workbook and a deck at the same width
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await both("tablet-sheet");
    await goHome();
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    await both("tablet-slides");
    await goHome();
  });

  await test("[F-DESK-151] phone: home, Word, a workbook, a deck, the More menu", async () => {
    // 1. The phone width: the home screen, Word, the More menu, a workbook and a deck
    await resize(...PHONE);
    await both("phone-home");
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await both("phone-word");
    // 2. The More menu is a sheet of actions on the phone
    await withOpen("more-button", "phone-more-menu");
    await goHome();
    // 3. A workbook and a deck at the same width
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await both("phone-sheet");
    await goHome();
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    await both("phone-slides");
    await goHome();
    await dismissIfOpen();
  });
});
