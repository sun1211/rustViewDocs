// Fractional display scaling (Windows at 125% and 150% give a pixel ratio of 1.25 and 1.5): pages are rounded up to whole device pixels, so a page that fits
// the width can be a device pixel wider than the room, and the viewport's integer `clientWidth` can overstate the real width by half a pixel. Either made the
// paged viewport scroll sideways for a document that fits (a stray horizontal scrollbar at about half of all window widths at 1.5x). A document that fits the
// width must not scroll sideways at any window width, and one zoomed in must still scroll.
import { app, check, fixtures, goHome, openAndWait, page, press, suite, test } from "../lib/harness.mjs";

/** Window widths to try: the desktop layout every two pixels (both parities of the fractional width), then some tablet and phone widths. */
const WIDTHS = [...Array.from({ length: 31 }, (_, i) => 1200 + i * 2), 1111, 1001, 900, 861, 768, 700, 601, 480];

/** Sets the window's content size and lets the layout settle. The shared `resize` waits for `innerWidth` to equal the width, which a fractional pixel ratio cannot always give (the size is whole device pixels). */
async function setSize(width, height) {
  // 1. The window takes the size in DIPs; 2. the viewer's resize observers and the fit zoom need a moment
  await app().evaluate(({ BrowserWindow }, [w, h]) => { BrowserWindow.getAllWindows()[0].setContentSize(w, h); }, [width, height]);
  await page().waitForTimeout(600);
}

/** The paged viewport's sideways scrolling: the height of a horizontal scrollbar and how far the content can move sideways. */
const sideways = () => page().locator('[data-testid="paged-viewport"]').evaluate((v) => ({ bar: v.offsetHeight - v.clientHeight, room: v.scrollWidth - v.clientWidth, dpr: window.devicePixelRatio }));

for (const dpr of [1.25, 1.5]) {
  await suite(`Fractional scaling at ${dpr}x`, { argv: [`--force-device-scale-factor=${dpr}`] }, async () => {
    await test(`[F-DESK-196] a Word page at fit width never makes the viewport scroll sideways at ${dpr}x, at any window width`, async () => {
      // 1. The document opens at "fit width", the default, and the window really has the fractional pixel ratio
      await openAndWait(fixtures().report, "Quarterly report.docx");
      check((await sideways()).dpr === dpr, `the window runs at ${dpr}x (${(await sideways()).dpr})`);
      // 2. At every width the content is no wider than the viewport and there is no horizontal scrollbar
      const bad = [];
      for (const width of WIDTHS) {
        await setSize(width, 800);
        const m = await sideways();
        if (m.bar > 0 || m.room > 0) bad.push(`${width}px: scrollbar ${m.bar}, sideways room ${m.room}`);
      }
      check(bad.length === 0, `${bad.length} of ${WIDTHS.length} widths scroll sideways at ${dpr}x: ${bad.slice(0, 6).join("; ")}`);
      await setSize(1280, 860);
    });

    await test(`[F-DESK-196] a page zoomed in beyond the width still scrolls sideways at ${dpr}x (the fix does not hide real overflow)`, async () => {
      // 1. Zoom in three steps from fit width: the pages are now clearly wider than the viewport
      for (const key of ["ControlOrMeta+=", "ControlOrMeta+=", "ControlOrMeta+="]) await press(key);
      await page().waitForTimeout(800);
      // 2. The content can move sideways and the scrollbar is there
      const m = await sideways();
      check(m.room > 50 && m.bar > 0, `zoomed in: sideways room ${m.room}, scrollbar ${m.bar}`);
      await goHome();
    });
  });
}
