// PowerPoint presentations: thumbnails, the slide fitted to the window, navigation, notes, the slide grid, search, zoom,
// links, and the full-window slide show with its controls, keys, hidden slides, click steps and auto-advance.
import { byId, check, count, dismissIfOpen, expectPage, fixtures, fullscreenRequests, goHome, openAndWait, page, pagerValue, press, search, stubFullscreen, suite, test, textOf } from "../lib/harness.mjs";

const NOTES_1 = "Open with the customer problem, then show the demo. Keep this slide under two minutes.";
const NOTES_3 = "The chart shows the quarterly trend; mention the table first.";
const statusText = () => textOf("status-left");
const showCount = () => textOf("show-count");
const expectShow = (text) => page().waitForFunction((t) => document.querySelector('[data-testid="show-count"]')?.textContent === t, text, { timeout: 8000 });
const zoom = async () => Number(await byId("paged-viewport").getAttribute("data-zoom"));

await suite("PowerPoint", {}, async () => {
  await test("[F-DESK-65] opens a presentation: slide thumbnails (hidden one marked), a slide fitted to the window, Present, collapsed notes", async () => {
    // 1. A window that records full-screen requests, then open the deck
    await stubFullscreen();
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    // 2. Three thumbnails; only the hidden slide carries the eye-off mark
    check((await count("thumbnail")) === 3, "three slide thumbnails");
    check((await byId("thumbnail").nth(1).locator("svg").count()) === 1 && (await byId("thumbnail").first().locator("svg").count()) === 0, "only the hidden slide has the eye-off mark");
    check((await statusText()) === "Slide 1 of 3", "status");
    check((await pagerValue()) === "1" && (await page().locator(".vd-pager__total").textContent()).trim() === "/ 3", "pager");
    check((await textOf("zoom-level")).includes("Fit page"), "fitted to the window");
    // One slide at a time: a single page frame, with pixels
    check((await count("page-frame")) === 1, "one slide shown");
    check((await count("present-button")) === 1 && (await count("fullscreen-button")) === 0, "Present replaces Full screen");
    check((await count("sidebar")) === 1 && (await count("sidebar-tab-outline")) === 0, "thumbnails sidebar without tabs");
    check((await count("notes-body")) === 0 && (await byId("notes-toggle").getAttribute("aria-expanded")) === "false", "notes collapsed by default");
  }, { setup: true });

  await test("[F-DESK-66] slides can be navigated with the pager, thumbnails and keys, including the hidden one", async () => {
    // 1. The pager buttons and a thumbnail change the slide, and the status line follows
    await byId("pager-next").click();
    await expectPage(2);
    check((await statusText()) === "Slide 2 of 3", "status follows");
    await byId("thumbnail").nth(2).click();
    await expectPage(3);
    await byId("pager-previous").click();
    await expectPage(2);
    // Keys: Arrow keys, PgUp/PgDn, Home/End
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    // 2. With the keys the arrows page too, and the ends stay put
    await press("Home");
    await expectPage(1);
    await press("ArrowRight");
    await expectPage(2);
    await press("PageDown");
    await expectPage(3);
    await press("ArrowRight");
    await expectPage(3);
    await press("ArrowLeft");
    await expectPage(2);
    await press("End");
    await expectPage(3);
    await press("PageUp");
    await expectPage(2);
    check((await byId("thumbnail").nth(1).getAttribute("aria-current")) === "true", "the current thumbnail follows");
    // Typed number and Go to
    // 3. A typed number and Go to jump straight to a slide
    await byId("pager-input").fill("1");
    await press("Enter");
    await expectPage(1);
    await press("ControlOrMeta+g");
    check((await byId("goto-input").getAttribute("placeholder")) === "Slide number", "slide placeholder");
    await byId("goto-input").fill("3");
    await press("Enter");
    await expectPage(3);
    await press("Home");
  });

  await test("[F-DESK-67] speaker notes: collapsed by default, toggled with N and the More menu, per slide, read-only", async () => {
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    // 1. N opens the notes of slide 1
    await press("n");
    await byId("notes-body").waitFor();
    check((await textOf("notes-body")) === NOTES_1, `notes of slide 1: ${await textOf("notes-body")}`);
    // Slide 2 has no notes; slide 3 has its own
    // 2. Each slide has its own notes (none on slide 2), and the panel is read-only
    await press("ArrowRight");
    await page().waitForFunction(() => document.querySelector('[data-testid="notes-body"]').textContent === "No notes for this slide.");
    await press("ArrowRight");
    await page().waitForFunction((n) => document.querySelector('[data-testid="notes-body"]').textContent === n, NOTES_3);
    check((await page().locator('[data-testid="notes-panel"] input, [data-testid="notes-panel"] textarea, [data-testid="notes-panel"] [contenteditable]').count()) === 0, "notes cannot be edited");
    // The toggle button and the More menu do the same as the key
    await byId("notes-toggle").click();
    await byId("notes-body").waitFor({ state: "detached" });
    await byId("more-button").click();
    check((await textOf("more-notes")).includes("Off"), "More shows the notes state");
    await byId("more-notes").click();
    await byId("notes-body").waitFor();
    await press("n");
    await byId("notes-body").waitFor({ state: "detached" });
    await press("Home");
  });

  await test("[F-DESK-68] the slide grid (G) shows every slide, marks the current one, and picking a slide returns to it; Esc and More work too", async () => {
    // 1. G opens the grid: every slide, the current one selected; picking one goes there
    await press("g");
    await byId("slide-grid").waitFor();
    check((await count("slide-grid-item")) === 3, "three slides in the grid");
    check((await byId("slide-grid-item").first().getAttribute("aria-selected")) === "true", "the current slide is selected");
    await byId("slide-grid-item").nth(2).click();
    await byId("slide-grid").waitFor({ state: "detached" });
    await expectPage(3);
    // G again, then Escape closes it without changing the slide
    await press("g");
    await byId("slide-grid").waitFor();
    await press("Escape");
    await byId("slide-grid").waitFor({ state: "detached" });
    await expectPage(3);
    // The More menu has the same switch
    // 3. The More menu has the same switch
    await byId("more-button").click();
    await byId("more-slide-grid").click();
    await byId("slide-grid").waitFor();
    await byId("slide-grid-item").first().click();
    await expectPage(1);
  });

  await test("[F-DESK-69] search finds text on slides (including the hidden one), marks it, and moves to its slide", async () => {
    // 1. A word on slide 1 is found and marked
    await search("Welcome");
    check((await textOf("search-count")) === "1 of 1", "one match");
    await byId("search-hit-current").first().waitFor();
    // 2. Text on the hidden slide and in a table cell is found, and the view moves to that slide
    await search("Hidden", "^1 of 1$");
    await expectPage(2);
    await search("r1c1", "^1 of 1$");
    await expectPage(3);
    // 3. No match says so; Escape clears the marks
    await search("zzzz", "No results");
    await byId("search-input").press("Escape");
    await byId("search-bar").waitFor({ state: "detached" });
    check((await count("search-hit-current")) === 0, "marks cleared");
    await press("Home");
    await expectPage(1);
  });

  await test("[F-DESK-70] zoom and fit: the slide starts fitted to the page, zooming in lets it scroll, fit page restores it", async () => {
    // 1. Note the fitted zoom, then zoom in: the slide grows past the window and scrolls
    const fit = await zoom();
    await byId("zoom-in").click();
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) > z, fit);
    await byId("zoom-in").click();
    await byId("zoom-in").click();
    check((await byId("paged-viewport").evaluate((e) => e.scrollHeight > e.clientHeight)), "a zoomed slide scrolls");
    // 2. Fit page restores the fitted zoom
    await press("ControlOrMeta+2");
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit page"));
    // The fitted zoom is recomputed from the viewport once the scrollbars are gone again
    await page().waitForFunction((z) => Math.abs(Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) - z) < 0.01, fit, { timeout: 5000 });
    // 3. The fit dropdown offers Fit width as well
    await byId("fit-dropdown").click();
    await byId("choice-fit-width").click();
    await page().waitForFunction(() => document.querySelector('[data-testid="zoom-level"]').textContent.includes("Fit width"));
    await press("ControlOrMeta+2");
  });

  await test("[F-DESK-71] a hyperlink on a slide asks before opening, like any external link", async () => {
    // 1. The slide has a link region with a web address
    await page().locator('[data-testid="page-link"]').first().waitFor({ timeout: 10000 });
    const url = await page().locator('[data-testid="page-link"]').first().getAttribute("aria-label");
    check(/^https?:/.test(url), `the link target is a web address (${url})`);
    // 2. Clicking it asks first and shows the same address
    await page().locator('[data-testid="page-link"]').first().click({ force: true });
    await byId("link-modal").waitFor();
    check((await textOf("link-url")) === url, "the dialog shows the same URL");
    await byId("link-cancel").click();
    await byId("link-modal").waitFor({ state: "detached" });
  });

  await test("[F-DESK-72] Present starts a full-window show with the slide drawn by the engine and asks the window for full screen", async () => {
    // 1. Present opens the show on slide 1
    await byId("present-button").click();
    await byId("slideshow").waitFor();
    await expectShow("1 / 3");
    // The show covers the whole window (no top bar, no sidebar), the stage is black, the slide has pixels
    const box = await byId("show-root").boundingBox();
    const win = await page().evaluate(() => [window.innerWidth, window.innerHeight]);
    check(Math.abs(box.width - win[0]) < 2 && Math.abs(box.height - win[1]) < 2, "the show fills the window");
    // 2. The stage is black and the engine drew the slide
    const bg = await byId("slideshow").evaluate((e) => getComputedStyle(e).backgroundColor);
    check(bg === "rgb(0, 0, 0)", `black stage (${bg})`);
    await page().waitForFunction(() => { const c = document.querySelector('[data-testid="show-canvas"]'); return c && c.width > 100 && c.getContext("2d").getImageData(c.width / 2, c.height / 3, 1, 1).data[3] === 255; }, undefined, { timeout: 8000 });
    check(JSON.stringify(await fullscreenRequests()) === "[true]", `full screen requested: ${JSON.stringify(await fullscreenRequests())}`);
    // 3. Leaving gives full screen back
    await byId("show-exit").click();
    await byId("slideshow").waitFor({ state: "detached" });
    check(JSON.stringify(await fullscreenRequests()) === "[true,false]", "full screen released when the show ends");
  });

  await test("[F-DESK-73] in the show, click steps stay on the slide, hidden slides are skipped, and the show ends after the last slide", async () => {
    await byId("present-button").click();
    await expectShow("1 / 3");
    // Slide 1 has two click steps (animations): the first two presses stay on the slide
    await press("ArrowRight");
    await page().waitForTimeout(300);
    check((await showCount()) === "1 / 3", "first click is an animation step");
    await press("ArrowRight");
    await page().waitForTimeout(300);
    check((await showCount()) === "1 / 3", "second click is the second step");
    // The third press moves on and skips the hidden slide 2
    await press("ArrowRight");
    await expectShow("3 / 3");
    await press("ArrowLeft");
    await expectShow("1 / 3");
    await press("End");
    await expectShow("3 / 3");
    await press("Home");
    await expectShow("1 / 3");
    // Past the last slide the show ends by itself and the normal view is back
    await press("End");
    await expectShow("3 / 3");
    await press("ArrowRight");
    await byId("slideshow").waitFor({ state: "detached" });
    await byId("viewer-shell").waitFor();
  });

  await test("[F-DESK-74] every advance and retreat key works in the show, a click on the stage advances, and Escape leaves", async () => {
    // 1. Start the show from the last slide
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("End");
    await expectPage(3);
    await byId("present-button").click();
    // 2. Starting from slide 3 (no click steps) every "previous" key leaves slide 3
    await expectShow("3 / 3");
    for (const key of ["PageUp", "ArrowUp", "Backspace", "ArrowLeft"]) {
      await press("End");
      await expectShow("3 / 3");
      await press(key);
      await page().waitForFunction(() => document.querySelector('[data-testid="show-count"]').textContent !== "3 / 3", undefined, { timeout: 5000 });
    }
    // 3. The control bar buttons: next goes forward one step; previous goes back
    await press("Home");
    await expectShow("1 / 3");
    await byId("show-next").click();
    await byId("show-next").click();
    await byId("show-next").click();
    await expectShow("3 / 3");
    await byId("show-previous").click();
    await expectShow("1 / 3");
    // 4. Space, Enter and PageDown advance like the arrow keys; a click on the stage too
    await press("Home");
    for (const key of ["Space", "Enter", "PageDown"]) {
      await press(key);
      await page().waitForTimeout(150);
    }
    await expectShow("3 / 3");
    await press("Home");
    await page().mouse.click(300, 300);
    await page().mouse.click(300, 300);
    await page().mouse.click(300, 300);
    await expectShow("3 / 3");
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
    check((await count("viewer-shell")) === 1, "back to the slide view");
  });

  await test("[F-DESK-75] the show starts from the current slide, F5 starts it too, and the controls fade after a pause and return on movement", async () => {
    await press("Home");
    await byId("pager-input").fill("3");
    await press("Enter");
    await expectPage(3);
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("F5");
    await byId("slideshow").waitFor();
    await expectShow("3 / 3");
    // After about 2.5 s without movement the bar and the cursor are hidden (design "Motion": auto-hiding controls)
    await page().mouse.move(400, 300);
    await page().mouse.move(402, 302);
    check(!(await byId("slideshow").getAttribute("class")).includes("is-idle"), "controls visible right after movement");
    await page().waitForFunction(() => document.querySelector('[data-testid="slideshow"]').classList.contains("is-idle"), undefined, { timeout: 6000 });
    // The bar fades over 150 ms (design "Motion"): look once the transition is over
    await page().waitForTimeout(400);
    const opacity = await byId("show-bar").evaluate((e) => getComputedStyle(e).opacity);
    check(opacity === "0", `bar hidden when idle (opacity ${opacity})`);
    await page().mouse.move(500, 400);
    await page().waitForFunction(() => !document.querySelector('[data-testid="slideshow"]').classList.contains("is-idle"));
    // Slide 3 has no timing: it stays put however long we wait
    await page().waitForTimeout(3500);
    check((await showCount()) === "3 / 3", "no auto-advance without a stored timing");
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
  });

  await test("[F-DESK-76] a slide with a stored advance time moves on by itself after its animations", async () => {
    // 1. Start the show on slide 1
    await press("Home");
    await expectPage(1);
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("F5");
    await expectShow("1 / 3");
    // Two clicks play the animations; the second step stores "advance after 3 s": the show then moves to slide 3 by itself
    // 2. Two clicks play the animations; the stored advance time then moves on by itself
    await press("ArrowRight");
    await page().waitForTimeout(250);
    await press("ArrowRight");
    await page().waitForFunction(() => document.querySelector('[data-testid="show-count"]')?.textContent === "3 / 3", undefined, { timeout: 8000 });
    await press("Escape");
    await byId("slideshow").waitFor({ state: "detached" });
  });

  await test("[F-DESK-77] the properties dialog counts slides and the sidebar toggles with F4", async () => {
    // 1. The properties dialog counts the slides
    await byId("file-chip").click();
    const text = await textOf("info-modal");
    check(text.includes("Slides") && text.includes("PPTX") && text.includes("3"), `properties: ${text.slice(0, 120)}`);
    await press("Escape");
    await byId("info-modal").waitFor({ state: "detached" });
    // 2. F4 hides and shows the thumbnails
    await press("F4");
    await byId("sidebar").waitFor({ state: "detached" });
    await press("F4");
    await byId("sidebar").waitFor();
    await dismissIfOpen();
    await goHome();
  });
});
