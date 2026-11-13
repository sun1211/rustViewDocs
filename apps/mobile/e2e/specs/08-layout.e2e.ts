// Layout and appearance (plan MOB-35 `08-layout`): rotation keeps the reader's place, the app theme follows the choice while pages
// stay white, and the document keeps its place when the screen is reshaped.
import { device } from "detox";
import { LAUNCH, T, dismissWarnings, eventuallyContains, existsId, expectLabel, expectRead, launchFresh, openFixture, seeDrawnPage, setText, tapId } from "../support/driver";

describe("layout", () => {
  beforeEach(async () => {
    // Every test starts upright, whatever the previous one did to the device (the app must be running to be rotated)
    await launchFresh();
    await device.setOrientation("portrait");
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await seeDrawnPage(LAUNCH);
  });

  afterAll(async () => {
    await device.setOrientation("portrait");
  });

  it("[F-MOB-60] rotating to landscape keeps the page being read, and the pages are drawn again for the new width", async () => {
    // Go to page 4, rotate, and the same page is still the current one
    // Press "position-chip"
    await tapId("position-chip");
    await setText("goto-input", "4");
    await tapId("goto-go");
    await expectLabel("position-chip", "4 / 8");
    await device.setOrientation("landscape");
    await expectLabel("position-chip", "4 / 8", T);
    await seeDrawnPage();
    await device.setOrientation("portrait");
    await expectLabel("position-chip", "4 / 8", T);
  });

  it("[F-MOB-61] the dark theme changes the app, not the paper: the theme is saved and the pages stay drawn", async () => {
    // Theme cycles Auto, Light, Dark: two presses reach Dark
    // Press "more-button"
    await tapId("more-button");
    await expectLabel("more-theme", "Theme, Auto");
    await tapId("more-theme");
    await tapId("more-button");
    await tapId("more-theme");
    await expectRead("theme", "dark");
    await tapId("more-button");
    await expectLabel("more-theme", "Theme, Dark");
    await tapId("more-theme");
    await seeDrawnPage();
    await eventuallyContains("position-text", "/ 8");
  });

  it("[F-MOB-62] the status bar and the top bar do not overlap: the file chip is reachable below the system clock", async () => {
    // Tapping the chip only works if the safe-area inset moved the top bar below the status bar and the notch
    await tapId("file-chip");
    await existsId("info-modal");
    await tapId("info-done");
    await dismissWarnings(500);
  });
});
