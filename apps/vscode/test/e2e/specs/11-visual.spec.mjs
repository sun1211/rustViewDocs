// Visual baselines (plan VS5-02): one screen per kind in VS Code Dark, Light and High Contrast, plus the dialog and failure states. Baselines are per platform
// (UI text depends on the system font) in test/e2e/visual/<platform>/; `--update-baselines` rewrites them (look at the images before committing).
import { byId, closeAllEditors, extensionState, openFile, openReady, setUserSettings, suite, test, until, visual, wideLayout, onlyFrame, expectKind } from "../lib/harness.mjs";

/** The three VS Code themes under test, with a short name for the baseline files. */
const THEMES = [["dark", "Default Dark Modern", "dark"], ["light", "Default Light Modern", "light"], ["hc", "Default High Contrast", "dark"]];
/** One screen per kind. */
const KINDS = [["word", "sample.docx"], ["sheet", "budget.xlsx"], ["slides", "deck.pptx"], ["pdf", "manual.pdf"], ["design", "wallet.fig"], ["vector", "poster.vectorcraft", "docViewer.preview"]];

await suite("visual baselines", {}, async () => {
  await test("setup: the editor has the whole window", async () => { await wideLayout(1400, 900); }, { setup: true });

  for (const [theme, colorTheme, expected] of THEMES) {
    await test(`[F-VSC-09] visual: every kind in the ${theme} theme`, async () => {
      // Scenario: set the VS Code theme (applied live), then open each kind and compare the viewer's frame with its baseline
      setUserSettings({ "workbench.colorTheme": colorTheme });
      await new Promise((resolve) => setTimeout(resolve, 1500));
      for (const [kind, name, viewType] of KINDS) {
        const frame = await openReady(name, viewType);
        await expectKind(name, kind);
        await until(async () => (await frame.evaluate(() => document.documentElement.dataset.theme)) === expected, `the ${expected} viewer theme`);
        // Compare the frame with this kind's baseline (the helper waits for the thumbnails and a steady picture first)
        await visual(`${kind}-${theme}`, frame);
        await closeAllEditors();
      }
    });
  }

  await test("[F-VSC-14] visual: the password dialog and a failed open, dark", async () => {
    // Scenario: the two states a person meets before a document shows
    setUserSettings({ "workbench.colorTheme": "Default Dark Modern" });
    await new Promise((resolve) => setTimeout(resolve, 1500));
    await openFile("secret.docx");
    let frame = await onlyFrame();
    await byId(frame, "password-modal").waitFor({ timeout: 20000 });
    await visual("password-dialog-dark", frame);
    await closeAllEditors();
    // A file that is not a document: the error state, with its Reopen with Text Editor action
    await openFile("corrupt.docx");
    frame = await onlyFrame();
    await byId(frame, "error-state").waitFor({ timeout: 20000 });
    await visual("failed-open-dark", frame);
    await closeAllEditors();
    await extensionState();
  });
});
