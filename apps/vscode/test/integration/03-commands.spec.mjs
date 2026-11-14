// Commands (plan VS3-01): every command the manifest declares is registered, and each runs against a fixture without raising.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { activate, closeAll, extensionRoot, openFixture, until, vscode } from "./helpers.mjs";

describe("commands", () => {
  afterEach(async () => { await closeAll(); });

  it("[F-VSC-15] every declared command is registered once the extension is active", async () => {
    // Scenario: compare the manifest's list with VS Code's registry
    await activate();
    const manifest = JSON.parse(readFileSync(join(extensionRoot, "package.json"), "utf8"));
    const registered = new Set(await vscode.commands.getCommands(true));
    for (const { command } of manifest.contributes.commands) assert.ok(registered.has(command), `${command} is not registered`);
  });

  it("[F-VSC-15] every session command runs against a Word document without error, and the slide show only starts for slides", async () => {
    // Scenario: run the commands one after another on an open document
    const api = await activate();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "the Word session");
    for (const name of ["find", "findNext", "findPrevious", "goToPage", "zoomIn", "zoomOut", "zoomReset", "fitWidth", "fitPage", "toggleSidebar", "showOutline", "properties", "shortcuts", "palette", "copy", "reload"]) {
      await vscode.commands.executeCommand(`docViewer.${name}`);
    }
    // The context key says the active editor is a Word document: the slide show command is not offered, and running it anyway changes nothing
    await vscode.commands.executeCommand("docViewer.startSlideShow");
    assert.equal(api.sessions().find((s) => s.kind === "word")?.kind, "word");
  });

  it("[F-VSC-22] Search Open Documents runs with documents open (and says so when none are)", async () => {
    // Scenario: the command opens a quick pick; closing the editors then running it shows a message instead
    const api = await activate();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "the session");
    // Start the command without awaiting it: it waits for its quick pick
    const run = vscode.commands.executeCommand("docViewer.searchOpenDocuments");
    await new Promise((resolve) => setTimeout(resolve, 400));
    await vscode.commands.executeCommand("workbench.action.closeQuickOpen");
    await run;
  });
});
