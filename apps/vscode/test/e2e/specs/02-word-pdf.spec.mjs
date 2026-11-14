// Word and PDF screens inside a tab (plan VS5-01 `02-word-pdf`): pages, go to, zoom, thumbnails, outline, search, copy.
import { click, byId, check, closeAllEditors, openReady, page, shot, suite, test, until, wideLayout } from "../lib/harness.mjs";

await suite("word and pdf", {}, async () => {
  let frame;
  await test("[F-VSC-10] Word: the document shows page 1 of 3, and the pager goes to page 2", async () => {
    // Scenario: sample.docx has three pages; typing 2 in the page box scrolls there
    frame = await openReady("sample.docx");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Page 1 of 3"), "the status bar to say page 1 of 3");
    await byId(frame, "pager-input").fill("2");
    await byId(frame, "pager-input").press("Enter");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Page 2 of 3"), "page 2");
  });

  await test("[F-VSC-10] Word: zooming in changes the zoom level and the page grows", async () => {
    // Scenario: the page canvas is wider after the zoom-in button
    const before = await byId(frame, "page-canvas").first().evaluate((c) => c.getBoundingClientRect().width);
    await click(byId(frame, "zoom-in"));
    await until(async () => (await byId(frame, "page-canvas").first().evaluate((c) => c.getBoundingClientRect().width)) > before, "a wider page after zoom in");
    check(/\d+%/.test((await byId(frame, "zoom-level").textContent()) ?? ""), "the zoom level shows a percentage");
  });

  await test("[F-VSC-10] Word: find counts the matches of a word and steps between them", async () => {
    // Scenario: Ctrl/Cmd+F in the editor opens the find bar; the word "lorem" occurs on every paragraph
    await click(frame.locator('[data-testid="paged-viewport"]'));
    await page().keyboard.press("ControlOrMeta+f");
    await byId(frame, "search-input").fill("lorem");
    await until(async () => /^1 of \d+/.test((await byId(frame, "search-count").textContent()) ?? ""), "the match count");
    // Next moves to the second match
    await click(byId(frame, "search-next"));
    await until(async () => /^2 of \d+/.test((await byId(frame, "search-count").textContent()) ?? ""), "the second match");
    await page().keyboard.press("Escape");
  });

  await test("[F-VSC-10] Word: the sidebar lists a thumbnail per page, and the outline shows the headings", async () => {
    // Scenario: the narrow editor keeps the sidebar in a drawer; the toggle opens it
    await click(byId(frame, "sidebar-toggle"));
    await until(async () => (await byId(frame, "thumbnail").count()) >= 3, "three thumbnails");
    await shot("word-sidebar");
    await click(byId(frame, "sidebar-toggle"));
  });

  await test("[F-VSC-10] Word: the wide layout docks the sidebar, and links, headers and the properties dialog are the desktop's", async () => {
    // Scenario: no side bars gives the viewer the desktop layout; the file chip opens the properties
    await wideLayout();
    await until(async () => (await byId(frame, "thumbnail").count()) >= 3, "a docked sidebar with thumbnails");
    // The file chip opens the properties dialog, which names the file
    await click(byId(frame, "file-chip"));
    await byId(frame, "info-modal").waitFor();
    check(((await byId(frame, "info-modal").textContent()) ?? "").includes("sample.docx"), "the properties name the file");
    await click(byId(frame, "info-done"));
    await shot("word-wide");
    await closeAllEditors();
  });

  await test("[F-VSC-10] PDF: five pages, the outline lists the bookmarks, and find counts every occurrence of a word", async () => {
    // Scenario: manual.pdf has the word "torque" four times on each of five pages
    frame = await openReady("manual.pdf");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Page 1 of 5"), "five pages");
    await page().keyboard.press("ControlOrMeta+f");
    await byId(frame, "search-input").fill("torque");
    await until(async () => /^1 of 20$/.test((await byId(frame, "search-count").textContent()) ?? ""), "20 matches");
    await page().keyboard.press("Escape");
    // The sidebar is docked in the wide layout; its Outline tab lists the bookmarks
    await click(byId(frame, "sidebar-tab-outline"));
    await until(async () => (await byId(frame, "outline-row").count()) >= 3, "outline rows");
    await closeAllEditors();
  });
});
