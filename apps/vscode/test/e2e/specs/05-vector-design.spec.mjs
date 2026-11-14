// The vector and design screens inside a tab (plan VS5-01 `05-vector-design`): artboards and screens as pages, find in the artwork, and the visual check.
import { byId, check, click, closeAllEditors, openReady, page, shot, suite, test, until } from "../lib/harness.mjs";

await suite("vector and design", {}, async () => {
  await test("[F-VSC-10] Vector: a VectorCraft poster shows its two artboards, and find counts the words in the artwork", async () => {
    // Scenario: poster.vectorcraft has the artboards Front and Back, and the words "Torque specification" on the front one
    const frame = await openReady("poster.vectorcraft", "docViewer.preview");
    await until(async () => ((await byId(frame, "top-bar").textContent()) ?? "").includes("/ 2"), "two artboards in the pager");
    // Find works inside the artwork: the words of the front artboard are searchable
    await click(frame.locator('[data-testid="paged-viewport"]'));
    await page().keyboard.press("ControlOrMeta+f");
    await byId(frame, "search-input").fill("torque");
    await until(async () => /^1 of \d+/.test((await byId(frame, "search-count").textContent()) ?? ""), "a match in the artwork");
    await page().keyboard.press("Escape");
    await shot("vector-poster");
    await closeAllEditors();
  });

  await test("[F-VSC-10] Design: a FigCraft file shows its two screens, and the pager moves to the second", async () => {
    // Scenario: trail.figcraft has the screens Home and Detail
    const frame = await openReady("trail.figcraft", "docViewer.preview");
    await until(async () => ((await byId(frame, "top-bar").textContent()) ?? "").includes("/ 2"), "two screens in the pager");
    // Go to the second screen through the pager
    await byId(frame, "pager-input").fill("2");
    await byId(frame, "pager-input").press("Enter");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("2 of 2"), "the second screen");
    await shot("design-figcraft");
    await closeAllEditors();
  });

  await test("[F-VSC-10] Design: a Figma .fig file opens by default and shows its screens", async () => {
    // Scenario: wallet.fig is a binary format, so ViewDocs is its default editor (no Open With needed)
    const frame = await openReady("wallet.fig");
    await byId(frame, "paged-viewport").waitFor();
    check(((await byId(frame, "top-bar").textContent()) ?? "").includes("wallet.fig"), "the top bar does not name the file");
    await shot("design-fig");
    await closeAllEditors();
  });
});
