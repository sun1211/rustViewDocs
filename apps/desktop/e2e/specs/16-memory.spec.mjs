// Memory (performance round 3): a window that stays hidden gives back what can be rebuilt and keeps what is on screen, so coming back is
// instant; and the caches of the app are the ones its budgets say. The test reads the app's own counters (the engine's through main, the
// renderer's through the page; both exist only in --e2e runs) instead of guessing from the operating system's working set.
import { app, byId, check, fixtures, goHome, openAndWait, page, suite, test } from "../lib/harness.mjs";

/** The engine's cache sizes (through main's test hook) and the renderer's bitmap cache. */
async function stats() {
  const engine = await app().evaluate(() => globalThis.__viewdocsEngineStats());
  const ui = await page().evaluate(() => window.__viewdocsUiStats());
  return { ...engine, uiBitmapBytes: ui.bitmapBytes, uiBitmapEntries: ui.bitmapEntries };
}

/** Polls until the condition holds on the app's statistics (the release is asynchronous: timer, UI call, engine). */
async function until(condition, what, timeoutMs = 8000) {
  // Read the counters again until the condition holds; the failure message names what was awaited and the last reading
  const started = Date.now();
  for (;;) {
    // A reading that satisfies the condition ends the wait; otherwise give up only after the timeout
    const s = await stats();
    if (condition(s)) return s;
    check(Date.now() - started < timeoutMs, `${what}: ${JSON.stringify(s)}`);
    await page().waitForTimeout(150);
  }
}

/**
 * Makes the page believe it is hidden or visible: the test runner keeps pages "visible" while it drives them (focus emulation), so the
 * state is overridden and the browser's own `visibilitychange` event is dispatched, which is what a minimised window delivers.
 */
const setVisibility = (state) => page().evaluate((s) => {
  // The getter replaces the browser's own; the event is the one the app listens to
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => s });
  document.dispatchEvent(new window.Event("visibilitychange"));
}, state);

/** A fingerprint of a canvas's pixels, read inside the page (cheap: a rolling hash over every pixel). */
const fingerprint = (selector) => page().locator(selector).first().evaluate((canvas) => {
  // FNV-style hash over the colour bytes of every pixel (alpha is always opaque on a page)
  const d = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
  let h = 2166136261;
  for (let i = 0; i < d.length; i += 4) h = Math.imul(h ^ (d[i] | (d[i + 1] << 8) | (d[i + 2] << 16)), 16777619) >>> 0;
  return `${canvas.width}x${canvas.height}:${h}`;
});

// The release delay is one second here (the app waits 30 s), through the test hook that main passes to the renderer
await suite("Memory", { env: { VIEWDOCS_E2E_RELEASE_MS: "1000" } }, async () => {
  await test("[F-DESK-192] hidden for a while, the app releases its caches and keeps the pages on screen; shown again, the page is intact and is not rendered again", async () => {
    // 1. Open the photo report, let its pages and thumbnails arrive, and note what the app holds
    await openAndWait(fixtures().photoReport, "Photo report.docx");
    await page().waitForTimeout(2500);
    const before = await stats();
    check(before.pictureBytes > 0, `the engine decoded pictures: ${before.pictureBytes}`);
    check(before.uiBitmapBytes > 0 && before.renderBytes > 0, `pages are cached in the UI and in the host: ${JSON.stringify(before)}`);
    const pixels = await fingerprint('[data-testid="page-canvas"]');
    const shown = await page().locator('[data-testid="page-frame"] canvas').count();
    // 2. The window is hidden: after the delay the caches are given back
    await setVisibility("hidden");
    const released = await until((s) => s.renderBytes === 0 && s.pictureBytes === 0, "the host and the engine release their caches");
    // 3. The UI kept the pages on screen (pinned) and dropped the rest, so it holds less than before but not nothing
    check(released.uiBitmapEntries > 0 && released.uiBitmapEntries <= before.uiBitmapEntries, `the UI keeps what is on screen: ${before.uiBitmapEntries} → ${released.uiBitmapEntries}`);
    check(released.uiBitmapBytes <= before.uiBitmapBytes, "and no more than it held");
    // 4. Back again: count the renders the app asks for from now on, and look at the page that was on screen
    await page().evaluate(() => {
      // Every renderPage request leaving the page from now on is recorded with its page index
      window.__renders = [];
      const post = MessagePort.prototype.postMessage;
      MessagePort.prototype.postMessage = function counted(message, ...rest) {
        if (message && message.t === "req" && message.method === "renderPage") window.__renders.push(message.args[1]);
        return post.call(this, message, ...rest);
      };
    });
    await setVisibility("visible");
    await page().waitForTimeout(1500);
    check((await fingerprint('[data-testid="page-canvas"]')) === pixels, "the page on screen is the same pixels as before");
    check((await page().locator('[data-testid="page-frame"] canvas').count()) === shown, "the same pages are still mounted");
    const asked = await page().evaluate(() => window.__renders);
    check(asked.length === 0, `showing the window again rendered no page: ${JSON.stringify(asked)}`);
  });

  await test("[F-DESK-192] a page scrolled to after the release is rendered again, and the engine decodes its picture again", async () => {
    // 1. A document with more pages than the viewer mounts at once: the last pages are not on screen, so nothing of theirs is pinned
    await goHome();
    await openAndWait(fixtures().photoLong, "Photo long.docx");
    await page().waitForTimeout(2000);
    // 2. Hidden for the delay: everything is given back (the first pages stay in the UI, pinned)
    await setVisibility("hidden");
    await until((s) => s.renderBytes === 0 && s.pictureBytes === 0, "the host and the engine release their caches");
    await setVisibility("visible");
    // 3. Scrolling to the end brings pages that were never drawn in this state: they are rendered, and their pictures decoded again
    await byId("paged-viewport").evaluate((el) => { el.scrollTop = el.scrollHeight; });
    const s = await until((state) => state.pictureBytes > 0 && state.renderBytes > 0, "the new pages are rendered and their pictures decoded");
    check(s.pictureBytes > 0, `pictures decoded again: ${s.pictureBytes}`);
    await goHome();
  });
});

// ---- the engine process dies (performance round 3, O-7) ---------------------------------------------------------------------------

/** The number of engine restarts main has made so far (its end-to-end hook). */
const restarts = () => app().evaluate(() => globalThis.__viewdocsEngineRestarts());

await suite("Engine recovery", {}, async () => {
  await test("[F-DESK-194] when the engine process dies the window reloads and says the viewer restarted, and documents open again", async () => {
    // 1. A document is open; find the engine's process (the utility process of the app) and kill it, as a crash would
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // (several utility processes exist: Chromium's network service is one; the engine is the one named by its service name)
    const pid = await app().evaluate(({ app: electronApp }) => electronApp.getAppMetrics().find((m) => m.type === "Utility" && m.name === "ViewDocs engine")?.pid);
    check(pid !== undefined, "the engine process was found");
    process.kill(pid, "SIGKILL");
    // 2. A new engine starts, the window reloads onto the home screen (the old document is gone) and tells the reader what happened
    await byId("empty-state").waitFor({ timeout: 15000 });
    await page().waitForFunction(() => document.body.textContent.includes("The viewer restarted."), undefined, { timeout: 15000 });
    check((await restarts()) === 1, `one restart: ${await restarts()}`);
    // 3. The restarted viewer works: a document opens and draws
    await openAndWait(fixtures().report, "Quarterly report.docx");
    check((await page().locator('[data-testid="page-canvas"]').count()) > 0, "the page is drawn again");
    await goHome();
  });
});

await suite("Engine that cannot start", { env: { VIEWDOCS_E2E_ENGINE_CRASH: "boot" } }, async () => {
  await test("[F-DESK-194] an engine that dies at every start is tried three times and then given up on: the window says so and does not spin", async () => {
    // 1. Every start dies at once: after the back-off (0, 0.5 and 2 s) the app stops trying and shows the stopped screen
    await byId("engine-stopped").waitFor({ timeout: 20000 });
    check((await page().locator('[data-testid="engine-stopped"]').textContent()).includes("The viewer stopped. Restart ViewDocs to continue."), "the screen says what happened");
    check((await byId("engine-restart").count()) === 1, "and offers the Restart button");
    // 2. Three restarts were made and no more: waiting longer than the longest back-off starts nothing new
    const made = await restarts();
    check(made === 3, `three restarts before giving up: ${made}`);
    await page().waitForTimeout(3500);
    check((await restarts()) === made, "no further restart after giving up");
    check((await byId("engine-stopped").count()) === 1, "the stopped screen is still there (the window did not reload)");
  });
});
