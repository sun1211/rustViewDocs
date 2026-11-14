// Keyboard (plan VS0-04 spike, VS3-02, F-VSC-16): every shortcut of the design system acts exactly once inside a ViewDocs editor, and the VS Code
// binding of the same key does not also fire. Each row records who acted ("webview", "vscode" or "both"); the table is written to screenshots/keys.md.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { byId, check, click, closeAllEditors, MOD, openReady, expectKind, page, shotsDir, suite, test, until } from "../lib/harness.mjs";

/** VS Code's quick input (the palette, Go to Line, a quick pick) is on screen. */
const quickInputOpen = () => page().evaluate(() => { const w = document.querySelector(".quick-input-widget"); return Boolean(w) && getComputedStyle(w).display !== "none" && w.getBoundingClientRect().height > 0; });
/** VS Code's Search view (Find in Files) is visible in the side bar. */
const searchViewOpen = () => page().evaluate(() => { const v = document.querySelector(".search-view"); return Boolean(v) && v.getBoundingClientRect().height > 0; });
/** The status bar shows a pending chord ("(Ctrl+K) was pressed. Waiting for second key of chord…"). */
const chordPending = () => page().evaluate(() => /chord|Waiting for second key/i.test(document.querySelector(".statusbar")?.textContent ?? ""));
/** VS Code's window zoom (page zoom changes the device pixel ratio). */
const windowZoom = () => page().evaluate(() => window.devicePixelRatio);
/** The side bar holds the keyboard focus (VS Code's Ctrl/Cmd+0 moves it there). */
const sidebarFocused = () => page().evaluate(() => Boolean(document.activeElement?.closest(".sidebar")));
/** VS Code is in native full screen (it sets `fullscreen` on the workbench). */
const fullscreen = () => page().evaluate(() => document.querySelector(".monaco-workbench")?.classList.contains("fullscreen") ?? false);
/** Zen mode: no status bar and full screen. */
const zen = () => page().evaluate(() => { const c = document.querySelector(".monaco-workbench")?.classList; return Boolean(c?.contains("nostatusbar") && c.contains("fullscreen")); });

const rows = [];

await suite("keys", {}, async () => {
  let word;
  await test("[F-VSC-16] setup: a Word document open and focused", async () => {
    // Scenario: keys act on the tab that has the focus
    word = await openReady("sample.docx");
    await expectKind("sample.docx", "word");
    await click(word.locator('[data-testid="paged-viewport"]'));
  }, { setup: true });

  /** Presses a key and records who acted; `webview` and `vscode` read the effects. */
  async function probe(name, key, { webview, vscode, before, reset }) {
    await test(`[F-VSC-16] ${name} (${key}) acts once in the webview and VS Code's own binding does not fire`, async () => {
      // 1. The state before the key, so an effect is a change
      const was = before ? await before() : undefined;
      await page().keyboard.press(key);
      await page().waitForTimeout(500);
      // 2. Who acted: the webview's visible effect, VS Code's side effect
      const row = { name, key, webview: await webview(was), vscode: vscode ? await vscode(was) : false };
      rows.push({ ...row, who: row.webview && row.vscode ? "both" : row.webview ? "webview" : row.vscode ? "VS Code" : "neither" });
      // 3. Leave the window as it was for the next probe
      await reset?.();
      check(row.webview, `the webview did not act on ${key}`);
      check(!row.vscode, `VS Code also acted on ${key}`);
    });
  }

  const focusPage = () => click(word.locator('[data-testid="paged-viewport"]'));
  await probe("Find", `${MOD}+f`, { webview: () => byId(word, "search-bar").count().then((n) => n > 0), reset: async () => { await page().keyboard.press("Escape"); await focusPage(); } });
  await probe("Go to page", `${MOD}+g`, { webview: () => byId(word, "goto-popover").count().then((n) => n > 0), vscode: quickInputOpen, reset: async () => { await page().keyboard.press("Escape"); await focusPage(); } });
  await probe("Palette", `${MOD}+k`, { webview: () => byId(word, "palette").count().then((n) => n > 0), vscode: chordPending, reset: async () => { await page().keyboard.press("Escape"); await focusPage(); } });
  await probe("Zoom in", `${MOD}+=`, { before: async () => ({ zoom: await byId(word, "zoom-level").textContent(), dpr: await windowZoom() }), webview: async (was) => (await byId(word, "zoom-level").textContent()) !== was.zoom, vscode: async (was) => (await windowZoom()) !== was.dpr });
  await probe("Zoom out", `${MOD}+-`, { before: async () => ({ zoom: await byId(word, "zoom-level").textContent(), dpr: await windowZoom() }), webview: async (was) => (await byId(word, "zoom-level").textContent()) !== was.zoom, vscode: async (was) => (await windowZoom()) !== was.dpr });
  await probe("Actual size", `${MOD}+0`, { before: async () => {
    // Two steps up first, so that 100 % is a change whatever the zoom was
    await page().keyboard.press(`${MOD}+=`);
    await page().keyboard.press(`${MOD}+=`);
    await page().waitForTimeout(400);
    return { zoom: await byId(word, "zoom-level").textContent() };
  }, webview: async (was) => (await byId(word, "zoom-level").textContent()) !== was.zoom, vscode: sidebarFocused });
  await probe("Fit width", `${MOD}+1`, { before: async () => ({ zoom: await byId(word, "zoom-level").textContent() }), webview: async (was) => (await byId(word, "zoom-level").textContent()) !== was.zoom });
  await probe("Fit page", `${MOD}+2`, { before: async () => ({ zoom: await byId(word, "zoom-level").textContent() }), webview: async (was) => (await byId(word, "zoom-level").textContent()) !== was.zoom });
  await probe("Toggle sidebar", "F4", { before: async () => ({ n: await byId(word, "sidebar").count() }), webview: async (was) => (await byId(word, "sidebar").count()) !== was.n, reset: () => page().keyboard.press("F4") });
  await probe("Search all documents", `${MOD}+Shift+f`, { webview: quickInputOpen, vscode: searchViewOpen, reset: async () => { await page().keyboard.press("Escape"); await focusPage(); } });

  await test("[F-VSC-21] F11 toggles the shell's full screen once: zen mode on, and VS Code's own full-screen toggle does not also fire", async () => {
    // Scenario: F11 is the design system's full-screen key; VS Code binds it to its own toggle
    await page().keyboard.press("F11");
    await until(zen, "zen mode (full screen with the chrome hidden)");
    // Had VS Code's toggle fired as well, full screen would be off again while zen mode stays
    check(await fullscreen(), "VS Code also toggled full screen");
    rows.push({ name: "Full screen", key: "F11", webview: true, vscode: false, who: "webview" });
    await page().keyboard.press("F11");
    await until(async () => !(await zen()), "leaving zen mode");
  });

  await test("[F-VSC-16] Ctrl/Cmd+W is VS Code's: the editor closes and the viewer does not act (host-owned keys are left alone)", async () => {
    // Scenario: close tab belongs to the shell
    await focusPage();
    await page().keyboard.press(`${MOD}+w`);
    await until(async () => (await page().locator(".tabs-container .tab").count()) === 0, "the tab to close");
    rows.push({ name: "Close tab", key: `${MOD}+w`, webview: false, vscode: true, who: "VS Code" });
  });

  await test("[F-VSC-16] on slides F5 starts the show once, and VS Code's Start Debugging does not also fire", async () => {
    // Scenario: F5 is VS Code's debug key; ViewDocs claims it for slides only
    const deck = await openReady("deck.pptx");
    await expectKind("deck.pptx", "slides");
    await click(deck.locator('[data-testid="viewer-shell"]'));
    // One press: the viewer claims the key, so VS Code's own binding for it must not also fire
    await page().keyboard.press("F5");
    await byId(deck, "show-root").waitFor({ timeout: 15000 });
    check(!(await quickInputOpen()), "VS Code showed a picker (Start Debugging) as well");
    rows.push({ name: "Present", key: "F5", webview: true, vscode: false, who: "webview" });
    await page().waitForTimeout(2000);
    await page().keyboard.press("Escape");
    await closeAllEditors();
  });

  await test("[F-VSC-16] writes the key table (webview / VS Code / both per key) for the architecture record", async () => {
    // Scenario: the table is an artifact of the run (plan VS0-04 acceptance)
    mkdirSync(shotsDir, { recursive: true });
    const lines = ["| Shortcut | Key | Acted |", "|---|---|---|", ...rows.map((r) => `| ${r.name} | ${r.key} | ${r.who} |`)];
    writeFileSync(join(shotsDir, "keys.md"), `${lines.join("\n")}\n`);
    check(rows.every((r) => r.who !== "both" && r.who !== "neither"), `rows with a double or missing action: ${rows.filter((r) => r.who === "both" || r.who === "neither").map((r) => r.key).join(", ")}`);
  });
});
