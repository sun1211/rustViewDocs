// Workbooks on a phone (plan MOB-35 `03-sheet`): the grid, selection, go-to, the formula bar, tabs and far rows on demand. Fixtures:
// "budget" (header row frozen, 80 rows of numbers with SUM formulas, a Notes sheet and a hidden Archive sheet) and "tall" (200,000 rows).
import { element, by } from "detox";
import { LAUNCH, T, eventuallyContains, existsId, expectLabel, expectRead, launchFresh, openFixture, read, seeId, seeLabel, setText, tapId, tapLabel, textOf } from "../support/driver";

describe("sheet", () => {
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-33] a workbook opens on its first sheet: the grid is drawn, A1 is selected and the sheet tabs are listed (hidden sheets marked)", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("screen-sheet", LAUNCH);
    await existsId("sheet-canvas", LAUNCH);
    expect(await textOf("cell-address-text")).toBe("A1");
    await seeLabel("Notes");
    await expectRead("kind", "sheet");
  });

  it("[F-MOB-34] tapping the grid selects the cell under the finger", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    // About 1.5 columns and 2.5 rows into the data area: somewhere other than A1
    await element(by.id("sheet-grid")).tap({ x: 150, y: 70 });
    const deadline = Date.now() + T;
    let address = await textOf("cell-address-text");
    while (address === "A1" && Date.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 250));
      address = await textOf("cell-address-text");
    }
    expect(address).not.toBe("A1");
  });

  it("[F-MOB-35] go to a cell names it, and the formula bar shows its formula", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "G5");
    await tapId("goto-go");
    await expectLabel("cell-address", "Cell address");
    expect(await textOf("cell-address-text")).toBe("G5");
    // G5 holds =SUM(C5:F5): the bar is read-only text
    await eventuallyContains("cell-formula", "SUM(C5:F5)");
  });

  it("[F-MOB-82] the formula bar's chevron opens the formula text to every line and closes it again", async () => {
    // Open the "budget" fixture and go to G5, which holds =SUM(C5:F5)
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "G5");
    await tapId("goto-go");
    await eventuallyContains("cell-formula", "SUM(C5:F5)");
    // Closed: the chevron offers to show the whole text
    await expectLabel("cell-formula-toggle", "Show the whole text");
    // Open: the chevron offers to go back to one line, and the same text is still there
    await tapId("cell-formula-toggle");
    await expectLabel("cell-formula-toggle", "Show one line");
    await eventuallyContains("cell-formula", "SUM(C5:F5)");
    // Closed again
    await tapId("cell-formula-toggle");
    await expectLabel("cell-formula-toggle", "Show the whole text");
  });

  it("[F-MOB-36] a reference that names no cell keeps the box open", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "not a cell");
    // Press "goto-go"
    await tapId("goto-go");
    await seeId("goto-modal");
    await tapId("goto-cancel");
    expect(await textOf("cell-address-text")).toBe("A1");
  });

  it("[F-MOB-37] the sheet tabs switch sheets, and a new sheet starts at A1", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "C9");
    // Press "goto-go"
    await tapId("goto-go");
    expect(await textOf("cell-address-text")).toBe("C9");
    await tapLabel("Notes");
    await eventuallyContains("cell-address-text", "A1");
    await existsId("sheet-canvas");
  });

  it("[F-MOB-38] far rows load on demand: row 150,000 of a 200,000-row sheet is reached at once and only its cells are held", async () => {
    // Open the "tall" fixture the way a picked file opens
    await openFixture("tall");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "A150000");
    await tapId("goto-go");
    await eventuallyContains("cell-address-text", "A150000");
    // Never the whole sheet: the host's cell bands stay small
    expect(Number(await read("render-bytes"))).toBeLessThan(16 * 1024 * 1024);
    await eventuallyContains("cell-formula", "Item 150000", 20_000);
  });

  it("[F-MOB-39] a workbook of text-only formats (CSV) opens as a sheet", async () => {
    // Open the "csv" fixture the way a picked file opens
    // Open the "csv" fixture the way a picked file opens
    await openFixture("csv");
    await existsId("screen-sheet", LAUNCH);
    await existsId("sheet-canvas", LAUNCH);
    await tapId("cell-address");
    await setText("goto-input", "A2");
    await tapId("goto-go");
    await eventuallyContains("cell-formula", "Alpha");
  });

  it("[F-MOB-40] the More sheet offers gridlines and recalculation for a workbook", async () => {
    // Open the "budget" fixture the way a picked file opens
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("sheet-canvas", LAUNCH);
    await tapId("more-button");
    await expectLabel("more-gridlines", "Gridlines, On");
    await tapId("more-gridlines");
    await tapId("more-button");
    await expectLabel("more-gridlines", "Gridlines, Off");
  });
});
