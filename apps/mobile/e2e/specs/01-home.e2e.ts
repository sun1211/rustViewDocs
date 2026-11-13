// Home screen, opening files and recents (plan MOB-35 `01-home`). Fixtures are the documents desktop's E2E uses, made by the same script.
import { device } from "detox";
import { seeDrawnPage, LAUNCH, T, dismissWarnings, existsId, expectRead, launchFresh, notSeeId, openFixture, pickFixture, read, relaunch, seeId, seeText, tapId } from "../support/driver";

describe("home", () => {
  // Each test starts from a wiped app, so what an earlier test opened cannot leak into the next
  // Fixtures are the documents desktop's end-to-end suite uses, copied into the app bundle at build time
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-20] a fresh install shows the home screen with the open button, the supported formats and no recent files", async () => {
    // A fresh install has no recents, so the recent list must not exist at all
    await seeId("open-file-button");
    await seeText("Open a document");
    await seeText("Word");
    await seeText("PowerPoint");
    await notSeeId("recent-list");
    expect(await read("status")).toBe("ready");
  });

  it("[F-MOB-21] the Open file button asks the picker and opens what it answers: the first page is drawn", async () => {
    // The picker double answers with the fixture copied into the sandbox, exactly as the system picker would
    await pickFixture("report");
    await tapId("open-file-button");
    // The document's warnings dialog (a replaced font) covers the screen until it is dismissed
    await dismissWarnings(LAUNCH);
    // The Word screen replaces the home screen (a layout container has no pixels of its own, so it is checked for existing) and draws page 1
    await existsId("screen-word", LAUNCH);
    await seeDrawnPage(LAUNCH);
    await expectRead("active", "Quarterly report.docx");
    await expectRead("kind", "word");
    expect(Number(await read("count"))).toBeGreaterThan(1);
  });

  it("[F-MOB-22] a cancelled picker leaves the home screen as it was", async () => {
    // No answer is queued, so the E2E picker double cancels
    await tapId("open-file-button");
    await seeId("open-file-button");
    expect(await read("docs")).toBe("0");
  });

  it("[F-MOB-23] an opened file is remembered: it is listed newest first on the home screen after the app restarts", async () => {
    // Two opens, then a restart: the recents come back from the settings file, newest first
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await openFixture("budget");
    await expectRead("docs", "2");
    await relaunch();
    // Settings were saved behind the scenes; the engine reads them again on start
    await seeId("recent-list", LAUNCH);
    await expectRead("recents", "Budget 2026.xlsx|Quarterly report.docx", T);
    await device.terminateApp();
  });
});
