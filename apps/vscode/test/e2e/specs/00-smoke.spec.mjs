// The first end-to-end spec (plan VS0-07, VS0-08): VS Code starts with the extension, a Word document opens in a ViewDocs tab, and page 1 is drawn.
import { byId, check, extensionState, onlyFrame, openFile, shot, suite, test, until } from "../lib/harness.mjs";

await suite("smoke", {}, async () => {
  await test("[F-VSC-10] a Word document opens in a ViewDocs editor and its first page has pixels", async () => {
    // Scenario: open sample.docx through "Open With…"; the webview paints page 1 on a canvas
    await openFile("sample.docx");
    const frame = await onlyFrame();
    await byId(frame, "page-canvas").first().waitFor({ timeout: 30000 });
    // The canvas holds drawn pixels, not a blank bitmap
    const drawn = await until(() => frame.evaluate(() => {
      // The page canvas must hold drawn pixels: not all white in its top-left 200 x 200 area
      const c = document.querySelector('[data-testid="page-canvas"]');
      if (!(c instanceof HTMLCanvasElement) || c.width === 0) return false;
      const data = c.getContext("2d").getImageData(0, 0, Math.min(c.width, 200), Math.min(c.height, 200)).data;
      return data.some((v, i) => i % 4 !== 3 && v !== 255);
    }), "drawn pixels on page 1");
    check(drawn, "page 1 is blank");
    check((await extensionState()).engine === "running", "the engine is not running");
    await shot("smoke-word");
  });
});
