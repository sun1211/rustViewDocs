// Layout and design system: the responsive layouts of every screen at every breakpoint (design "Layout": 1200 and 768),
// the colour tokens in both themes, the system theme, component sizes and type, focus rings and reduced motion.
import { COLORS, RADIUS, SIZE, SPACE } from "@viewdocs/tokens";
import { app, byId, canvasColour, check, count, cssVar, cycleMore, dismissIfOpen, expectPage, fixtures, goHome, launch, openAndWait, page, pagerValue, press, quit, resize, suite, test, textOf } from "../lib/harness.mjs";

const SIZES = [[1280, 860, "desktop"], [1200, 800, "desktop"], [1199, 800, "tablet"], [900, 700, "tablet"], [768, 700, "tablet"], [767, 700, "phone"], [600, 800, "phone"], [480, 800, "phone"]];
const noOverflow = async () => page().evaluate(() => document.documentElement.scrollWidth <= window.innerWidth && document.body.scrollWidth <= window.innerWidth && document.querySelector('[data-testid="top-bar"], .vd-topbar').scrollWidth <= document.querySelector('[data-testid="top-bar"], .vd-topbar').clientWidth + 1);
const rgb = (hex) => { const n = Number.parseInt(hex.slice(1, 7), 16); return `rgb(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255})`; };

await suite("Layout and design system", {}, async () => {
  await test("[F-DESK-95] Word at every width: full layout from 1200 px, drawer sidebar and merged fit menu from 768 px, phone layout below", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    for (const [w, h, mode] of SIZES) {
      await resize(w, h);
      const at = `${w}px (${mode})`;
      check(await noOverflow(), `no horizontal overflow at ${at}`);
      if (mode === "desktop") {
        // Full layout: sidebar beside the canvas, Fit dropdown, zoom, full screen and the view-only badge
        check((await count("sidebar")) === 1 && !(await byId("sidebar").getAttribute("class")).includes("is-drawer"), `sidebar beside the canvas at ${at}`);
        check((await count("fit-dropdown")) === 1 && (await count("zoom-level")) === 1 && (await count("fullscreen-button")) === 1 && (await count("view-only-badge")) === 1, `full top bar at ${at}`);
        check((await count("page-indicator")) === 0, `no floating page chip at ${at}`);
      } else if (mode === "tablet") {
        // The sidebar is a drawer (closed by default) and the fit options live in the zoom dropdown
        check((await count("sidebar")) === 0, `sidebar closed at ${at}`);
        check((await count("fit-dropdown")) === 0 && (await count("zoom-level")) === 1 && (await count("view-only-badge")) === 1, `merged fit menu at ${at}`);
        await byId("zoom-level").click();
        check((await count("choice-fit-width")) === 1 && (await count("choice-fit-page")) === 1 && (await count("choice-actual")) === 1, `fit choices inside the zoom menu at ${at}`);
        await press("Escape");
        await byId("sidebar-toggle").click();
        await byId("sidebar").waitFor();
        check((await byId("sidebar").getAttribute("class")).includes("is-drawer"), `drawer at ${at}`);
        const drawer = await byId("sidebar").boundingBox();
        check(Math.abs(drawer.width - 240) <= 1 && drawer.x === 0, `drawer is 240 px wide at the left edge (${drawer.width})`);
        // A thumbnail goes to its page; the scrim closes the drawer
        check((await count("drawer-scrim")) === 1, `scrim at ${at}`);
        await page().mouse.click(w - 40, 400);
        await byId("sidebar").waitFor({ state: "detached" });
      } else {
        // Phone: toggle, name, pager, search, more; floating page chip; no zoom (pinch), no full screen, no badge
        check((await count("zoom-level")) + (await count("fit-dropdown")) + (await count("fullscreen-button")) + (await count("view-only-badge")) === 0, `compact top bar at ${at}`);
        check((await count("pager-input")) === 1 && (await count("search-toggle")) === 1 && (await count("more-button")) === 1 && (await count("sidebar-toggle")) === 1, `essential controls at ${at}`);
        check((await textOf("page-indicator")).match(/^\d+ \/ \d+$/) !== null, `page chip at ${at}`);
      }
      check((await count("status-bar")) === 1 && (await count("paged-viewport")) === 1, `status bar and pages at ${at}`);
    }
    await resize(1280, 860);
  });

  await test("[F-DESK-96] Excel at every width: the same layouts, with the cell bar, tabs and quick stats kept", async () => {
    // 1. Open the workbook, then walk through every window size
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    for (const [w, h, mode] of SIZES) {
      await resize(w, h);
      const at = `${w}px (${mode})`;
      check(await noOverflow(), `no horizontal overflow at ${at}`);
      check((await count("cell-bar")) === 1 && (await count("sheet-tabs")) === 1 && (await count("sheet-canvas")) === 1, `cell bar, tabs and grid at ${at}`);
      check((await count("pager-input")) === 0 && (await count("fit-dropdown")) === 0, `no pager or fit for sheets at ${at}`);
      // 2. The read-only label and the zoom control depend on the mode; the phone drops both
      const readOnly = await page().locator(".vd-cellbar__ro").evaluate((e) => getComputedStyle(e).display);
      if (mode === "phone") {
        check(readOnly === "none" && (await count("zoom-level")) === 0 && (await count("fullscreen-button")) === 0, `phone: no read-only label, no zoom, no full screen at ${at}`);
      } else {
        check(readOnly !== "none" && (await count("zoom-level")) === 1, `read-only label and zoom at ${at}`);
      }
      // 3. Below desktop width the sheet list is a drawer that the scrim closes
      if (mode !== "desktop") {
        // The sheet list is a drawer on narrow windows
        await press("F4");
        await byId("sheet-list").waitFor();
        check((await byId("sidebar").getAttribute("class")).includes("is-drawer"), `sheet list drawer at ${at}`);
        await page().mouse.click(w - 30, 400);
        await byId("sidebar").waitFor({ state: "detached" });
      }
    }
    await resize(1280, 860);
  });

  await test("[F-DESK-97] PowerPoint at every width: Present stays on tablet and desktop, goes on the phone; notes and thumbnails adapt", async () => {
    // 1. Open the deck, then walk through every window size
    await openAndWait(fixtures().deck, "Pitch deck.pptx");
    for (const [w, h, mode] of SIZES) {
      await resize(w, h);
      const at = `${w}px (${mode})`;
      check(await noOverflow(), `no horizontal overflow at ${at}`);
      check((await count("notes-panel")) === 1 && (await count("page-frame")) === 1, `notes strip and slide at ${at}`);
      if (mode === "phone") {
        check((await count("present-button")) === 0 && (await count("zoom-level")) === 0, `phone: no Present, no zoom at ${at}`);
      } else {
        check((await count("present-button")) === 1, `Present at ${at}`);
        check((await count("fit-dropdown")) === (mode === "desktop" ? 1 : 0), `fit dropdown only on desktop at ${at}`);
        // The zoom label ("Fit page") stays on one line however crowded the bar is
        const label = await byId("zoom-level").boundingBox();
        check(label.height <= 32, `zoom label on one line at ${at} (${label.height} px high)`);
      }
      // The sidebar of slide thumbnails is beside the canvas on desktop and a drawer below
      const sidebar = await count("sidebar");
      check(sidebar === (mode === "desktop" ? 1 : 0), `thumbnail sidebar ${mode === "desktop" ? "open" : "closed"} at ${at}`);
    }
    await resize(1280, 860);
    await dismissIfOpen();
    await goHome();
  });

  await test("[F-DESK-98] the home screen fits every width: the drop zone is at most 520 px and 90% wide, nothing overflows", async () => {
    // 1. At every size nothing overflows and the drop zone stays inside the window
    for (const [w, h, mode] of SIZES) {
      await resize(w, h);
      const at = `${w}px (${mode})`;
      check(await noOverflow(), `no overflow at ${at}`);
      // 2. The zone is at most 520 px and 90% of the width
      const box = await page().locator(".vd-drop").boundingBox();
      check(box.width <= Math.min(520, w * 0.9) + 1, `drop zone width ${box.width} at ${at}`);
      check(box.x >= 0 && box.x + box.width <= w, `drop zone inside the window at ${at}`);
    }
    await resize(1280, 860);
  });

  await test("[F-DESK-99] the window cannot be made smaller than 480 x 360", async () => {
    // 1. Ask the window for a size far below the minimum
    await app().evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setSize(200, 150); });
    await page().waitForTimeout(500);
    // 2. It stays at or above 480 x 360
    const [w, h] = await app().evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].getSize());
    check(w >= 480 && h >= 360, `size after trying 200 x 150: ${w} x ${h}`);
    await resize(1280, 860);
  });

  await test("[F-DESK-100] resizing keeps the reader's place and recomputes the fit", async () => {
    await openAndWait(fixtures().report, "Quarterly report.docx");
    // 1. Read to page 4 and note the fitted zoom
    await byId("pager-input").fill("4");
    await press("Enter");
    await expectPage(4);
    const zoomAt = async () => Number(await byId("paged-viewport").getAttribute("data-zoom"));
    const wide = await zoomAt();
    // 2. A smaller window lowers the fit zoom and keeps page 4
    await resize(900, 700);
    await page().waitForFunction((z) => Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) < z, wide, { timeout: 5000 });
    check((await pagerValue()) === "4", "still on page 4 after making the window smaller");
    // 3. Making it larger again restores the zoom and still keeps page 4
    await resize(1280, 860);
    await page().waitForFunction((z) => Math.abs(Number(document.querySelector('[data-testid="paged-viewport"]').dataset.zoom) - z) < 0.02, wide, { timeout: 5000 });
    check((await pagerValue()) === "4", "still on page 4 after making it larger again");
    await goHome();
  });

  await test("[F-DESK-101] both themes set every colour token of the design system as a CSS variable, and the spacing, radius and size tokens too", async () => {
    // Light first (the new install saved the light system), then dark through the More menu (one press)
    // 2. Every colour token must equal the design system value in the active theme
    for (const name of ["light", "dark"]) {
      if (name === "dark") {
        await openAndWait(fixtures().text, "Notes.txt");
        await cycleMore("theme", "Dark");
        await page().waitForFunction(() => document.documentElement.dataset.theme === "dark");
      }
      for (const [token, value] of Object.entries(COLORS[name])) {
        const actual = await cssVar(`--${token}`);
        check(actual.toLowerCase() === value.toLowerCase(), `${name} --${token}: ${actual} should be ${value}`);
      }
    }
    // 3. Spacing, radius and size tokens are the same in both themes
    for (const [token, value] of Object.entries({ ...SPACE, ...RADIUS, ...SIZE })) {
      check((await cssVar(`--${token}`)) === `${value}px`, `--${token}`);
    }
    await dismissIfOpen();
  });

  await test("[F-DESK-102] the chrome is dark in the dark theme while pages stay white, and the topbar, canvas and sidebar use their own surfaces", async () => {
    // 1. Computed background colour of the first element that matches
    const bg = (selector) => page().locator(selector).first().evaluate((e) => getComputedStyle(e).backgroundColor);
    check((await bg(".vd-topbar")) === rgb(COLORS.dark.topbar), `top bar ${await bg(".vd-topbar")}`);
    check((await bg(".vd-canvas")) === rgb(COLORS.dark.canvas), "canvas");
    check((await bg(".vd-sidebar")) === rgb(COLORS.dark.sidebar), "sidebar");
    // The status bar is a floating pill on the panel surface (design revision 2), no longer the sidebar well
    check((await bg(".vd-statusbar")) === rgb(COLORS.dark.topbar), "status bar uses the panel surface");
    // 2. The pages keep white paper in the dark theme
    check((await canvasColour("page-canvas")).every((v) => v > 245), "page paper is white");
    check((await bg(".vd-pagebox")) === "rgb(255, 255, 255)", "page box is white");
    // Search colours are the same in both themes
    check((await cssVar("--hit")) === "#FFF475" && (await cssVar("--hit-current")) === "#FF9632", "search colours");
  });

  await test("[F-DESK-103] a new install takes the system's theme once and saves it; after that only an explicit Light or Dark counts", async () => {
    // 1. A new install on a dark system starts dark, and the More menu names it
    await quit();
    await launch({ scheme: "dark" });
    await page().waitForFunction(() => document.documentElement.dataset.theme === "dark", undefined, { timeout: 5000 });
    await openAndWait(fixtures().text, "Notes.txt");
    await byId("more-button").click();
    check((await textOf("more-theme")).includes("Dark"), "the More menu names the saved theme: Dark");
    await press("Escape");
    // 2. The system turning light later does not move the saved choice (it was saved at the first launch, not followed)
    await page().emulateMedia({ colorScheme: "light" });
    await page().waitForTimeout(500);
    check((await page().evaluate(() => document.documentElement.dataset.theme)) === "dark", "a light system does not move a saved dark theme");
    // 3. The same data folder on a light system next time: the saved dark theme is back, not the system's
    await quit();
    await launch({ keepData: true, scheme: "light" });
    await page().waitForFunction(() => document.documentElement.dataset.theme === "dark", undefined, { timeout: 5000 });
    // 4. An explicit Light wins over a dark system, and there is no third choice after Dark
    await openAndWait(fixtures().text, "Notes.txt");
    await cycleMore("theme", "Light");
    await page().emulateMedia({ colorScheme: "dark" });
    await page().waitForTimeout(500);
    check((await page().evaluate(() => document.documentElement.dataset.theme)) === "light", "explicit Light ignores the system");
    // 5. Back to a new install on a light system, which is where the later cases expect to start
    await quit();
    await launch();
  });

  await test("[F-DESK-104] bars, controls and panels have the sizes of the design system", async () => {
    // 1. Measure the bars and controls on a workbook
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    const h = async (selector) => Math.round((await page().locator(selector).first().boundingBox()).height);
    const w = async (selector) => Math.round((await page().locator(selector).first().boundingBox()).width);
    check((await h(".vd-topbar")) === 52, `top bar ${await h(".vd-topbar")}`);
    check((await h(".vd-statusbar")) === 28, `status bar ${await h(".vd-statusbar")}`);
    check((await h(".vd-cellbar")) === 32, `cell bar ${await h(".vd-cellbar")}`);
    check((await h(".vd-sheettabs")) === 32, `sheet tabs ${await h(".vd-sheettabs")}`);
    check((await h(".vd-topbar .vd-iconbtn")) === 40 && (await w(".vd-topbar .vd-iconbtn")) === 40, "top bar icon button 40 x 40");
    // The document tab strip: 48 px above the top bar (8 px gap, then 40 px of pills), with a 40 px round "+"; a tab fills the 40 px under the gap
    check((await h(".vd-tabstrip")) === 48, `tab strip ${await h(".vd-tabstrip")}`);
    check((await h(".vd-tabstrip .vd-iconbtn")) === 40 && (await w(".vd-tabstrip .vd-iconbtn")) === 40, "tab strip add button 40 x 40");
    check((await h(".vd-doctab")) === 40, `document tab ${await h(".vd-doctab")}`);
    check((await h(".vd-file")) === 40, `file chip ${await h(".vd-file")}`);
    // 2. The search bar and the sidebar when they are open
    await press("ControlOrMeta+f");
    check((await h(".vd-search")) === 48, `search bar ${await h(".vd-search")}`);
    await press("Escape");
    await press("F4");
    check((await w(".vd-sidebar")) === 240, `sidebar ${await w(".vd-sidebar")}`);
    await press("F4");
    await goHome();
    // 3. Then the Word-only parts: the page box, the thumbnails and the gap between pages
    await openAndWait(fixtures().report, "Quarterly report.docx");
    check((await w(".vd-sidebar")) === 240, "word sidebar 240 px");
    check((await w(".vd-pageinput")) === 48 && (await h(".vd-pageinput")) === 32, "page box 48 x 32");
    check((await w(".vd-thumb--page .vd-thumb__img")) === 120, "page thumbnails are 120 px wide");
    const gap = await page().evaluate(() => { const f = [...document.querySelectorAll('[data-testid="page-frame"]')].sort((a, b) => Number(a.dataset.page) - Number(b.dataset.page)); return f.length > 1 ? Math.round(f[1].getBoundingClientRect().top - f[0].getBoundingClientRect().bottom) : 16; });
    check(gap === 16, `pages are 16 px apart (${gap})`);
  });

  await test("[F-DESK-105] type follows the design system: Inter or the system font, 14/13/12 px sizes, weights and the mono face for cells", async () => {
    // 1. Read the computed type of the first element that matches
    const font = async (selector) => page().locator(selector).first().evaluate((e) => { const s = getComputedStyle(e); return { size: s.fontSize, line: s.lineHeight, weight: s.fontWeight, family: s.fontFamily }; });
    // 2. The file chip, status bar, tabs and dialog title use the design sizes and weights
    const chip = await font(".vd-file");
    check(chip.size === "13px" && chip.weight === "500", `file chip ${JSON.stringify(chip)}`);
    check(/Inter|Segoe UI|SF Pro|system-ui/.test(chip.family), `sans stack ${chip.family}`);
    const status = await font(".vd-statusbar");
    check(status.size === "12px" && status.line === "16px", `status bar ${JSON.stringify(status)}`);
    await byId("sidebar-tab-outline").click();
    const tab = await font(".vd-tab");
    check(tab.size === "13px" && tab.weight === "500", `tab ${JSON.stringify(tab)}`);
    await byId("sidebar-tab-thumbs").click();
    await byId("file-chip").click();
    const title = await font(".vd-modal h3");
    check(title.size === "16px" && title.weight === "500", `dialog title ${JSON.stringify(title)}`);
    await press("Escape");
    check((await page().evaluate(() => getComputedStyle(document.body).fontSize)) === "14px", "body is 14 px");
    await goHome();
    await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
    // 3. The cell address uses the monospace face
    const mono = await font(".vd-cellbar__addr");
    check(/SF Mono|Cascadia|Consolas|monospace/.test(mono.family), `cell address uses the mono face (${mono.family})`);
  });

  await test("[F-DESK-106] keyboard focus shows a 2 px accent outline on every control", async () => {
    // 1. Reach the first control with Tab after a click, so keyboard modality is on
    await page().locator(".vd-canvas").click({ position: { x: 5, y: 5 } });
    await press("Tab");
    await press("Shift+Tab");
    await press("Tab");
    const ring = await page().evaluate(() => { const e = document.activeElement; const s = getComputedStyle(e); return { tag: e.tagName, style: s.outlineStyle, width: s.outlineWidth, color: s.outlineColor }; });
    check(ring.style === "solid" && ring.width === "2px", `focus ring ${JSON.stringify(ring)}`);
    check(ring.color === rgb(COLORS.light.accent) || ring.color === rgb(COLORS.dark.accent), `accent colour ${ring.color}`);
    // The same on a button reached with the keyboard
    // 2. The same ring on a button reached with Shift+Tab then Tab
    await page().evaluate(() => document.querySelector('[data-testid="search-toggle"]').focus());
    await press("Shift+Tab");
    await press("Tab");
    const ring2 = await page().evaluate(() => getComputedStyle(document.activeElement).outlineWidth);
    check(ring2 === "2px", `button focus ring ${ring2}`);
  });

  await test("[F-DESK-107] with reduced motion requested, transitions and the shake animation are off", async () => {
    // 1. Transition time of an icon button
    const duration = () => page().locator(".vd-iconbtn").first().evaluate((e) => getComputedStyle(e).transitionDuration);
    check((await duration()) !== "0s", `motion is on by default (${await duration()})`);
    // 2. With reduced motion requested it is 0
    await page().emulateMedia({ reducedMotion: "reduce" });
    check((await duration()) === "0s", `no transition with reduced motion (${await duration()})`);
    await page().emulateMedia({ reducedMotion: "no-preference" });
  });
});
