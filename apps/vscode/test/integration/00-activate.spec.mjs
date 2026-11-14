// The first integration tests (plan VS0-07, VS0-08, VS1-06): the extension activates quickly without starting a worker, a command runs, and a Word
// document opens in a ViewDocs editor. This file runs first, so its activation is the extension's first.
import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";
import { EXTENSION_ID, activate, closeAll, openFixture, until, vscode } from "./helpers.mjs";

describe("activation", () => {
  afterEach(async () => { await closeAll(); });

  it("[F-VSC-04] activates in under 100 ms and starts no worker until a document opens", async () => {
    // Scenario: the first activation of this window; loading the bundle and building the services is all that happens
    const extension = vscode.extensions.getExtension(EXTENSION_ID);
    assert.ok(extension, "the extension under test is installed");
    assert.equal(extension.isActive, false, "another test activated it first");
    const started = performance.now();
    await extension.activate();
    const took = performance.now() - started;
    // The figure is printed so the number in the ADR can be read off a run, not only the pass
    process.stdout.write(`      whole activation (read, compile, build the services): ${took.toFixed(1)} ms\n`);
    assert.ok(took < 100, `activation took ${took.toFixed(0)} ms`);
    const api = extension.exports;
    await vscode.commands.executeCommand("docViewer.about");
    assert.equal(api.engineState(), "idle");
    assert.equal(api.workerStartCount(), 0);
  });

  it("opens a Word document in a ViewDocs editor and the session reports its kind", async () => {
    // Scenario: open sample.docx; the worker starts, the webview connects, and the document opens as Word
    const api = await activate();
    await openFixture("sample.docx");
    const session = await until(() => api.sessions().find((s) => s.name === "sample.docx" && s.kind === "word"), "the Word session");
    assert.equal(session.kind, "word");
    assert.equal(api.engineState(), "running");
  });
});
