// The app shell: home screen, drag and drop, every supported file type, launch arguments, the window title, recent files,
// settings that survive a restart, several open documents, size limits, damaged files and engine recovery.
import { copyFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { app, byId, check, count, cycleMore, dismissIfOpen, expectDocument, expectPage, fixtures, fullscreenRequests, goHome, launch, openAndWait, openFile, page, press, quit, relaunch, stubFullscreen, suite, test, textOf } from "../lib/harness.mjs";

const title = () => app().evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].getTitle());

await suite("App shell", {}, async () => {
  await test("[F-DESK-01] the home screen has the drop zone, the three formats, an Open button and nothing else", async () => {
    // The home screen is a quiet drop zone (design "HomeScreen"): no promos, no cloud, no recent list on first run
    await byId("empty-state").waitFor();
    check((await textOf("open-file-button")).includes("Open file"), "open button");
    check((await page().locator(".vd-formats").textContent()).replace(/\s/g, "").includes("WordExcelPowerPoint"), "three formats");
    check((await count("recent-list")) === 0, "no recent files on first run");
    // The top bar of the home screen holds only the app name (no document tools)
    check((await count("pager-input")) + (await count("more-button")) + (await count("search-toggle")) === 0, "no document tools on home");
    const text = (await byId("app").textContent()).toLowerCase();
    for (const banned of ["upgrade", "cloud", "sign in", "premium", "assistant", "share"]) check(!text.includes(banned), `no "${banned}" copy`);
    check((await title()) === "ViewDocs", `window title ${await title()}`);
  });

  await test("[F-DESK-02] dragging files over the window highlights the drop zone and leaving removes it", async () => {
    // A synthetic drag with a file in its data transfer is what the page sees from the OS
    const drag = (type) => page().evaluate((t) => {
      const dt = new DataTransfer();
      dt.items.add(new File(["x"], "a.docx"));
      document.querySelector('[data-testid="app"]').dispatchEvent(new DragEvent(t, { dataTransfer: dt, bubbles: true, cancelable: true }));
    }, type);
    // 1. A drag with a file highlights the drop zone and changes its hint
    await drag("dragenter");
    await page().waitForSelector(".vd-drop.is-over");
    check((await page().locator(".vd-drop").textContent()).includes("Release to open"), "hint changes");
    // 2. Leaving the window removes the highlight
    await drag("dragleave");
    await page().waitForSelector(".vd-drop.is-over", { state: "detached" });
    // A drag that carries text (not files) is ignored
    await page().evaluate(() => {
      const dt = new DataTransfer();
      dt.setData("text/plain", "hello");
      document.querySelector('[data-testid="app"]').dispatchEvent(new DragEvent("dragenter", { dataTransfer: dt, bubbles: true, cancelable: true }));
    });
    check((await page().locator(".vd-drop.is-over").count()) === 0, "text drags do not highlight");
  });

  await test("[F-DESK-03] dropping a file opens it, and a drop over an open document shows the veil first", async () => {
    // The Chrome DevTools protocol can drop real files (with paths) into the window, like a file manager does
    const cdp = await page().context().newCDPSession(page());
    const drop = async (path) => {
      for (const type of ["dragEnter", "dragOver", "drop"]) await cdp.send("Input.dispatchDragEvent", { type, x: 640, y: 420, data: { items: [], files: [path], dragOperationsMask: 1 } });
    };
    await drop(fixtures().report);
    await expectDocument("Quarterly report.docx");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    // Dropping a second file while one is open opens it as well (the veil shows during the drag)
    await cdp.send("Input.dispatchDragEvent", { type: "dragEnter", x: 640, y: 420, data: { items: [], files: [fixtures().text], dragOperationsMask: 1 } });
    await byId("drop-veil").waitFor({ timeout: 3000 });
    await cdp.send("Input.dispatchDragEvent", { type: "drop", x: 640, y: 420, data: { items: [], files: [fixtures().text], dragOperationsMask: 1 } });
    await expectDocument("Notes.txt");
    await byId("drop-veil").waitFor({ state: "detached", timeout: 3000 });
    // Files with an unsupported extension are filtered out by main before anything opens
    await drop(join(fixtures().text, "..", "does-not-exist.exe"));
    check((await textOf("file-chip")).includes("Notes.txt"), "an unsupported drop changes nothing");
    await goHome();
  });

  await test("[F-DESK-04] every supported text and data format opens in the right viewer", async () => {
    // Plain text, Markdown, HTML and RTF are Word-kind documents; CSV and TSV are sheets
    const word = [["text", "Notes.txt"], ["markdown", "Readme.md"], ["html", "Page.html"], ["rtf", "Memo.rtf"]];
    for (const [key, name] of word) {
      await openFile(fixtures()[key]);
      await expectDocument(name);
      await byId("page-canvas").first().waitFor({ timeout: 20000 });
      check((await count("pager-input")) === 1, `${name} shows a pager (Word kind)`);
      await goHome();
    }
    // 2. Delimited text opens as a sheet: the cell bar shows and the pager does not
    for (const [key, name] of [["csv", "Data.csv"], ["tsv", "Data.tsv"]]) {
      await openFile(fixtures()[key]);
      await expectDocument(name);
      await byId("sheet-canvas").waitFor({ timeout: 20000 });
      check((await count("cell-address")) === 1 && (await count("pager-input")) === 0, `${name} shows the cell bar (sheet kind)`);
      await goHome();
    }
  });

  await test("[F-DESK-05] a file is routed by its content, not its extension", async () => {
    // A workbook saved with a .docx name still opens as a sheet (format detection reads the package)
    await openFile(fixtures().renamed);
    await expectDocument("Actually a workbook.docx");
    await byId("sheet-canvas").waitFor({ timeout: 20000 });
    check((await count("cell-address")) === 1, "opened as a sheet");
    await goHome();
  });

  await test("[F-DESK-06] the window title follows the open document", async () => {
    // "<name> – ViewDocs" while a document is shown, "ViewDocs" on the home screen
    await openAndWait(fixtures().report, "Quarterly report.docx");
    check((await title()) === "Quarterly report.docx – ViewDocs", `title ${await title()}`);
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    check((await title()) === "Budget 2026.xlsx – ViewDocs", `title ${await title()}`);
    await goHome();
    check((await title()) === "ViewDocs", "title back to the app name");
  });

  await test("[F-DESK-07] several documents can be open: switch from the properties dialog, and closing one selects the tab that slides into its place", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    // The properties dialog lists the other open files
    await byId("file-chip").click();
    const others = await byId("open-file-item").allTextContents();
    check(others.length === 2 && others.some((t) => t.includes("Quarterly")) && others.some((t) => t.includes("Budget")), `other files: ${others}`);
    await byId("open-file-item").filter({ hasText: "Quarterly" }).click();
    await expectDocument("Quarterly report.docx");
    check((await count("pager-input")) === 1, "back in the Word screen");
    // Closing the active document selects the tab that slides into its place: Quarterly was first, so its right neighbour (Budget) takes over
    await byId("file-chip").click();
    await byId("info-close-file").click();
    await page().waitForTimeout(300);
    check((await textOf("file-chip")).includes("Budget 2026.xlsx"), `the neighbour took over: ${await textOf("file-chip")}`);
    await goHome();
  });

  await test("[F-DESK-08] opening a file that was already open again does not break the view", async () => {
    // The same file opened twice is two documents with their own state (they have separate ids)
    // 1. Open the file and read to page 3
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await byId("pager-input").fill("3");
    await press("Enter");
    await expectPage(3);
    // 2. Opening the same file again gives a second document that starts at page 1
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await expectPage(1);
    await goHome();
  });

  await test("[F-DESK-09] the home screen lists recent files newest first (five at most), reopens one, and clears the list", async () => {
    // 1. Open six files one after the other (the list keeps five)
    for (const [key, name, sel] of [["report", "Quarterly report.docx", "page-canvas"], ["budget", "Budget 2026.xlsx", "sheet-canvas"], ["deck", "Pitch deck.pptx", "page-canvas"], ["text", "Notes.txt", "page-canvas"], ["csv", "Data.csv", "sheet-canvas"], ["markdown", "Readme.md", "page-canvas"]]) {
      await openAndWait(fixtures()[key], name, sel);
    }
    await goHome();
    // 2. On the home screen the five newest are listed, newest first, with a relative date
    const names = await byId("recent-item").allTextContents();
    check(names.length === 5, `${names.length} recent items (limit five)`);
    check(names[0].includes("Readme.md") && names[1].includes("Data.csv"), `newest first: ${names}`);
    check(!names.some((n) => n.includes("Quarterly")), "the oldest is dropped from the list");
    check(names[0].includes("Today"), "relative date label");
    // A recent file reopens through its token (the renderer never holds the path)
    await byId("recent-item").filter({ hasText: "Data.csv" }).click();
    await expectDocument("Data.csv");
    await goHome();
    // 3. Clearing the list removes it
    await byId("clear-recents").click();
    await byId("recent-list").waitFor({ state: "detached" });
  });

  await test("[F-DESK-10] a recent file whose file was deleted reports that it cannot be found", async () => {
    // A copy in the work folder is opened, closed and then deleted from disk
    const copy = join(fixtures().text, "..", "Temporary.txt");
    writeFileSync(copy, "short lived");
    await openAndWait(copy, "Temporary.txt");
    await goHome();
    rmSync(copy);
    await byId("recent-item").filter({ hasText: "Temporary.txt" }).click();
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-detail")).includes("can't be found"), `detail: ${await textOf("error-detail")}`);
    // "Choose another file" opens the picker; here the user cancels it, which leaves a clean home screen
    await app().evaluate(() => { process.env.VIEWDOCS_E2E_PICK = ""; });
    await byId("error-choose").click();
    await page().waitForTimeout(400);
    await byId("empty-state").waitFor();
  });

  await test("[F-DESK-11] a file the viewer cannot read shows one clear message per kind of problem", async () => {
    // Each damaged file gets the same headline and its own remediation line (design "ErrorState")
    const cases = [
      ["broken", /can't be opened|damaged/],
      ["empty", /can't be opened|damaged/],
      ["legacy", /old binary .* can't be opened here\. Save it in the current format/],
    ];
    for (const [key, expected] of cases) {
      await openFile(fixtures()[key]);
      // Wait for THIS file's message: the previous error may still be on screen for a moment
      await page().waitForFunction((re) => new RegExp(re).test(document.querySelector('[data-testid="error-detail"]')?.textContent ?? ""), expected.source, { timeout: 10000 }).catch(() => undefined);
      const detail = await textOf("error-detail");
      check(expected.test(detail), `${key}: ${detail}`);
      check((await textOf("error-state")).includes("This file can't be opened."), `${key} headline`);
    }
    // Try again opens the same (last) file once more and fails the same way
    await byId("error-retry").click();
    await page().waitForFunction(() => /old binary/.test(document.querySelector('[data-testid="error-detail"]')?.textContent ?? ""), undefined, { timeout: 10000 });
    // A good file clears the error
    await openAndWait(fixtures().text, "Notes.txt");
    check((await count("error-state")) === 0, "a good file clears the error");
    await goHome();
  });

  await test("[F-DESK-12] the engine process can crash and the app recovers", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // Kill the utility process that holds the engine and the open documents
    const pids = await app().evaluate(({ app: a }) => a.getAppMetrics().filter((m) => m.type === "Utility" && /ViewDocs|Node/.test(m.name ?? m.serviceName ?? "")).map((m) => m.pid));
    check(pids.length >= 1, `engine process found (${JSON.stringify(await app().evaluate(({ app: a }) => a.getAppMetrics().map((m) => [m.type, m.name])))})`);
    for (const pid of pids) process.kill(pid, "SIGKILL");
    // Main restarts the engine and reloads the window: the app is alive, on the home screen, and can open files again
    await page().waitForFunction(() => !document.querySelector('[data-testid="file-chip"]'), undefined, { timeout: 20000 });
    await byId("empty-state").waitFor({ timeout: 20000 });
    await openAndWait(fixtures().report, "Quarterly report.docx");
    check((await count("page-canvas")) >= 1, "renders after recovery");
    await goHome();
  });

  await test("[F-DESK-13] a file that changes on disk shows a banner; Reload shows the new content", async () => {
    // A copy of the report (8 pages) is opened, then overwritten with the 3-page review draft
    const live = join(fixtures().text, "..", "Live.docx");
    copyFileSync(fixtures().report, live);
    await openAndWait(live, "Live.docx");
    const before = await page().locator(".vd-pager__total").textContent();
    copyFileSync(fixtures().features, live);
    await byId("banner").waitFor({ timeout: 15000 });
    check((await textOf("banner")).includes("This file changed on disk."), "banner text");
    // Nothing is replaced silently (convention §11.4); Reload re-reads the file
    check((await page().locator(".vd-pager__total").textContent()) === before, "the view did not change by itself");
    await byId("banner-action").click();
    await page().waitForFunction((b) => document.querySelector(".vd-pager__total")?.textContent !== b, before, { timeout: 15000 });
    check((await count("banner")) === 0, "banner gone after reload");
    await goHome();
  });

  await test("[F-DESK-14] full screen toggles from F11 and from the top-bar button", async () => {
    // 1. A document, and a window whose full-screen switch records what the app asks for (the OS may refuse it on test machines)
    await openAndWait(fixtures().report, "Quarterly report.docx");
    await stubFullscreen();
    // 2. F11 and the button both toggle: on, off, on, off
    await press("F11");
    check(JSON.stringify(await fullscreenRequests()) === "[true]", `after F11: ${JSON.stringify(await fullscreenRequests())}`);
    await press("F11");
    check(JSON.stringify(await fullscreenRequests()) === "[true,false]", "F11 again leaves full screen");
    await byId("fullscreen-button").click();
    await byId("fullscreen-button").click();
    check(JSON.stringify(await fullscreenRequests()) === "[true,false,true,false]", `button: ${JSON.stringify(await fullscreenRequests())}`);
    await goHome();
  });

  await test("[F-DESK-15] the application menu offers Open, and choosing it opens the scripted file", async () => {
    // Menu labels as the OS shows them (File, Edit, View, Window)
    const labels = await app().evaluate(({ Menu }) => Menu.getApplicationMenu().items.map((i) => i.label));
    for (const l of ["File", "Edit", "View", "Window"]) check(labels.includes(l), `menu ${l} in ${labels}`);
    const open = await app().evaluate(({ Menu }) => Menu.getApplicationMenu().items.find((i) => i.label === "File").submenu.items.map((i) => [i.label, i.accelerator]));
    check(open.some(([l, a]) => l === "Open…" && /O/.test(String(a))), `File menu: ${JSON.stringify(open)}`);
    // Triggering the item runs the same open flow as the keyboard
    await app().evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, fixtures().text);
    await app().evaluate(({ Menu }) => Menu.getApplicationMenu().items.find((i) => i.label === "File").submenu.items.find((i) => i.label === "Open…").click());
    await expectDocument("Notes.txt");
    await goHome();
  });
});

await suite("Launch and restart", {}, async () => {
  await test("[F-DESK-16] settings and recent files survive quitting and reopening the app", async () => {
    // Change preferences and open two documents, then quit
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // The new install saved Light (the system said light); one press of the theme row switches to Dark
    await cycleMore("theme", "Dark");
    await page().waitForFunction(() => document.documentElement.dataset.theme === "dark");
    await press("F4");
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    await quit();
    // A new session with the same data folder, on a light system: the saved dark theme (not the system's), the sidebar state and both recents are back
    await launch({ keepData: true });
    await byId("empty-state").waitFor();
    check((await page().evaluate(() => document.documentElement.dataset.theme)) === "dark", "dark theme restored");
    const names = await byId("recent-item").allTextContents();
    check(names.length === 2 && names[0].includes("Budget") && names[1].includes("Quarterly"), `recents: ${names}`);
    // Reopening a recent file in the new session works although tokens are minted per session
    await byId("recent-item").filter({ hasText: "Quarterly" }).click();
    await expectDocument("Quarterly report.docx");
    await byId("page-canvas").first().waitFor({ timeout: 20000 });
    await page().waitForTimeout(300);
    check((await count("sidebar")) === 0, "the sidebar stays closed as it was left (F4 was pressed)");
    await goHome();
  });

  await test("[F-DESK-17] a document passed on the command line opens at startup", async () => {
    // What "open with" and double-clicking do: the path arrives as a launch argument
    await relaunch({ argv: [fixtures().budget] });
    await expectDocument("Budget 2026.xlsx");
    await byId("sheet-canvas").waitFor({ timeout: 20000 });
    await relaunch({ argv: [fixtures().report, fixtures().text, "relative/not-opened.docx", "/tmp/readme.exe"] });
    await expectDocument("Notes.txt");
    check((await textOf("file-chip")).includes("Notes.txt"), "the last launch argument is active");
    // Only the two valid absolute paths opened
    // Each document queued its own notice; clear them, then look at the open documents
    await dismissIfOpen();
    await byId("file-chip").click();
    check((await count("open-file-item")) === 1, "one other document is open (the unsupported and relative ones were ignored)");
    await press("Escape");
  });
});

await suite("Size limits", { env: { VIEWDOCS_E2E_LIMITS: JSON.stringify({ softFileBytes: 1000, maxFileBytes: 6000 }) } }, async () => {
  await test("[F-DESK-18] a file above the soft limit asks first: Cancel opens nothing, Open anyway opens it", async () => {
    // The report is 4.7 kB and the hook lowers the soft limit to 1 kB, so a small file exercises the path
    await openFile(fixtures().report);
    await byId("large-file-modal").waitFor({ timeout: 10000 });
    check((await textOf("large-file-modal")).match(/\d+(\.\d)? (KB|MB)/) !== null, "the size is shown");
    await byId("large-cancel").click();
    await byId("large-file-modal").waitFor({ state: "detached" });
    check((await count("file-chip")) === 0 && (await count("error-state")) === 0, "cancelling is not an error");
    await openFile(fixtures().report);
    await byId("large-file-modal").waitFor();
    // Enter confirms (the primary action)
    await byId("large-open").click();
    await expectDocument("Quarterly report.docx");
    await goHome();
  });

  await test("[F-DESK-19] a file above the hard limit is refused with the limit in the message", async () => {
    // The workbook is 7.5 kB, above the hard limit of 6,000 bytes: it never reaches the engine
    await openFile(fixtures().budget);
    await byId("error-state").waitFor({ timeout: 10000 });
    check((await textOf("error-detail")).includes("larger than this device can open (limit 5.9 KB)"), `detail: ${await textOf("error-detail")}`);
    check((await count("large-file-modal")) === 0, "refused without asking");
  });
});
