// Sharpness: every bitmap the viewer shows is as big as the device pixels it covers and sits on a device pixel, at a plain (1x) and a retina (2x) display and after
// zooming: pages and tiles, thumbnails and the slide grid, the sheet grid and the slide show. A bitmap shown at any other size is resampled by the browser, which
// smears text even for a 1 % mismatch. The text itself is checked for crispness (few soft grey pixels) on the page as it is shown.
import { PNG } from "pngjs";
import { byId, check, fixtures, goHome, openAndWait, page, press, suite, test } from "../lib/harness.mjs";

/** Waits for zoomed bitmaps: they are requested once the zoom has stood still, then drawn. */
const settle = () => page().waitForTimeout(1500);

/** How closely the first element matching the selector is shown pixel for pixel: its bitmap size against the device pixels it covers, and its offset from a device pixel. */
const fit = (selector) => page().locator(selector).first().evaluate((canvas) => {
  const r = canvas.getBoundingClientRect(), dpr = window.devicePixelRatio;
  const frac = (v) => Math.abs(v - Math.round(v));
  return { dpr, bitmap: `${canvas.width}x${canvas.height}`, covers: `${(r.width * dpr).toFixed(2)}x${(r.height * dpr).toFixed(2)}`, wrong: Math.max(Math.abs(canvas.width - r.width * dpr), Math.abs(canvas.height - r.height * dpr)), off: Math.max(frac(r.left * dpr), frac(r.top * dpr)) };
});

/** Checks that the element is shown pixel for pixel and says what was measured when it is not. */
async function expectExact(selector, what) {
  const m = await fit(selector);
  check(m.wrong < 0.02 && m.off < 0.02, `${what}: bitmap ${m.bitmap} covers ${m.covers} device px at ${m.dpr}x (off by ${m.wrong.toFixed(2)}, ${m.off.toFixed(2)} from a device pixel)`);
}

/** The share of dark pixels among the dark and soft grey ones in a text region of the first page: crisp text has many fully dark pixels, blurred text mostly soft grey ones. */
async function darkShare() {
  const box = await page().locator('[data-testid="page-canvas"]').first().boundingBox();
  const png = PNG.sync.read(await page().screenshot({ clip: { x: box.x + box.width * 0.1, y: box.y + box.height * 0.42, width: box.width * 0.6, height: box.height * 0.2 } }));
  let dark = 0, soft = 0;
  // The count starts from nothing and covers every pixel of the screenshot
  // Grey level of each pixel: dark below 90, soft between 90 and 200, the rest is paper or very light
  for (let i = 0; i < png.data.length; i += 4) {
    const g = (png.data[i] + png.data[i + 1] + png.data[i + 2]) / 3;
    if (g < 90) dark++; else if (g < 200) soft++;
  }
  return dark / Math.max(1, dark + soft);
}

for (const dpr of [1, 2]) {
  await suite(`Sharpness at ${dpr}x`, { argv: [`--force-device-scale-factor=${dpr}`] }, async () => {
    await test(`[F-DESK-180] pages are shown pixel for pixel at ${dpr}x, at every zoom and for every kind of document`, async () => {
      // 1. A Word page as opened, then after zooming in and out (the bitmaps follow the zoom once it has settled)
      await openAndWait(fixtures().report, "Quarterly report.docx");
      await settle();
      await expectExact('[data-testid="page-canvas"]', "Word page at fit");
      for (const key of ["ControlOrMeta+=", "ControlOrMeta+=", "ControlOrMeta+-", "ControlOrMeta+0"]) {
        await press(key);
        await settle();
        await expectExact('[data-testid="page-canvas"]', `Word page after ${key}`);
      }
      // 2. Every page of the document sits on device pixels, not just the first
      const pages = await page().locator('[data-testid="page-canvas"]').count();
      for (let i = 0; i < Math.min(pages, 3); i++) await expectExact(`[data-testid="page-frame"][data-page="${i}"] [data-testid="page-canvas"]`, `Word page ${i + 1}`);
      await goHome();
      // 3. The other paged kinds go through the same frame: PDF, vector art and designs
      for (const [file, name] of [[fixtures().manual, "Field manual.pdf"], [fixtures().poster, "Field poster.vectorcraft"], [fixtures().design, "Trail app.figcraft"]]) {
        await openAndWait(file, name);
        await settle();
        await expectExact('[data-testid="page-canvas"]', name);
        await goHome();
      }
    });

    await test(`[F-DESK-181] thumbnails and the slide grid are shown pixel for pixel at ${dpr}x`, async () => {
      // 1. Page thumbnails are 120 CSS px wide: a bitmap of 120 x ratio device pixels, not a small fixed size stretched
      await openAndWait(fixtures().report, "Quarterly report.docx");
      await byId("thumbnail").first().locator("canvas").waitFor({ timeout: 15000 });
      await expectExact('[data-testid="thumbnail"] canvas', "page thumbnail");
      const width = await page().locator('[data-testid="thumbnail"] canvas').first().evaluate((c) => c.width);
      check(width === 120 * dpr, `a page thumbnail is 120 CSS px wide, so ${120 * dpr} device px (got ${width})`);
      await goHome();
      // 2. Slide thumbnails (200 CSS px) and the slide grid, whose cells take the width the grid gives them
      await openAndWait(fixtures().deck, "Pitch deck.pptx");
      await byId("thumbnail").first().locator("canvas").waitFor({ timeout: 15000 });
      await expectExact('[data-testid="thumbnail"] canvas', "slide thumbnail");
      await press("g");
      await page().locator(".vd-slidegrid canvas").first().waitFor({ timeout: 15000 });
      await page().waitForTimeout(600);
      await expectExact(".vd-slidegrid canvas", "slide grid cell");
      await press("Escape");
      await goHome();
    });

    await test(`[F-DESK-182] the sheet grid and the slide show are shown pixel for pixel at ${dpr}x`, async () => {
      // 1. The grid canvas has a backing store of exactly its device pixels
      await openAndWait(fixtures().budget, "Budget 2026.xlsx", "sheet-canvas");
      await expectExact('[data-testid="sheet-canvas"]', "sheet grid");
      await goHome();
      // 2. The slide show frame is requested at the pixels it covers and drawn on them
      await openAndWait(fixtures().deck, "Pitch deck.pptx");
      await byId("present-button").click();
      await byId("show-canvas").waitFor({ timeout: 10000 });
      await page().waitForTimeout(1200);
      await expectExact('[data-testid="show-canvas"]', "slide show frame");
      await press("Escape");
      await goHome();
    });

    await test(`[F-DESK-183] text on a page is crisp at ${dpr}x: most of its ink is dark pixels, not soft grey ones`, async () => {
      // 1. The report's paragraphs at fit width, as the user sees them
      await openAndWait(fixtures().report, "Quarterly report.docx");
      await settle();
      const share = await darkShare();
      // 2. Blurred text measured about 0.29 (plain display) and crisp text about 0.5; the bar sits between, with margin
      check(share >= 0.4, `dark share of the text ink is ${share.toFixed(2)} at ${dpr}x (crisp text is about 0.5 or more, blurred text about 0.3)`);
      await goHome();
    });
  });
}
