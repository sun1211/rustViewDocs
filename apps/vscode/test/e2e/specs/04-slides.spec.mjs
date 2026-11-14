// The slides screen and the slide show inside a tab (plan VS5-01 `04-slides`): slides, notes, grid, the show with its keys, and full screen.
import { click, byId, expectKind, check, closeAllEditors, openReady, page, paletteCommand, shot, suite, test, until } from "../lib/harness.mjs";

/** True while VS Code's zen mode (the chosen full-screen command) is on: it hides the status bar and enters full screen (VS Code sets no `zen-mode` class). */
const inZenMode = () => page().evaluate(() => {
  const classes = document.querySelector(".monaco-workbench")?.classList;
  return Boolean(classes?.contains("nostatusbar") && classes.contains("fullscreen"));
});

await suite("slides", {}, async () => {
  let frame;
  await test("[F-VSC-10] Slides: three slides, the arrow keys step between them, and the slide grid opens with G", async () => {
    // Scenario: deck.pptx; keys act inside the editor
    frame = await openReady("deck.pptx");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Slide 1 of 3"), "slide 1 of 3");
    await click(frame.locator('[data-testid="viewer-shell"]'));
    await page().keyboard.press("ArrowRight");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Slide 2 of 3"), "slide 2 of 3");
    await page().keyboard.press("g");
    await byId(frame, "slide-grid").waitFor();
    await page().keyboard.press("g");
    // Back to the first slide: the show starts from the slide on screen
    await page().keyboard.press("Home");
    await until(async () => (await byId(frame, "status-left").textContent())?.includes("Slide 1 of 3"), "slide 1 again");
  });

  await test("[F-VSC-21] the slide show starts from the palette, steps with the keys, and Escape restores the layout", async () => {
    // Scenario: Doc Viewer: Start Slide Show enters VS Code's zen mode; Escape ends the show and leaves it
    check(!(await inZenMode()), "zen mode is on before the show");
    // The commands appear in the palette once the webview told the host what it shows
    await expectKind("deck.pptx", "slides");
    await paletteCommand("Doc Viewer: Start Slide Show");
    await byId(frame, "show-root").waitFor({ timeout: 15000 });
    await until(inZenMode, "VS Code to enter zen mode for the show");
    // The first slide has click animations, so a key press may start one instead of changing the slide: press until the slide changes
    await expectKind("deck.pptx", "slides");
    // (one press at a time, with the time a step takes: pressing past the last step ends the show)
    // The window animates into full screen first; keys pressed meanwhile are lost
    await page().waitForTimeout(2000);
    let reached = false;
    for (let press = 0; press < 3 && !reached; press++) {
      await page().keyboard.press("ArrowRight");
      await page().waitForTimeout(800);
      // The control bar fades while the pointer rests; moving it brings the bar and its slide count back
      await page().mouse.move(600 + press * 7, 400);
      await page().waitForTimeout(150);
      // Slide 2 of this deck is hidden, so the show goes from slide 1 to slide 3
      const countText = (await byId(frame, "show-count").textContent().catch(() => "")) ?? "";
      reached = /^3/.test(countText);
    }
    check(reached, "the show never reached its next slide");
    await shot("slides-show");
    await page().keyboard.press("Escape");
    await byId(frame, "show-root").waitFor({ state: "detached", timeout: 10000 });
    await until(async () => !(await inZenMode()), "VS Code to leave zen mode");
    check((await byId(frame, "status-left").count()) > 0, "the slide screen is back");
  });

  await test("[F-VSC-21] closing the tab during a show leaves VS Code's layout as it was", async () => {
    // Scenario: start the show and close the tab; the window must not stay in zen mode
    // (the commands are offered while the tab has the focus)
    await click(frame.locator('[data-testid="viewer-shell"]'));
    await paletteCommand("Doc Viewer: Start Slide Show");
    await until(inZenMode, "zen mode");
    await closeAllEditors();
    await until(async () => !(await inZenMode()), "the layout restored after the tab closed");
  });
});
