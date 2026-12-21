// P0-06: drive $SRC v1.0 (--e2e, empty data folder) through every view preference, open 6 files, keep settings.json.
// Also measures R1: footprint of all processes with the 4-page Word file open and idle, 3 runs.
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { copyFileSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const SRC = process.env.VIEWDOCS_SRC, OUT = new URL("..", import.meta.url).pathname;
const root = join(SRC, "apps/desktop");
const { _electron: electron } = createRequire(join(root, "package.json"))("playwright-core");
const work = mkdtempSync("/private/tmp/vd-p006-");
const out = execFileSync("npx", ["vite-node", join(root, "e2e/make-fixtures.mjs"), work], { cwd: SRC, encoding: "utf8" });
const files = JSON.parse(out.split("\n").filter((l) => l.startsWith("{")).pop());
const data = join(work, "data");
const launch = async ({ layout = true } = {}) => {
  const app = await electron.launch({ args: [join(root, "dist/main/main.cjs"), "--e2e"], env: { ...process.env, VIEWDOCS_DATA_DIR: data, VIEWDOCS_E2E_PICK: "" } });
  const page = await app.firstWindow();
  // The content size of the $SRC E2E run: below the desktop breakpoint the sidebar is a drawer and is not saved
  console.log("displays:", JSON.stringify(await app.evaluate(({ BrowserWindow, screen }, layout) => {
    // The first display wide enough for the desktop layout
    const wide = screen.getAllDisplays().find((d) => d.workArea.width >= 1280);
    const win = BrowserWindow.getAllWindows()[0];
    if (wide) win.setBounds({ x: wide.workArea.x + 20, y: wide.workArea.y + 20, width: 1280, height: 860 });
    // On a screen narrower than the desktop breakpoint, lay the page out as if it were wider
    if (!wide && layout) win.webContents.setZoomFactor(0.8);
    return { layout, all: screen.getAllDisplays().map((d) => d.workArea), got: win.getBounds() };
  }, layout)));
  await page.waitForSelector('[data-testid="empty-state"]');
  return { app, page };
};
const id = (page, t) => page.locator(`[data-testid="${t}"]`);
const closeNotices = async (page) => {
  await page.waitForTimeout(700);
  while ((await id(page, "warnings-ok").count()) > 0) { await id(page, "warnings-ok").click(); await page.waitForTimeout(150); }
};
const open = async ({ app, page }, key, selector) => {
  if (!files[key]) throw new Error(`no fixture ${key}: ${Object.keys(files)}`);
  await app.evaluate((_e, p) => { process.env.VIEWDOCS_E2E_PICK = p; }, files[key]);
  await page.keyboard.press("ControlOrMeta+o");
  await id(page, selector).first().waitFor({ timeout: 25000 });
  await closeNotices(page);
};
const more = async (page, item) => {
  await id(page, "more-button").click();
  await id(page, `more-${item}`).click();
  await page.waitForTimeout(250);
  if ((await id(page, "more-menu").count()) > 0) await page.keyboard.press("Escape");
};

const a = await launch();
await open(a, "report", "page-canvas");
for (const item of ["layout", "markup", "field-codes", "paper", "theme", "status"]) await more(a.page, item);
await a.page.keyboard.press("ControlOrMeta+=");
await a.page.waitForTimeout(300);
await open(a, "budget", "sheet-canvas");
await more(a.page, "gridlines").catch(async () => { await more(a.page, "status"); await more(a.page, "gridlines"); });
for (const [key, sel] of [["deck", "page-canvas"], ["manual", "page-canvas"], ["poster", "page-canvas"], ["design", "page-canvas"]]) await open(a, key, sel);
await a.app.close();
// The sidebar choice, in a second session on a Word file, so that nothing opened afterwards sets it again
const b = await launch();
await open(b, "report", "page-canvas");
console.log("sidebar toggle buttons:", await id(b.page, "sidebar-toggle").count(), "window:", await b.page.evaluate(() => innerWidth));
await id(b.page, "sidebar-toggle").click();
await b.page.waitForTimeout(800);
await b.app.close();
const settings = readFileSync(join(data, "settings.json"), "utf8");
copyFileSync(join(data, "settings.json"), join(OUT, "data/v1.0/dev/settings.json"));
console.log(settings);

// R1
const footprint = (pid) => {
  const text = execFileSync("footprint", [String(pid)], { encoding: "utf8" });
  const m = /Footprint:\s+([\d.]+)\s+(KB|MB|GB)/.exec(text);
  return m ? Number(m[1]) * { KB: 1 / 1024, MB: 1, GB: 1024 }[m[2]] : 0;
};
const runs = [];
for (let i = 0; i < 3; i++) {
  const r = await launch({ layout: false });
  await open(r, "report", "page-canvas");
  await r.page.waitForTimeout(20000);
  const rows = execFileSync("ps", ["-axo", "pid=,ppid="], { encoding: "utf8" }).trim().split("\n").map((l) => l.trim().split(/\s+/).map(Number));
  const pids = [r.app.process().pid];
  for (let k = 0; k < pids.length; k++) for (const [pid, ppid] of rows) if (ppid === pids[k]) pids.push(pid);
  const each = pids.map((p) => { try { return footprint(p); } catch { return 0; } });
  runs.push({ processes: pids.length, footprintMb: Math.round(each.reduce((s, v) => s + v, 0) * 10) / 10 });
  await r.app.close();
}
writeFileSync(join(work, "r1.json"), JSON.stringify(runs));
console.log("R1", JSON.stringify(runs));
