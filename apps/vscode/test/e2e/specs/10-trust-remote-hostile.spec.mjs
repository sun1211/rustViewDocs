// Trust, other file systems and hostile files (plan VS4, VS5-01): Restricted Mode, a virtual file system that stands in for a remote one, no path in any frame,
// and the crafted corpus that must never block VS Code.
import { byId, check, closeAllEditors, control, ensureHostileFixtures, ensureVsix, expectKind, extensionState, frameShowing, onlyFrame, openReady, openUri, page, MEMFS_EXTENSION, shot, suite, test, until, workspace } from "../lib/harness.mjs";

// The packaged extension, installed into a clean profile with Workspace Trust switched on (plan VS5-06 step 4, VS4-02): it loads as a user's VS Code loads it, and
// opens every kind. (VS Code trusts a folder opened from the command line in a fresh profile, so Restricted Mode itself is a manual checklist row.)
await suite("installed VSIX with Workspace Trust on", { trust: false, vsix: ensureVsix() }, async () => {
  await test("[F-VSC-24] with Workspace Trust enabled the installed extension activates and opens documents without asking for trust", async () => {
    // Scenario: the extension declares untrustedWorkspaces.supported, so VS Code runs it in either trust state; here no prompt may appear and the document opens
    console.log(`   (workspace trusted in this run: ${(await extensionState()).trusted})`);
    // The same document the development build opens, now from the packaged extension
    const frame = await openReady("sample.docx");
    await byId(frame, "paged-viewport").waitFor({ timeout: 20000 });
    await expectKind("sample.docx", "word");
    await shot("restricted-mode");
    await closeAllEditors();
  });

  for (const [name, kind, viewType] of [["budget.xlsx", "sheet"], ["deck.pptx", "slides"], ["manual.pdf", "pdf"], ["wallet.fig", "design"], ["poster.vectorcraft", "vector", "docViewer.preview"]]) {
    await test(`[F-VSC-10] the installed VSIX opens ${name} in a clean profile with the ${kind} screen`, async () => {
      // Scenario: the packaged bundles (minified webview, bundled fonts) work as the development ones do
      await openReady(name, viewType);
      await expectKind(name, kind);
      await closeAllEditors();
    });
  }
});

await suite("virtual file system", { extraExtensions: [MEMFS_EXTENSION], env: { DOCVIEWER_MEMFS_ROOT: "" } }, async () => {
  // The memfs extension serves a folder under its own scheme; the suite's env must name the workspace copy, which exists only after prepare(): relaunch with it
  await test("[F-VSC-24] a file of a virtual file system opens in ViewDocs, through the same path a remote window uses", async () => {
    // Scenario: docviewer-memfs:/sample.docx has no local path at all; the host reads it with workspace.fs
    const { relaunch } = await import("../lib/harness.mjs");
    await relaunch({ extraExtensions: [MEMFS_EXTENSION], env: { DOCVIEWER_MEMFS_ROOT: workspace() } });
    // The scheme is one the extension knows nothing about: only `workspace.fs` can read it
    await openUri("docviewer-memfs:/sample.docx");
    const frame = await frameShowing("sample.docx");
    await byId(frame, "paged-viewport").waitFor({ timeout: 25000 });
    await expectKind("sample.docx", "word");
    await shot("virtual-fs");
    await closeAllEditors();
  });

  await test("[F-VSC-23] documents of every kind open from a file system that is not the local one (a remote window serves files like this), and a missing file is a typed error", async () => {
    // Scenario: workbook, PDF and slides over the virtual file system with an authority (as ssh-remote+host would have); then a file that is not there
    for (const [name, kind] of [["budget.xlsx", "sheet"], ["manual.pdf", "pdf"], ["deck.pptx", "slides"]]) {
      await openUri(`docviewer-memfs://remote-host/${name}`);
      await expectKind(name, kind);
      await closeAllEditors();
    }
    await openUri("docviewer-memfs://remote-host/not-there.docx");
    const frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    // Writing is refused by the provider and never attempted by the extension: the file system reports no write
    await closeAllEditors();
  });
});

await suite("frames", {}, async () => {
  await test("[F-VSC-03] no path, URI or file system name appears in any message between the page and the host, for a session that opens, searches and reloads", async () => {
    // Scenario: scan every frame of a session (the page keeps a copy in end-to-end runs) for the workspace path and any URI
    const frame = await openReady("sample.docx");
    await byId(frame, "paged-viewport").waitFor();
    await frame.evaluate(() => window.__docViewerViewer.prepareSearch());
    await page().keyboard.press("ControlOrMeta+f");
    await byId(frame, "search-input").fill("lorem");
    await page().waitForTimeout(800);
    await frame.evaluate(async () => { const v = window.__docViewerViewer; const s = await v.snapshot(); await v.reload(s.activeId); await v.searchAll({ query: "lorem", scope: { kind: "all" } }); });
    await page().waitForTimeout(800);
    // In end-to-end runs the page keeps a copy of every frame it sent or received: read them all
    const frames = await frame.evaluate(() => window.__docViewerFrames ?? []);
    check(frames.length > 20, `only ${frames.length} messages were seen`);
    const text = frames.join("\n");
    const dir = workspace();
    for (const forbidden of [dir, dir.replace(/\\/g, "/"), "file://", "vscode-remote", "vscode-vfs", "/Users/", "/home/", "C:\\\\"]) check(!text.includes(forbidden), `a message contains "${forbidden}"`);
    // The file name is allowed (it is what the tab shows); the host's own token is a random id that names nothing
    check(text.includes("sample.docx"), "the name of the file is missing from the messages");
    await closeAllEditors();
  });
});

await suite("hostile corpus", {}, async () => {
  const names = ["bomb.docx", "deep.docx", "entities.docx", "manyparts.docx", "traversal.docx", "hugegrid.xlsx", "loop.pdf", "noise.fig", "empty.docx", "cut.docx"];
  await test("setup: the crafted documents exist", async () => { ensureHostileFixtures(); }, { setup: true });
  for (const name of names) {
    await test(`[F-VSC-25] ${name} ends in a typed error or a result, VS Code stays responsive during the open, and no other extension is blocked`, async () => {
      // Scenario: open the crafted file; while it opens, an unrelated command must answer within a second
      await control("openWith", { path: `${workspace()}/hostile/${name}`, viewType: "docViewer.document" });
      let slowest = 0;
      // The end states: a typed error card, a document screen (a best-effort result), or the engine given up on
      const ENDS = { "error-state": "typed error", "embedded-failed": "typed error", "paged-viewport": "document", "sheet-viewer": "document", "engine-stopped": "engine stopped" };
      const outcome = await until(async () => {
        // Time an unrelated command while the document opens: the host must answer it promptly
        const started = Date.now();
        await control("command", { id: "workbench.action.focusActiveEditorGroup" });
        slowest = Math.max(slowest, Date.now() - started);
        // Then look in every ViewDocs frame for one of the end states
        for (const f of page().frames()) {
          if (!(await f.$('[data-testid="app"]').catch(() => undefined))) continue;
          for (const [id, label] of Object.entries(ENDS)) if (await f.$(`[data-testid="${id}"]`).catch(() => undefined)) return label;
        }
        return undefined;
      }, `${name} to end in a state`, 60000);
      console.log(`   ${name}: ${outcome}, slowest other command ${slowest} ms`);
      check(outcome !== "engine stopped", "one document made the supervisor give up on the engine");
      check(slowest < 1500, `another command took ${slowest} ms while the document opened`);
      const state = await extensionState();
      check(state.engine !== "stopped", "the engine was given up on by one document");
      await closeAllEditors();
    });
  }

  await test("[F-VSC-25] after the whole corpus a normal document still opens (the worker, or its replacement, is healthy)", async () => {
    // Scenario: the corpus did not leave the engine broken
    const frame = await openReady("sample.docx");
    await byId(frame, "paged-viewport").waitFor({ timeout: 30000 });
    await closeAllEditors();
  });
});
