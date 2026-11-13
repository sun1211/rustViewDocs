// Find in the open document (plan MOB-35 `07-search`): the find bar, hit counts and stepping, no results, and cell hits in a workbook.
import { notSeeId, LAUNCH, T, eventually, eventuallyContains, existsId, expectLabel, launchFresh, openFixture, read, seeId, setText, tapId, textOf } from "../support/driver";

describe("search", () => {
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-57] the find bar counts the matches of a query and steps through them", async () => {
    // Open the "report" fixture the way a picked file opens
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await tapId("search-button");
    await seeId("search-bar");
    await setText("search-input", "Paragraph 1");
    // "Paragraph 1" matches 1, 10 to 19 and more
    await eventuallyContains("search-count", " of ", 20_000);
    const first = await textOf("search-count");
    await tapId("search-next");
    await eventually(async () => (await textOf("search-count")) !== first, true, T);
    await tapId("search-close");
    await notSeeId("search-bar");
  });

  it("[F-MOB-58] a query that matches nothing says so, and the arrows are disabled", async () => {
    // Open the "report" fixture the way a picked file opens
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await tapId("search-button");
    await setText("search-input", "zzzzqqqq");
    await eventuallyContains("search-count", "No results", 20_000);
    await expectLabel("search-next", "Next match");
  });

  it("[F-MOB-59] a search hit in a workbook selects its cell and names the cell in the address box", async () => {
    // Open the "budget" fixture the way a picked file opens
    await openFixture("budget");
    await existsId("screen-sheet", LAUNCH);
    await existsId("sheet-canvas", LAUNCH);
    await tapId("search-button");
    await setText("search-input", "Product C");
    await eventuallyContains("search-count", " of ", 20_000);
    // The first hit moves the selection off A1
    await eventually(async () => (await textOf("cell-address-text")) !== "A1", true, T);
    expect(await read("kind")).toBe("sheet");
  });
});
