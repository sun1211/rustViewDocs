// Opening files (plan VS5-01 `01-open`): every kind with its own screen, routing by content, default and optional editors, the command line.
import { byId, check, closeAllEditors, expectKind, extensionState, fixturePath, launch, openReady, paletteCommand, quickOpen, quit, shot, suite, test, until, page } from "../lib/harness.mjs";

/** The element every screen of a kind has (the page viewport, the sheet viewer, the slide thumbnails). */
const SCREEN = { word: "paged-viewport", pdf: "paged-viewport", vector: "paged-viewport", design: "paged-viewport", sheet: "sheet-viewer", slides: "status-left" };

await suite("open", {}, async () => {
  // Binary formats open in the default editor; the text-like craft formats through the "option" editor
  const files = [["sample.docx", "word"], ["budget.xlsx", "sheet"], ["deck.pptx", "slides"], ["manual.pdf", "pdf"], ["wallet.fig", "design"], ["poster.vectorcraft", "vector", "docViewer.preview"], ["trail.figcraft", "design", "docViewer.preview"]];
  for (const [name, kind, viewType] of files) {
    await test(`[F-VSC-10] ${name} opens in a ViewDocs editor with the ${kind} screen`, async () => {
      // Scenario: open the file; the webview shows the screen of its kind and tells the host which kind it is
      const frame = await openReady(name, viewType);
      await byId(frame, SCREEN[kind]).first().waitFor({ timeout: 20000 });
      await expectKind(name, kind);
      await closeAllEditors();
    });
  }

  await test("[F-VSC-10] a workbook saved under a .docx name is routed by its content and shows the sheet screen", async () => {
    // Scenario: renamed.docx holds a workbook; the extension picks the editor by name, the viewer by content
    const frame = await openReady("renamed.docx");
    await byId(frame, "sheet-viewer").waitFor({ timeout: 20000 });
    await expectKind("renamed.docx", "sheet");
    await closeAllEditors();
  });

  await test("[F-VSC-12] a .docx opens in ViewDocs by default, a .md opens in the text editor and in ViewDocs through Open Preview to the Side", async () => {
    // Scenario: Quick Open on each; then the preview command on the Markdown file
    await quickOpen("sample.docx");
    await expectKind("sample.docx", "word");
    await closeAllEditors();
    await quickOpen("notes.md");
    await until(async () => (await page().locator(".editor-instance .monaco-editor").count()) > 0, "the text editor on notes.md");
    check(!(await extensionState()).sessions.some((s) => s.name === "notes.md"), "notes.md opened in ViewDocs by default");
    await paletteCommand("Doc Viewer: Open Preview to the Side");
    await expectKind("notes.md", "word");
    // Both editors are open: the text editor and the preview beside it
    check((await page().locator(".editor-instance .monaco-editor").count()) > 0, "the text editor closed");
    await shot("open-preview-to-side");
    await closeAllEditors();
  });
});

await suite("open from the command line", {}, async () => {
  await test("[F-VSC-12] a file given to the VS Code command line opens in ViewDocs", async () => {
    // Scenario: `code <folder> budget.xlsx` (a second launch with the file as an argument)
    await quit();
    await launch({ args: [fixturePath("budget.xlsx")], keepProfile: true });
    await expectKind("budget.xlsx", "sheet");
    await shot("open-command-line");
  });
});
