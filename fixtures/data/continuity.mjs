// P10-06: the real v1.0 on a data folder that v2 uses too. Prints what v1.0 shows its user, as JSON.
// Usage: node continuity.mjs <apps/desktop of a built v1.0> <data folder> <change|look> <Word file> <workbook> [more files…]
//   change = first turn every choice of the menu once; look = change nothing
import { createRequire } from "node:module";
import { join } from "node:path";

const [root, data, mode, word, sheet, ...others] = process.argv.slice(2);
const require = createRequire(join(root, "package.json"));
const { _electron: electron } = require("playwright-core");
/** The choices of the menu, for a text document and for a workbook. */
const OF_WORD = ["layout", "markup", "field-codes", "paper", "theme", "status"], OF_SHEET = ["gridlines"];

const app = await electron.launch({
  executablePath: require("electron"),
  args: [join(root, "dist/main/main.cjs"), "--e2e"],
  env: { ...process.env, VIEWDOCS_DATA_DIR: data, VIEWDOCS_E2E_PICK: "" },
});
const page = await app.firstWindow();
// Wide enough for the desktop layout: the sidebar of a narrow window is not saved
await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setContentSize(1280, 860); });
const id = (name) => page.locator(`[data-testid="${name}"]`);
await id("empty-state").waitFor();

/** Opens a file as the user does, and closes the notes about it. */
async function open(path, element) {
  await app.evaluate((_electron, picked) => { process.env.VIEWDOCS_E2E_PICK = picked; }, path);
  await page.keyboard.press("ControlOrMeta+o");
  await id(element).first().waitFor({ timeout: 25000 });
  // They come a moment after the first page, or not at all
  await id("warnings-ok").click({ timeout: 1500 }).catch(() => {});
}
/** The menu, open. */
async function menu() {
  if ((await id("more-menu").count()) === 0) await id("more-button").click();
  await id("more-menu").waitFor();
}
/** Chooses each entry once, or reads the word behind it. */
async function entries(names) {
  const shown = {};
  for (const name of names) {
    if (mode === "change") {
      await menu();
      await id(`more-${name}`).click();
    }
    // The new word is there when the menu is opened again
    await page.waitForTimeout(200);
    await menu();
    shown[name] = (await id(`more-${name}`).innerText()).split("\n").pop().trim();
  }
  await page.keyboard.press("Escape");
  return shown;
}

const recents = await id("recent-item").allInnerTexts();
await open(word, "page-canvas");
const ofWord = await entries(OF_WORD);
if (mode === "change") await id("sidebar-toggle").click();
// As above: the button is drawn again a moment later
await page.waitForTimeout(200);
const sidebar = await id("sidebar-toggle").getAttribute("aria-pressed");
await open(sheet, "sheet-canvas");
const ofSheet = await entries(OF_SHEET);
for (const path of others) await open(path, "page-canvas");
// What was chosen is written a moment later
await page.waitForTimeout(1000);
await app.close();
console.log(JSON.stringify({ recents: recents.map((text) => text.split("\n")[0]), menu: { ...ofWord, ...ofSheet }, sidebar }));
// Something of the driver stays open and would keep this program for ever
process.exit(0);
