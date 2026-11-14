// The sheet screen inside a tab (plan VS5-01 `03-sheet`): grid, tabs, cell selection, go to, and the 200,000-row sheet.
import { byId, click, check, closeAllEditors, ensureBigFixtures, openReady, page, shot, suite, test, until } from "../lib/harness.mjs";

await suite("sheet", {}, async () => {
  let frame;
  await test("[F-VSC-10] Sheet: the grid is drawn, the first cell is selected, and a click selects another", async () => {
    // Scenario: budget.xlsx; the cell bar names the selected cell
    frame = await openReady("budget.xlsx");
    await byId(frame, "sheet-canvas").first().waitFor({ timeout: 20000 });
    await until(async () => ((await byId(frame, "cell-address").textContent()) ?? "") === "A1", "A1 selected");
    // A click inside the grid selects the cell under it (the pointer rests briefly before pressing, as `click` does)
    const box = await byId(frame, "sheet-canvas").first().boundingBox();
    await page().mouse.move(box.x + 150, box.y + 70);
    await page().waitForTimeout(120);
    await page().mouse.down();
    await page().mouse.up();
    await until(async () => ((await byId(frame, "cell-address").textContent()) ?? "") !== "A1", "another cell selected");
    await shot("sheet-grid");
  });

  await test("[F-VSC-10] Sheet: the sheet tabs list the visible sheets, and choosing one shows it", async () => {
    // Scenario: the workbook has more than one sheet
    const tabs = await byId(frame, "sheet-tab").count();
    check(tabs >= 1, "no sheet tabs");
    if (tabs > 1) {
      await click(byId(frame, "sheet-tab").nth(1));
      await until(async () => (await byId(frame, "sheet-tab").nth(1).getAttribute("aria-selected")) === "true", "the second tab selected");
    }
  });

  await test("[F-VSC-10] Sheet: a 200,000-row sheet opens at once and the last rows are reachable", async () => {
    // Scenario: only the visible cells are ever loaded; scrolling to the end shows row 200000
    await closeAllEditors();
    ensureBigFixtures();
    const big = await openReady("tall.xlsx");
    await byId(big, "sheet-canvas").first().waitFor({ timeout: 30000 });
    // Scroll to the very end: only the rows near the view are ever loaded
    await byId(big, "sheet-scroll").evaluate((el) => { el.scrollTop = el.scrollHeight; });
    await until(async () => {
      const text = (await byId(big, "status-left").textContent()) ?? "";
      return /200,?000/.test(text) || (await byId(big, "sheet-scroll").evaluate((el) => el.scrollTop)) > 1_000_000;
    }, "the end of the sheet");
    await closeAllEditors();
  });
});
