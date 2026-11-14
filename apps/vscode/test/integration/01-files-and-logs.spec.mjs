// Files and logs (plan VS1-04, VS1-05): the extension never alters a document, and the output channel never holds a file name, a password or a path.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";
import { activate, closeAll, fixture, openFixture, until, vscode } from "./helpers.mjs";

/** The SHA-256 and modification time of a fixture. */
function fingerprint(name) {
  const path = fixture(name).fsPath;
  return { hash: createHash("sha256").update(readFileSync(path)).digest("hex"), mtime: statSync(path).mtimeMs };
}

describe("files and logs", () => {
  afterEach(async () => { await closeAll(); });

  it("[F-VSC-07] a document's hash and modification time are unchanged after open, search, copy and close", async () => {
    // Scenario: view sample.docx and manual.pdf, search, copy and close them
    const api = await activate();
    const before = { docx: fingerprint("sample.docx"), pdf: fingerprint("manual.pdf") };
    await openFixture("sample.docx");
    await openFixture("manual.pdf");
    await until(() => api.sessions().filter((s) => s.kind).length === 2, "both sessions");
    // Drive the commands that read the document; none of them may touch the file
    await vscode.commands.executeCommand("docViewer.find");
    await vscode.commands.executeCommand("docViewer.copy");
    await vscode.commands.executeCommand("docViewer.reload");
    await new Promise((resolve) => setTimeout(resolve, 800));
    await closeAll();
    assert.deepEqual({ docx: fingerprint("sample.docx"), pdf: fingerprint("manual.pdf") }, before);
  });

  it("[F-VSC-08] opening a password-protected file leaves no file name and no path in the output channel", async () => {
    // Scenario: secret.docx waits on its password dialog; the channel has the engine's and the host's lines
    const api = await activate();
    await openFixture("secret.docx");
    await until(() => api.sessions().some((s) => s.name === "secret.docx"), "the session");
    await new Promise((resolve) => setTimeout(resolve, 1000));
    await closeAll();
    const lines = api.logLines().join("\n");
    assert.ok(lines.length > 0, "nothing was logged at all");
    assert.ok(!lines.toLowerCase().includes("secret"), "the file name is in the log");
    assert.ok(!lines.includes(fixture("secret.docx").fsPath), "a path is in the log");
    assert.ok(!/file:\/\//.test(lines), "a URI is in the log");
    // The channel is the extension's: a "Show Logs" command exists and runs
    await vscode.commands.executeCommand("docViewer.showLogs");
  });
});
