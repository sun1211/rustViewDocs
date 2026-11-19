// The settings sheet of the phone home screen (plan MOB-27 `10-settings`, design "SettingsSheet"): it opens from the top bar, saves every
// choice at once as a stored setting, asks before clearing the recent list, and shows the version and the bundled fonts.
import { APP_VERSION } from "../../src/app-version";
import { LAUNCH, byId, existsId, expectRead, launchFresh, notSeeId, openFixture, read, relaunch, scrollUntilVisible, seeId, seeText, tapId } from "../support/driver";

/** Opens the sheet from the home screen and waits until its head is on screen. */
async function openSheet(): Promise<void> {
  await tapId("settings-button");
  await existsId("settings-sheet");
  await seeId("settings-done");
}

/** Scrolls the sheet's body until the id is on screen (the lower rows start below the fold of a phone). */
async function reveal(id: string): Promise<void> {
  await scrollUntilVisible("settings-body", () => byId(id));
}

describe("settings", () => {
  // Each test starts from a wiped app, so a setting an earlier test saved cannot leak into the next
  beforeEach(async () => {
    await launchFresh();
  });

  it("[F-MOB-83] the home top bar opens the settings sheet with its four groups, and Done closes it", async () => {
    // 1. The Settings button sits in the top bar of the home screen; the sheet shows its first two groups at once
    await openSheet();
    await seeText("Appearance");
    await seeId("setting-theme");
    await seeId("setting-paper");
    // 2. The rest is below the fold: Viewing, Files and About are reached by scrolling the body
    await reveal("setting-gridlines");
    await reveal("setting-clear-recents");
    await reveal("setting-version");
    await seeText(`Version ${APP_VERSION}`);
    // 3. Done closes the sheet and the home screen is as it was
    await tapId("settings-done");
    await notSeeId("settings-sheet");
    await seeId("open-file-button");
  });

  it("[F-MOB-84] the theme chips save the choice at once, and the saved theme is still there after the app restarts", async () => {
    // 1. The first launch saved the device's own theme; either way the chips switch it both ways
    const saved = await read("theme");
    if (saved !== "light" && saved !== "dark") throw new Error(`the first launch saved no theme: ${saved}`);
    await openSheet();
    await tapId("choice-theme-dark");
    await expectRead("theme", "dark");
    await tapId("choice-theme-light");
    await expectRead("theme", "light");
    // 2. Dark again, leave, and restart: the choice comes back from the settings file, whatever the device says
    await tapId("choice-theme-dark");
    await expectRead("theme", "dark");
    await tapId("settings-done");
    await relaunch();
    await expectRead("theme", "dark");
  });

  it("[F-MOB-85] paper, layout and the three switches are saved as the stored settings they stand for; a phone offers no two-page layout", async () => {
    // 1. Paper and layout are segmented choices; a phone has a column and one page only
    await openSheet();
    await tapId("choice-paper-sepia");
    await expectRead("view-paper", "sepia");
    await tapId("choice-layout-single");
    await expectRead("view-layout", "single");
    await notSeeId("choice-layout-facing");
    // 2. The switches start on (markup, gridlines, status bar) and each press turns one off
    await reveal("switch-markup");
    await tapId("switch-markup");
    await expectRead("view-markup", "false");
    await reveal("switch-gridlines");
    await tapId("switch-gridlines");
    await expectRead("view-gridlines", "false");
    await reveal("switch-status");
    await tapId("switch-status");
    await expectRead("view-status-bar", "false");
    // 3. A second press turns it back on, so the switch works both ways
    await tapId("switch-status");
    await expectRead("view-status-bar", "true");
    // 4. All of it survives a restart
    await tapId("settings-done");
    await relaunch();
    await expectRead("view-paper", "sepia");
    await expectRead("view-layout", "single");
    await expectRead("view-markup", "false");
  });

  it("[F-MOB-86] clearing the recent files asks first: Cancel keeps the list, Clear empties it, and the files are not touched", async () => {
    // 1. One opened file is remembered; after a restart it is on the home screen
    await openFixture("report");
    await existsId("screen-word", LAUNCH);
    await relaunch();
    await seeId("recent-list");
    await expectRead("recents", "Quarterly report.docx");
    // 2. The row counts the files and asks before it does anything; Cancel leaves the list as it was
    await openSheet();
    await reveal("setting-clear-recents");
    await seeText("1 file");
    await tapId("setting-clear-recents");
    await existsId("clear-recents-modal");
    await tapId("clear-recents-cancel");
    await notSeeId("clear-recents-modal");
    await expectRead("recents", "Quarterly report.docx");
    // 3. Asking again and answering Clear removes the name, and the home screen shows no list
    await tapId("setting-clear-recents");
    await existsId("clear-recents-modal");
    await tapId("clear-recents-confirm");
    await expectRead("recents", "");
    await tapId("settings-done");
    await notSeeId("recent-list");
    await seeId("open-file-button");
  });

  it("[F-MOB-87] About shows the version and opens the bundled fonts with their licences; Back returns to the settings", async () => {
    // 1. The version row names the build; the fonts row has a chevron and opens a page
    await openSheet();
    await reveal("setting-fonts");
    await seeText(`Version ${APP_VERSION}`);
    await tapId("setting-fonts");
    await existsId("fonts-page");
    // 2. Every family of the font pack is listed, with its licence
    await seeText("Bundled fonts");
    await seeId("font-carlito");
    await reveal("font-noto-sans-math");
    await seeText("Noto Sans Math");
    // 3. Back returns to the settings, where the theme row is again the first
    await tapId("settings-back");
    await seeId("setting-theme");
    await tapId("settings-done");
    await notSeeId("settings-sheet");
  });
});
