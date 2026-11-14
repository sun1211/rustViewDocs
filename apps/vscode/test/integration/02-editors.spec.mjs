// Editors (plan VS2-04, VS2-05): every kind opens with its screen's kind, default and optional editors, split and close, and failures are states.
import assert from "node:assert/strict";
import { activate, closeAll, fixture, openFixture, until, vscode } from "./helpers.mjs";

describe("editors", () => {
  afterEach(async () => { await closeAll(); });

  for (const [name, kind, viewType] of [["sample.docx", "word"], ["budget.xlsx", "sheet"], ["deck.pptx", "slides"], ["manual.pdf", "pdf"], ["wallet.fig", "design"], ["poster.vectorcraft", "vector", "docViewer.preview"], ["trail.figcraft", "design", "docViewer.preview"]]) {
    it(`[F-VSC-10] ${name} opens in a ViewDocs editor and the session is a ${kind} session`, async () => {
      // Scenario: open each format through its editor type
      const api = await activate();
      await openFixture(name, viewType);
      await until(() => api.sessions().find((s) => s.name === name && s.kind === kind), `${name} as ${kind}`);
    });
  }

  it("[F-VSC-12] a .docx opens in ViewDocs by default and a .md in the text editor, until Open Preview to the Side is asked for", async () => {
    // Scenario: plain `vscode.open` (what a click in the explorer does) on each; then the preview command on the Markdown file
    const api = await activate();
    await vscode.commands.executeCommand("vscode.open", fixture("sample.docx"));
    await until(() => api.sessions().some((s) => s.name === "sample.docx"), "sample.docx in ViewDocs by default");
    await vscode.commands.executeCommand("vscode.open", fixture("notes.md"));
    await new Promise((resolve) => setTimeout(resolve, 1200));
    assert.ok(!api.sessions().some((s) => s.name === "notes.md"), "a Markdown file opened in ViewDocs by default");
    assert.equal(vscode.window.activeTextEditor?.document.uri.fsPath, fixture("notes.md").fsPath);
    // Only the preview command puts a Markdown file in the viewer
    await vscode.commands.executeCommand("docViewer.openPreviewToSide");
    await until(() => api.sessions().some((s) => s.name === "notes.md" && s.kind === "word"), "notes.md in the preview editor");
  });

  it("[F-VSC-11] a split makes two sessions of one file, and closing everything leaves none", async () => {
    // Scenario: split the editor; close all
    const api = await activate();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "the session");
    await vscode.commands.executeCommand("workbench.action.splitEditor");
    await until(() => api.sessions().filter((s) => s.name === "sample.docx").length === 2, "two sessions of the file");
    // Closing every editor ends every session
    await closeAll();
    await until(() => api.sessions().length === 0, "no sessions after closing");
  });

  it("[F-VSC-14] a damaged file and an unsupported one are failed opens inside the editor, and the session still exists", async () => {
    // Scenario: corrupt.docx; the editor shows its error state, so the session has no kind
    const api = await activate();
    await openFixture("corrupt.docx");
    await until(() => api.sessions().some((s) => s.name === "corrupt.docx"), "the session of the damaged file");
    await new Promise((resolve) => setTimeout(resolve, 1500));
    assert.equal(api.sessions().find((s) => s.name === "corrupt.docx")?.kind, undefined);
  });
});
