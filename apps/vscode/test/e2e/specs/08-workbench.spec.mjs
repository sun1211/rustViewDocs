// Workbench integration (plan VS5-01 `08-workbench`): commands from the palette, where they are hidden, menus, theme following, live settings, search across tabs.
import { byId, check, click, closeAllEditors, control, expectKind, fixturePath, openFile, openReady, page, paletteCommand, paletteHas, quickInputRows, quickOpen, setUserSettings, shot, suite, test, until } from "../lib/harness.mjs";

/** The theme the viewer shows (`data-theme` on its root). */
const viewerTheme = (frame) => frame.evaluate(() => document.documentElement.dataset.theme);

await suite("workbench", {}, async () => {
  let frame;
  await test("[F-VSC-15] every Doc Viewer command acts on the active editor: zoom, fit, find, go to, sidebar, outline, properties, shortcuts, palette, reload", async () => {
    // Scenario: the palette runs each command; the viewer's own state shows the effect
    frame = await openReady("sample.docx");
    await expectKind("sample.docx", "word");
    const zoom = async () => (await byId(frame, "zoom-level").textContent()) ?? "";
    /** Runs a command, waits for its effect, and leaves the viewer with the focus for the next one. */
    const run = async (title, effect, cleanup) => {
      // The palette is how a person reaches the command; the effect is read from the viewer itself
      await paletteCommand(title);
      await until(effect, `the effect of "${title}"`, 10000);
      if (cleanup) await cleanup();
      await click(frame.locator('[data-testid="paged-viewport"]'));
    };
    const before = await zoom();
    await run("Doc Viewer: Zoom In", async () => (await zoom()) !== before);
    await run("Doc Viewer: Zoom Out", async () => /\d+%/.test(await zoom()));
    await run("Doc Viewer: Actual Size", async () => (await zoom()).includes("100%"));
    await run("Doc Viewer: Fit Page", async () => (await zoom()).toLowerCase().includes("page"));
    await run("Doc Viewer: Fit Width", async () => (await zoom()).toLowerCase().includes("width"));
    await run("Doc Viewer: Find", async () => (await byId(frame, "search-bar").count()) > 0, () => page().keyboard.press("Escape"));
    await run("Doc Viewer: Go to Page", async () => (await byId(frame, "goto-popover").count()) > 0, () => page().keyboard.press("Escape"));
    await run("Doc Viewer: Toggle Sidebar", async () => (await byId(frame, "sidebar").count()) > 0, () => paletteCommand("Doc Viewer: Toggle Sidebar"));
    await run("Doc Viewer: Show Outline", async () => (await byId(frame, "sidebar-tab-outline").getAttribute("aria-selected").catch(() => "")) === "true", () => paletteCommand("Doc Viewer: Toggle Sidebar"));
    await run("Doc Viewer: Document Properties", async () => (await byId(frame, "info-modal").count()) > 0, () => page().keyboard.press("Escape"));
    await run("Doc Viewer: Keyboard Shortcuts", async () => (await byId(frame, "shortcuts-modal").count()) > 0, () => page().keyboard.press("Escape"));
    await run("Doc Viewer: Open Document Palette", async () => (await byId(frame, "palette").count()) > 0, () => page().keyboard.press("Escape"));
    // Reload re-reads the file: the document is still there afterwards, and nothing failed
    await paletteCommand("Doc Viewer: Reload from Disk");
    await page().waitForTimeout(800);
    check((await byId(frame, "paged-viewport").count()) > 0, "the document went away after Reload");
    check((await byId(frame, "toast-card").count()) === 0, "Reload raised an error");
  });

  await test("[F-VSC-15] the viewer's commands are offered only where they make sense: not in a text editor, and the slide show only for slides", async () => {
    // Scenario: a text editor is active; then a Word tab; then slides
    await closeAllEditors();
    await quickOpen("notes.md");
    await until(async () => (await page().locator(".editor-instance .monaco-editor").count()) > 0, "the text editor");
    check(!(await paletteHas("Doc Viewer: Zoom In")), "Zoom In is offered in a text editor");
    check(!(await paletteHas("Doc Viewer: Find")), "Find is offered in a text editor");
    // The host commands are always there
    check(await paletteHas("Doc Viewer: Open File"), "Open File is missing");
    check(await paletteHas("Doc Viewer: Show Logs"), "Show Logs is missing");
    check(await paletteHas("Doc Viewer: Search Open Documents") === false, "Search Open Documents is offered with no ViewDocs editor open");
    await closeAllEditors();
    // A Word document: the viewer commands appear and the slide show does not
    await openReady("sample.docx");
    await expectKind("sample.docx", "word");
    check(await paletteHas("Doc Viewer: Zoom In"), "Zoom In is missing in a ViewDocs editor");
    check(!(await paletteHas("Doc Viewer: Start Slide Show")), "Start Slide Show is offered for a Word document");
    await closeAllEditors();
    const deck = await openReady("deck.pptx");
    await expectKind("deck.pptx", "slides");
    check(await paletteHas("Doc Viewer: Start Slide Show"), "Start Slide Show is missing for slides");
    check(deck !== undefined, "no frame");
    await closeAllEditors();
  });

  await test("[F-VSC-17] the explorer menu command opens a selection with Doc Viewer, and the editor title actions drive the viewer", async () => {
    // Scenario: the explorer's menu command opens a selection in ViewDocs (the context menu itself is native on macOS and cannot be clicked, so the
    // menu's command is run with the arguments the menu passes; the menu entry and its `when` clause are checked by the manifest test)
    await control("explorerOpen", { paths: [fixturePath("budget.xlsx"), fixturePath("deck.pptx")] });
    await expectKind("budget.xlsx", "sheet");
    await expectKind("deck.pptx", "slides");
    await openFile("budget.xlsx");
    await expectKind("budget.xlsx", "sheet");
    // The editor title shows the viewer's actions while a ViewDocs editor is active
    const actions = await page().locator(".editor-actions .action-label").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
    for (const label of ["Find", "Zoom Out", "Zoom In", "Reopen with Text Editor"]) check(actions.some((a) => a.includes(label)), `the editor title has no "${label}" action (it has: ${actions.join(", ")})`);
    check(!actions.some((a) => a.includes("Start Slide Show")), "the slide show action shows for a sheet");
    await shot("workbench-title-actions");
    await closeAllEditors();
  });

  await test("[F-VSC-22] Search Open Documents finds words across tabs, and choosing a hit opens that tab's find bar at it", async () => {
    // Scenario: two documents are open; "torque" occurs in the PDF only
    await openReady("sample.docx");
    await openReady("manual.pdf");
    await expectKind("manual.pdf", "pdf");
    await paletteCommand("Doc Viewer: Search Open Documents");
    // The quick pick takes the palette's place; typing goes into it once it is there
    await page().waitForTimeout(600);
    await page().keyboard.type("torque");
    await until(async () => (await quickInputRows()).some((r) => r.includes("manual.pdf")), "a hit from the PDF", 25000);
    const rows = (await quickInputRows()).join("\n");
    check(!rows.includes("sample.docx"), "a document without the word showed up");
    // The list completes by itself once the documents are read: the "still reading" title goes away
    await until(async () => (await page().locator(".quick-input-title").evaluateAll((els) => els.map((e) => e.textContent ?? "").join(" "))).includes("Still reading") === false, "the reading notice to clear", 20000);
    await shot("workbench-search-open-documents");
    await page().keyboard.press("Enter");
    // The PDF's tab is in front, with its find bar open on the word
    const pdf = await expectPdfFrame();
    await byId(pdf, "search-bar").waitFor({ timeout: 15000 });
    check(((await byId(pdf, "search-input").inputValue()) ?? "").length > 0, "the find bar is empty");
    await closeAllEditors();

    /** The frame of the PDF tab. */
    async function expectPdfFrame() {
      const { frameShowing } = await import("../lib/harness.mjs");
      return frameShowing("manual.pdf");
    }
  });
});

await suite("theme and settings", {}, async () => {
  await test("[F-VSC-09] the viewer follows VS Code's light, dark and high-contrast themes, and a pinned theme wins and applies live [F-VSC-19]", async () => {
    // Scenario: change the colour theme in the settings file (VS Code applies it live), then pin the viewer
    const frame = await openReady("sample.docx");
    setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
    await until(async () => (await viewerTheme(frame)) === "dark", "the dark theme");
    setUserSettings({ "workbench.colorTheme": "Default Light Modern" });
    await until(async () => (await viewerTheme(frame)) === "light", "the light theme");
    await shot("theme-light");
    // The two high-contrast themes keep their dark or light base and add the high-contrast outlines
    setUserSettings({ "workbench.colorTheme": "Default High Contrast" });
    await until(async () => (await viewerTheme(frame)) === "dark" && (await frame.evaluate(() => document.body.classList.contains("vd-hc"))), "the high-contrast theme with its outline class");
    await shot("theme-high-contrast");
    setUserSettings({ "workbench.colorTheme": "Default High Contrast Light" });
    await until(async () => (await viewerTheme(frame)) === "light" && (await frame.evaluate(() => document.body.classList.contains("vd-hc"))), "the light high-contrast theme");
    // A pinned theme wins over VS Code's, live, in the open editor
    setUserSettings({ "workbench.colorTheme": "Default Light Modern", "docViewer.theme": "dark" });
    await until(async () => (await viewerTheme(frame)) === "dark", "the pinned dark theme over a light VS Code");
    setUserSettings({ "docViewer.theme": "followVSCode" });
    await until(async () => (await viewerTheme(frame)) === "light", "following VS Code again");
    setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
    await until(async () => (await viewerTheme(frame)) === "dark", "dark again");
    await closeAllEditors();
  });
});
