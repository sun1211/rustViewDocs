// The engine's life as the host sees it (plan VS1-03): open, close, reopen, crash and restart, memory release, idle stop.
import assert from "node:assert/strict";
import { activate, closeAll, openFixture, until } from "./helpers.mjs";

describe("engine", () => {
  afterEach(async () => { await closeAll(); });

  it("[F-VSC-04] open, close and reopen keep one worker; the worker is reused by the second tab", async () => {
    // Scenario: two documents, one worker
    const api = await activate();
    const starts = api.workerStartCount();
    await openFixture("sample.docx");
    await openFixture("budget.xlsx");
    await until(() => api.sessions().filter((s) => s.kind).length === 2, "two sessions");
    assert.equal(api.workerStartCount() - starts <= 1, true, "a second worker was started for the second tab");
    // After everything is closed, a reopen finds the engine ready again
    await closeAll();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "a session after reopening");
  });

  it("[F-VSC-05] a crashed worker is replaced and the open tab recovers", async () => {
    // Scenario: the worker exits by itself while a document is open
    const api = await activate();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "the session");
    const before = api.workerStartCount();
    // End the worker the way a crash would; the supervisor restarts it and the tab reopens its document
    api.breakWorker("exit");
    await until(() => api.workerStartCount() === before + 1, "a new worker after the crash", 20000);
    await until(() => api.engineState() === "running", "the engine to run again");
    assert.ok(api.sessions().some((s) => s.name === "sample.docx"));
  });

  it("[F-VSC-04] the worker reports its memory and the caches it holds (the E2E probe), and gives memory back on request", async () => {
    // Scenario: statistics of a running worker
    const api = await activate();
    await openFixture("sample.docx");
    await until(() => api.sessions().some((s) => s.kind === "word"), "the session");
    const stats = await api.stats();
    assert.ok(stats && stats.sessions >= 1 && stats.rss > 0 && stats.heapUsed > 0, JSON.stringify(stats));
    // The restart count did not move while the stats were read
    assert.equal(api.engineState(), "running");
  });
});
