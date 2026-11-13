// The app's life (plan MOB-35 `09-lifecycle`): background and return, the system's low-memory signal, and the engine dying. The
// supervisor restarts it with back-off and gives up after three deaths in a minute (core's `nextRestart`).
import { device } from "detox";
import { LAUNCH, T, ask, command, dismissWarnings, eventually, existsId, expectLabel, expectRead, launchFresh, openFixture, read, seeDrawnPage, seeId, seeText, setText, tapId } from "../support/driver";

describe("lifecycle", () => {
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-64] going to the background and coming back keeps the reader's place and the document", async () => {
    // Open the "report" fixture the way a picked file opens
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await tapId("position-chip");
    await setText("goto-input", "3");
    await tapId("goto-go");
    await expectLabel("position-chip", "3 / 8");
    // Home screen, then back to the app without relaunching it
    await device.sendToHome();
    await device.launchApp({ newInstance: false });
    await expectLabel("position-chip", "3 / 8", LAUNCH);
    await expectRead("active", "Quarterly report.docx");
    await expectRead("status", "ready");
  });

  it("[F-MOB-65] a memory warning empties the host's bitmap cache and the document stays readable", async () => {
    await openFixture("report");
    await seeDrawnPage(LAUNCH);
    // Pages were drawn, so the host holds bitmaps
    await eventually(async () => Number(await read("render-bytes")) > 0, true, T);
    await command({ cmd: "memwarn" });
    expect(await read("render-bytes")).toBe("0");
    // The page on screen is still there and a page that is asked for again is drawn again
    await existsId("page-canvas");
    await tapId("position-chip");
    await setText("goto-input", "5");
    await tapId("goto-go");
    await expectLabel("position-chip", "5 / 8");
    await seeDrawnPage();
  });

  it("[F-MOB-66] when the engine dies the app recovers: it restarts, says so, and the document can be opened again", async () => {
    // Open the "report" fixture the way a picked file opens
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await dismissWarnings(500);
    const epoch = Number(await read("epoch"));
    await command({ cmd: "crash" });
    // The notice lasts a few seconds, so it is looked for first; then a new engine (the epoch counts starts) with nothing open
    await seeText("The viewer restarted.");
    await eventually(async () => Number(await read("epoch")) > epoch, true, T);
    await expectRead("status", "ready");
    await expectRead("restarted", "true");
    await expectRead("docs", "0");
    await seeId("open-file-button", LAUNCH);
    await openFixture("budget");
    await existsId("screen-sheet", LAUNCH);
  });

  it("[F-MOB-67] an engine that keeps dying is given up on after three restarts: the stopped screen offers Restart, which starts it again", async () => {
    // Four deaths in a row: the first three restart it (after 0, 500 and 2000 ms), the fourth stays down
    for (let i = 0; i < 3; i++) await command({ cmd: "crash" });
    // The app must report status = "ready"
    await expectRead("status", "ready");
    await command({ cmd: "crash" });
    await expectRead("status", "stopped");
    await existsId("engine-stopped", LAUNCH);
    await seeText("The viewer stopped. Restart ViewDocs to continue.");
    await tapId("engine-restart");
    await expectRead("status", "ready");
    await seeId("open-file-button", LAUNCH);
  });

  it("[F-MOB-68] a liveness probe on a healthy engine answers true and changes nothing on screen", async () => {
    // Open the "deck" fixture the way a picked file opens
    await openFixture("deck");
    await existsId("screen-slides", LAUNCH);
    await dismissWarnings(500);
    expect(await read("epoch")).toBe("2");
    // The probe is a bounded call into the engine; it answers true and does not restart anything
    expect(await ask({ cmd: "probe" })).toBe("true");
    await expectRead("status", "ready");
    expect(await read("epoch")).toBe("2");
  });
});
