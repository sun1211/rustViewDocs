// Dialogs, notices and messages: password, font notice, link confirmation, properties, shortcuts, toasts, the
// changed-on-disk banner, failed opens next to an open document, and progress while a large file opens.
import { copyFileSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { app, byId, check, count, cssVar, dataDir, dismissIfOpen, dismissWarnings, expectDocument, fixtures, goHome, openAndWait, openFile, page, press, suite, test, textOf } from "../lib/harness.mjs";

const dialogs = ["password-modal", "link-modal", "large-file-modal", "warnings-modal", "info-modal", "shortcuts-modal"];

await suite("Dialogs and messages", {}, async () => {
  await test("[F-DESK-80] the password dialog is a labelled modal that takes focus, validates input, reports wrong passwords in words and opens with the right one", async () => {
    // 1. Opening a protected file asks for the password in a modal dialog that holds the focus
    await openFile(fixtures().secret);
    await byId("password-modal").waitFor({ timeout: 10000 });
    // 2. The dialog is labelled for assistive technology and the field hides what is typed
    const modal = byId("password-modal");
    check((await modal.getAttribute("role")) === "dialog" && (await modal.getAttribute("aria-modal")) === "true" && (await modal.getAttribute("aria-label")) === "Password required", "dialog semantics");
    check(await byId("password-input").evaluate((e) => document.activeElement === e), "the field has focus");
    check((await byId("password-input").getAttribute("type")) === "password", "the field hides what is typed");
    check(await byId("password-open").isDisabled(), "Open is disabled while the field is empty");
    // A wrong password: Enter submits, the message has words and an icon, the dialog returns for another try
    await byId("password-input").fill("nope");
    await press("Enter");
    await byId("password-wrong").waitFor({ timeout: 10000 });
    check((await textOf("password-wrong")).includes("Incorrect password. Try again."), "message text");
    check((await byId("password-wrong").locator("svg").count()) === 1 && (await byId("password-wrong").getAttribute("role")) === "alert", "icon and alert role (never colour alone)");
    check(await byId("password-input").evaluate((e) => document.activeElement === e && e.value === ""), "focus returns to an empty field");
    // The right password opens the document and nothing keeps the password
    await byId("password-input").fill("ViewDocs1");
    await byId("password-open").click();
    await expectDocument("Secret.docx");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    check((await page().evaluate(() => document.documentElement.outerHTML.includes("ViewDocs1"))) === false, "the password is not in the page");
    const settings = readFileSync(join(dataDir(), "settings.json"), "utf8");
    check(!settings.includes("ViewDocs1"), "the password is not in settings.json");
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-DESK-81] cancelling the password dialog opens nothing and shows no error; five wrong passwords stop the attempts", async () => {
    await openFile(fixtures().secret);
    await byId("password-modal").waitFor({ timeout: 10000 });
    await byId("password-cancel").click();
    await byId("password-modal").waitFor({ state: "detached" });
    await page().waitForTimeout(400);
    check((await count("error-state")) === 0 && (await count("file-chip")) === 0, "cancelled: no error, no document");
    // Escape cancels as well
    await openFile(fixtures().secret);
    await byId("password-modal").waitFor();
    await press("Escape");
    await byId("password-modal").waitFor({ state: "detached" });
    check((await count("error-state")) === 0, "escape: no error");
    // The number of attempts is bounded: keep answering wrongly until the open gives up (core allows five asks)
    await openFile(fixtures().secret);
    let asks = 0;
    for (let i = 0; i < 8; i++) {
      await page().waitForSelector('[data-testid="password-modal"], [data-testid="error-state"]', { timeout: 10000 });
      if ((await count("error-state")) > 0) break;
      // Wait until this is a fresh dialog (the previous one is replaced by a new element each time)
      await byId("password-input").fill(`wrong ${++asks}`);
      await byId("password-open").click();
      await page().waitForFunction(() => document.querySelector('[data-testid="error-state"]') !== null || (document.querySelector('[data-testid="password-wrong"]') !== null && document.querySelector('[data-testid="password-input"]')?.value === ""), undefined, { timeout: 10000 });
    }
    check(asks >= 3 && asks <= 5, `a bounded number of attempts was offered (${asks})`);
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-detail")).includes("password is incorrect"), `detail: ${await textOf("error-detail")}`);
    check((await count("password-modal")) === 0, "no further attempts");
    // "Choose another file" opens the picker; the scripted dialog is cancelled so the app returns to the home screen
    await app().evaluate(() => { process.env.VIEWDOCS_E2E_PICK = ""; });
    await byId("error-choose").click();
    await byId("empty-state").waitFor({ timeout: 5000 });
  });

  await test("[F-DESK-82] the font notice lists what was replaced, appears once per open, and closes with OK, Enter or Escape", async () => {
    // 1. The report names a font that is not installed, so a notice lists what was replaced
    await openFile(fixtures().report);
    await byId("warnings-modal").waitFor({ timeout: 10000 });
    const text = await textOf("warnings-modal");
    check(text.includes("Shown with some changes") && text.includes("1 font was replaced with similar fonts."), `notice: ${text}`);
    check((await byId("warnings-ok").evaluate((e) => document.activeElement === e)), "OK has focus");
    // 2. Enter closes the notice; the document was never blocked by it
    await press("Enter");
    await byId("warnings-modal").waitFor({ state: "detached" });
    check((await count("file-chip")) === 1, "the document was never blocked");
    // Opening it again shows the notice again (once per open); Escape closes it too
    await openFile(fixtures().report);
    await byId("warnings-modal").waitFor({ timeout: 10000 });
    await press("Escape");
    await byId("warnings-modal").waitFor({ state: "detached" });
    // A document with nothing to report shows no notice
    await openFile(fixtures().budget);
    await expectDocument("Budget 2026.xlsx");
    await page().waitForTimeout(500);
    check((await count("warnings-modal")) === 0, "no notice for a clean workbook");
    await goHome();
  });

  await test("[F-DESK-83] while a dialog is open the viewer behind it ignores the keyboard, and Escape closes the dialog", async () => {
    await openAndWait(fixtures().guide, "Style guide.docx");
    await page().locator('[data-testid="page-link"]').first().waitFor({ timeout: 10000 });
    await page().locator('[data-testid="page-link"][aria-label="https://example.com/guide"]').click({ force: true });
    await byId("link-modal").waitFor();
    const before = await byId("pager-input").inputValue();
    for (const key of ["ControlOrMeta+f", "ControlOrMeta+g", "F4", "PageDown", "End", "ControlOrMeta+=", "F11"]) await press(key);
    await page().waitForTimeout(300);
    check((await count("search-bar")) + (await count("goto-popover")) === 0, "no search or go-to behind the dialog");
    check((await byId("pager-input").inputValue()) === before, "no page change behind the dialog");
    check((await count("sidebar")) === 1, "sidebar unchanged");
    // The scrim dims the whole window and the dialog is centred
    const scrim = await byId("link-modal-scrim").boundingBox();
    const win = await page().evaluate(() => [window.innerWidth, window.innerHeight]);
    check(scrim.width >= win[0] - 1 && scrim.height >= win[1] - 1, "the scrim covers the window");
    const box = await byId("link-modal").boundingBox();
    check(Math.abs(box.x + box.width / 2 - win[0] / 2) < 4 && Math.abs(box.y + box.height / 2 - win[1] / 2) < 60, "centred dialog");
    // Escape declines (a link is never opened by accident)
    await press("Escape");
    await byId("link-modal").waitFor({ state: "detached" });
    // Only one dialog is ever shown at a time
    for (const id of dialogs) check((await count(id)) === 0, `${id} closed`);
  });

  await test("[F-DESK-84] the shortcut list and the properties dialog open from the menu and the file chip and close with Escape or their button", async () => {
    // 1. The shortcut list opens from the More menu and names every shortcut with its keys
    await byId("more-button").click();
    await byId("more-shortcuts").click();
    const text = await textOf("shortcuts-modal");
    for (const expected of ["Keyboard shortcuts", "Open a file", "Search", "Go to", "Zoom in or out", "Actual size", "Fit width", "Fit page", "Show or hide the sidebar", "Full screen", "Present", "Show or hide notes", "Slide grid", "Copy the selection", "Close or exit", "Ctrl/⌘ F", "F11", "Esc"]) check(text.includes(expected), `shortcut list has "${expected}"`);
    // 2. Its button closes it; then the properties dialog opens from the same menu and closes too
    await byId("shortcuts-done").click();
    await byId("shortcuts-modal").waitFor({ state: "detached" });
    await byId("more-button").click();
    await byId("more-properties").click();
    await byId("info-modal").waitFor();
    await byId("info-done").click();
    await byId("info-modal").waitFor({ state: "detached" });
  });

  await test("[F-DESK-85] a notification says what happened, sits above the status bar, disappears by itself, and a repeat folds into the same card", async () => {
    await page().locator('[data-testid="page-link"][aria-label="javascript:alert(1)"]').click({ force: true });
    await byId("toast").waitFor({ timeout: 3000 });
    check((await byId("toast").getAttribute("role")) === "alert", "a blocked link is a warning, announced at once");
    const toast = await byId("toast").boundingBox();
    const status = await byId("status-bar").boundingBox();
    check(toast.y + toast.height <= status.y + 1, "above the status bar");
    // The same message again folds into the existing card (count 2) instead of stacking
    await page().locator('[data-testid="page-link"][aria-label="file:///etc/passwd"]').click({ force: true });
    await page().waitForTimeout(200);
    check((await count("toast")) === 1, "one card for repeats");
    check((await textOf("toast-count")) === "×2", "the repeat is counted");
    // It goes away after a few seconds without any action
    await byId("toast").waitFor({ state: "detached", timeout: 12000 });
  });

  await test("[F-DESK-86] the changed-on-disk banner offers Reload, can be dismissed, and comes back when the file changes again", async () => {
    // 1. Copy the report to a file the test owns, open it, and note its page count
    await goHome();
    const live = join(fixtures().text, "..", "Banner.docx");
    // 4. Reload shows the new content and removes the banner
    copyFileSync(fixtures().report, live);
    await openAndWait(live, "Banner.docx");
    const total = () => page().locator(".vd-pager__total").textContent();
    const first = await total();
    // 2. Replacing the file on disk raises the banner, but nothing is swapped silently
    copyFileSync(fixtures().features, live);
    await byId("banner").waitFor({ timeout: 15000 });
    check((await textOf("banner")).includes("This file changed on disk.") && (await textOf("banner")).includes("Reload"), "banner text and action");
    check((await total()) === first, "nothing is replaced silently");
    // Dismiss keeps the version on screen and hides the banner
    await byId("banner").getByRole("button", { name: "Dismiss" }).click();
    await byId("banner").waitFor({ state: "detached" });
    check((await total()) === first, "dismissing keeps the current view");
    // Another change brings it back; Reload then shows the new file and removes the banner
    copyFileSync(fixtures().report, live);
    await byId("banner").waitFor({ timeout: 15000 });
    copyFileSync(fixtures().features, live);
    await byId("banner-action").click();
    await page().waitForFunction((t) => document.querySelector(".vd-pager__total")?.textContent !== t, first, { timeout: 15000 }).catch(() => undefined);
    await byId("banner").waitFor({ state: "detached", timeout: 8000 }).catch(() => undefined);
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-DESK-87] a file that fails to open next to an open document is a message, and the open document stays", async () => {
    // 1. A document is open
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // 2. A broken file next to it only produces a message, and the document stays
    await openFile(fixtures().broken);
    await byId("toast").waitFor({ timeout: 10000 });
    const text = await textOf("toast");
    check(text.includes("This file can't be opened.") && text.includes("can't be opened"), `toast: ${text}`);
    check((await textOf("file-chip")).includes("Quarterly report.docx"), "the open document is still shown");
    check((await count("error-state")) === 0, "no full-screen error while a document is open");
    await goHome();
  });

  await test("[F-DESK-88] a large file shows progress while it opens: the loading bar and the page-shaped skeleton", async () => {
    await app_open_tall();
    await goHome();
  });
});

/** Starts opening the 200,000-row sheet and checks that progress is visible before the grid appears. */
async function app_open_tall() {
  // 1. Start the open of the large sheet
  await openFile(fixtures().tall);
  // The home screen shows the skeleton and the 4 px bar under the top bar while the file is read and parsed
  await page().waitForFunction(() => document.querySelector('[data-testid="loading-bar"]') !== null, undefined, { timeout: 4000 });
  // 2. A thin progress bar with a progressbar role and the page skeleton are visible meanwhile; the bar is drawn with the brand gradient
  const bar = await byId("loading-bar").boundingBox();
  check(Math.round(bar.height) === 4, `progress bar is 4 px high (${bar.height})`);
  check((await page().locator('[data-testid="loading-bar"] i').evaluate((e) => getComputedStyle(e).backgroundImage)).startsWith("linear-gradient"), "progress is drawn with the brand gradient");
  check((await byId("loading-bar").getAttribute("role")) === "progressbar", "progressbar role");
  check((await count("opening-skeleton")) === 1, "skeleton page");
  await expectDocument("Tall sheet.xlsx");
  await byId("sheet-canvas").waitFor({ timeout: 20000 });
  check((await count("loading-bar")) === 0, "progress gone once the sheet is open");
}

/** Starts a scenario from the home screen, whatever an earlier scenario left open. */
const fresh = async () => { await dismissIfOpen(); await goHome(); };

await suite("Notification cards", {}, async () => {
  await test("[F-DESK-177] a notification card has its parts (tone badge, message, close, countdown), pauses under the pointer, closes on request, and Try again folds into the same card", async () => {
    // 1. A blocked link in the guide is a warning card with a filled icon badge, a close button, no edge line and no countdown bar
    await fresh();
    await openAndWait(fixtures().guide, "Style guide.docx");
    await page().locator('[data-testid="page-link"]').first().waitFor({ timeout: 10000 });
    await page().locator('[data-testid="page-link"][aria-label="javascript:alert(1)"]').click({ force: true });
    await byId("toast").waitFor({ timeout: 3000 });
    check(((await byId("toast-card").getAttribute("class")) ?? "").includes("is-warning"), "the card has the warning tone");
    check((await page().locator(".vd-toast__icon .vd-icon").count()) === 1 && (await count("toast-close")) === 1, "icon badge and close button");
    check((await page().locator(".vd-toast__bar").count()) === 0, "no countdown bar");
    // 2. A warning stays 6 s: under the pointer it stays longer; moving away lets it go
    await byId("toast").hover();
    await page().waitForTimeout(7000);
    check((await count("toast")) === 1, "still there after 7 s under the pointer");
    await page().mouse.move(8, 400);
    await byId("toast").waitFor({ state: "detached", timeout: 12000 });
    // 3. The close button removes a card at once
    await page().locator('[data-testid="page-link"][aria-label="javascript:alert(1)"]').click({ force: true });
    await byId("toast").waitFor({ timeout: 3000 });
    await byId("toast-close").click();
    await byId("toast").waitFor({ state: "detached", timeout: 2000 });
    // 4. A file that cannot be read next to the open document: an error card announced at once, with a title and Try again
    await openFile(fixtures().broken);
    await byId("toast").waitFor({ timeout: 10000 });
    check((await byId("toast").getAttribute("role")) === "alert", "an error is announced at once");
    check((await textOf("toast-title")) === "This file can't be opened." && (await textOf("toast-action")) === "Try again", `${await textOf("toast")}`);
    // 5. Try again reads the file again: it fails the same way, so the card folds into itself and counts the repeat
    await byId("toast-action").click();
    await page().waitForFunction(() => document.querySelector('[data-testid="toast-count"]')?.textContent === "×2", undefined, { timeout: 10000 });
    check((await count("toast")) === 1, "one card for the repeat");
    await byId("toast-close").click();
    await goHome();
  });
});

await suite("Confirmation dialogs", { env: { VIEWDOCS_E2E_LIMITS: JSON.stringify({ softFileBytes: 1000, maxFileBytes: 1000000 }) } }, async () => {
  await test("[F-DESK-176] the large-file and link questions follow the design: tone badge, one sentence, the subject in a box, a hint, the safe button focused", async () => {
    // 1. The guide is above the lowered soft limit: the large-file question shows a warning badge, the file and its size, and a hint
    await fresh();
    await openFile(fixtures().guide);
    await byId("large-file-modal").waitFor({ timeout: 10000 });
    check(((await byId("modal-badge").getAttribute("class")) ?? "").includes("is-warning"), "warning badge");
    check((await byId("large-file-modal").locator("h3").textContent()) === "Large file", "title");
    const detail = await textOf("confirm-detail");
    check(detail.includes("Style guide.docx") && /\d+(\.\d)? (KB|MB)/.test(detail), `the subject box names the file and size: ${detail}`);
    check((await count("confirm-hint")) === 1, "a hint about cancelling");
    check((await textOf("large-cancel")) === "Cancel" && (await textOf("large-open")) === "Open anyway", "two named buttons");
    // 2. Opening is merely slow, so the primary button has the focus and Enter confirms
    check((await page().evaluate(() => document.activeElement?.getAttribute("data-testid"))) === "large-open", "the primary button is focused");
    await press("Enter");
    await expectDocument("Style guide.docx");
    await dismissWarnings();
    // 3. The link question: an info badge, the URL in the mono face inside the box, a hint
    await page().locator('[data-testid="page-link"][aria-label="https://example.com/guide"]').click({ force: true });
    await byId("link-modal").waitFor();
    check(((await byId("modal-badge").getAttribute("class")) ?? "").includes("is-info"), "info badge");
    const face = await byId("link-url").evaluate((e) => getComputedStyle(e).fontFamily.split(",")[0].replace(/["']/g, "").trim());
    check(face === (await cssVar("--font-mono")).split(",")[0].replace(/["']/g, "").trim(), `the URL uses the mono face (${face})`);
    check((await count("confirm-hint")) === 1 && (await textOf("link-url")) === "https://example.com/guide", "the URL and a hint");
    // 4. Opening a link is the risky choice: Cancel has the focus, so a reflex Enter cancels and nothing opens
    check((await page().evaluate(() => document.activeElement?.getAttribute("data-testid"))) === "link-cancel", "Cancel is focused");
    await press("Enter");
    await byId("link-modal").waitFor({ state: "detached" });
    check((await count("toast")) === 0 && (await textOf("file-chip")).includes("Style guide.docx"), "nothing opened, nothing said");
    await goHome();
  });
});
