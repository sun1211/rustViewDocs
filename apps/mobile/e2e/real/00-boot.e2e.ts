// The shipping build, with no test seam (plan MOB-35 `real/00-boot`, ADR 0028): it starts cold several times, shows the home screen
// with nothing recent, survives the background, and carries none of the test hooks. Only what a user can do is used here: the system
// picker cannot be driven, so opening a document is covered by the E2E-build suite, not by this one.
import { by, device, element, expect as detoxExpect, waitFor } from "detox";

/** Patience for a cold start of a Release build (embedded bundle, engine boot). */
const COLD = 60_000;

/** The home screen's Open file button is on screen. */
async function seeHome(): Promise<void> {
  await waitFor(element(by.id("open-file-button"))).toBeVisible().withTimeout(COLD);
}

describe("shipping build", () => {
  beforeAll(async () => {
    // A fresh install: no settings, no recent files from an earlier run
    await device.launchApp({ delete: true, newInstance: true });
  });

  it("[F-MOB-80] cold starts show the home screen every time, with nothing recent and none of the test seam", async () => {
    // Three cold starts in a row: each boots the engine from nothing
    for (let i = 0; i < 3; i++) {
      await device.launchApp({ newInstance: true });
      await seeHome();
    }
    // A fresh install has no recent files, and the command overlay of the E2E build does not exist
    await detoxExpect(element(by.id("recent-list"))).not.toExist();
    await detoxExpect(element(by.id("e2e-toggle"))).not.toExist();
    await detoxExpect(element(by.id("e2e-result"))).not.toExist();
  });

  it("[F-MOB-81] going to the background and coming back leaves the home screen as it was", async () => {
    await seeHome();
    // Home screen of the device, then back to the app without relaunching it
    await device.sendToHome();
    await device.launchApp({ newInstance: false });
    await seeHome();
    await waitFor(element(by.text("Open a document"))).toBeVisible().withTimeout(COLD);
  });
});
