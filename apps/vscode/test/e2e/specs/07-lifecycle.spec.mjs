// Tab and engine lifecycle (plan VS5-01 `07-lifecycle`): split, close, reload window, file change, engine crash and restart, hang, out of memory, idle stop.
import { readFileSync, unlinkSync, writeFileSync } from "node:fs";
import { byId, check, click, fireControl, closeAllEditors, control, expectKind, extensionState, fixturePath, frameShowing, onlyFrame, openFile, openReady, page, runCommandId, shot, suite, test, until } from "../lib/harness.mjs";

await suite("lifecycle", { settings: { "docViewer.engine.idleStopSeconds": 10 } }, async () => {
  await test("[F-VSC-04] the engine starts with the first document, not before, and stops after the idle time; a new document starts it again", async () => {
    // Scenario: idle at start; open (running); close everything; wait out the idle time; open again
    let state = await extensionState();
    check(state.engine === "idle" && state.starts === 0, `the engine was running before any document: ${state.engine}, ${state.starts} starts`);
    await openReady("sample.docx");
    state = await extensionState();
    check(state.engine === "running" && state.starts === 1, "the engine did not start with the first document");
    await closeAllEditors();
    // With no session left the supervisor stops the worker after the idle time
    await until(async () => (await extensionState()).engine === "idle", "the engine to stop after the idle time", 30000);
    check((await extensionState()).starts === 1, "the idle stop counted as a restart");
    await openReady("sample.docx");
    check((await extensionState()).starts === 2, "a new document did not start a new worker");
    await closeAllEditors();
  });

  await test("[F-VSC-11] splitting the editor makes two sessions of the same file, and closing one leaves the other open", async () => {
    // Scenario: Split Editor Right, then close the active (new) tab
    await openReady("sample.docx");
    await expectKind("sample.docx", "word");
    await runCommandId("workbench.action.splitEditor");
    await until(async () => (await extensionState()).sessions.filter((s) => s.name === "sample.docx").length === 2, "two sessions of the file");
    await shot("lifecycle-split");
    // Closing the new tab closes only its own session; the first tab keeps its document
    await runCommandId("workbench.action.closeActiveEditor");
    await until(async () => (await extensionState()).sessions.length === 1, "one session after closing a tab");
    const frame = await onlyFrame();
    await byId(frame, "paged-viewport").waitFor();
    await closeAllEditors();
  });

  await test("[F-VSC-11] reloading the window restores the tab where it was: the page, and a view preference that was changed", async () => {
    // Scenario: go to page 3, hide the status bar, reload the window; the restored tab shows page 3 and no status bar
    const frame = await openReady("sample.docx");
    await byId(frame, "pager-input").fill("3");
    await byId(frame, "pager-input").press("Enter");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Page 3 of 3"), "page 3");
    // (the page's own viewer handle, which end-to-end runs expose, changes the preference: a click is not what this test is about)
    await frame.evaluate(() => window.__docViewerViewer.updateView({ showStatusBar: false }));
    await until(async () => (await byId(frame, "status-bar").count()) === 0, "the status bar to hide");
    await page().waitForTimeout(500);
    // The window reload ends the extension host before it could answer, so the request is sent and not waited for
    fireControl("command", { id: "workbench.action.reloadWindow" });
    await page().waitForTimeout(2000);
    await page().waitForSelector(".monaco-workbench", { timeout: 60000 });
    // The restored editor shows its page and its preference (the settings file lives in the extension's storage)
    await onlyFrame(60000);
    // VS Code may replace a restored webview once more while it starts; the frame is looked up again until the page has settled
    await until(async () => {
      const restored = await frameShowing("sample.docx", 5000).catch(() => undefined);
      return restored && (await byId(restored, "pager-input").inputValue().catch(() => "")) === "3";
    }, "the restored tab to show page 3", 40000);
    const restored = await frameShowing("sample.docx", 20000);
    check((await byId(restored, "status-bar").count()) === 0, "the view preference did not survive the reload");
    // Put the preference back so later tests see the default
    await restored.evaluate(() => window.__docViewerViewer.updateView({ showStatusBar: true }));
    await until(async () => (await byId(restored, "status-bar").count()) > 0, "the status bar to show again");
    await closeAllEditors();
  });

  await test("[F-VSC-20] a file changed on disk shows the banner, Reload shows the new content; a deleted file shows the banner and Reload fails with a clear message", async () => {
    // Scenario: replace sample.docx with another document, then delete it
    const original = readFileSync(fixturePath("sample.docx"));
    const frame = await openReady("sample.docx");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("of 3"), "the three-page original");
    writeFileSync(fixturePath("sample.docx"), readFileSync(fixturePath("links.docx")));
    await byId(frame, "banner").waitFor({ timeout: 20000 });
    await click(byId(frame, "banner-action"));
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Page 1 of 1"), "the new one-page content after Reload");
    // Deleted: the banner comes back, and reloading says why it cannot
    unlinkSync(fixturePath("sample.docx"));
    await byId(frame, "banner").waitFor({ timeout: 20000 });
    await click(byId(frame, "banner-action"));
    await byId(frame, "toast").first().waitFor({ timeout: 15000 });
    check((await byId(frame, "paged-viewport").count()) > 0, "the old view was dropped when the reload failed");
    writeFileSync(fixturePath("sample.docx"), original);
    await closeAllEditors();
  });

  await test("[F-VSC-05] a crashed engine restarts and the open tab reopens its document, with a notice", async () => {
    // Scenario: the worker exits by itself while a document is open
    const frame = await openReady("sample.docx");
    const before = (await extensionState()).starts;
    await control("break", { how: "exit" });
    await until(async () => (await extensionState()).starts === before + 1, "a new worker after the crash");
    // The webview connected afresh and reopened the file: page frames are back, and the user was told
    const again = await frameShowing("sample.docx", 40000);
    await byId(again, "paged-viewport").waitFor({ timeout: 30000 });
    await until(async () => ((await byId(again, "app").textContent()) ?? "").includes("The viewer restarted."), "the restart notice");
    await shot("lifecycle-restarted");
    await closeAllEditors();
    check(frame !== undefined, "no frame");
  });
});

await suite("hang and memory", { settings: { "docViewer.engine.hangTimeoutSeconds": 5, "docViewer.engine.memoryLimitMb": 256 } }, async () => {
  await test("[F-VSC-06] a hung engine is terminated by the watchdog and restarted, and VS Code answers meanwhile", async () => {
    // Scenario: the worker spins in a loop; a page request is in flight; the extension host must stay responsive
    const frame = await openReady("sample.docx");
    const before = (await extensionState()).starts;
    await control("break", { how: "hang" });
    // Requests in flight are what the watchdog watches: the page asks its viewer for something the hung worker will never answer
    await frame.evaluate(() => { void window.__docViewerViewer.snapshot(); });
    // The extension host answers within a second although its worker is stuck (it is not on that thread)
    const started = Date.now();
    await extensionState();
    check(Date.now() - started < 1500, `the extension host took ${Date.now() - started} ms to answer while the worker hung`);
    await until(async () => (await extensionState()).starts === before + 1, "the watchdog to restart the worker", 45000);
    const again = await frameShowing("sample.docx", 40000);
    await byId(again, "paged-viewport").waitFor({ timeout: 30000 });
    await closeAllEditors();
  });

  await test("[F-VSC-06] an engine that runs out of memory ends alone: VS Code stays usable and the tab recovers", async () => {
    // Scenario: heap exhaustion in the worker (its heap cap is 256 MB in this suite)
    await openReady("sample.docx");
    const before = (await extensionState()).starts;
    await control("break", { how: "oom" });
    await until(async () => (await extensionState()).starts === before + 1, "a new worker after the memory failure", 45000);
    const again = await frameShowing("sample.docx", 40000);
    await byId(again, "paged-viewport").waitFor({ timeout: 30000 });
    // The log says the worker ended, without a file name
    const log = (await extensionState()).log.join("\n");
    check(/ended unexpectedly/.test(log) && !log.includes("sample"), "the log does not report the crash cleanly");
    await closeAllEditors();
  });
});

await suite("crash loop", { env: { DOCVIEWER_E2E_ENGINE_CRASH: "boot" } }, async () => {
  await test("[F-VSC-05] an engine that dies at every start is given up on: the tab says so with a Restart button that tries again", async () => {
    // Scenario: four exits within a minute stop the restarts; the button asks the host to start again
    await openFile("sample.docx");
    const frame = await onlyFrame();
    await byId(frame, "engine-stopped").waitFor({ timeout: 40000 });
    check((await extensionState()).engine === "stopped", "the supervisor did not give up");
    // The supervisor counts the starts: four deaths within a minute are the limit
    const starts = (await extensionState()).starts;
    check(starts === 4, `expected four starts before giving up, saw ${starts}`);
    await shot("lifecycle-stopped");
    await click(byId(frame, "engine-restart"));
    await until(async () => (await extensionState()).starts > starts, "the Restart button to start the engine again");
    await closeAllEditors();
  });
});
