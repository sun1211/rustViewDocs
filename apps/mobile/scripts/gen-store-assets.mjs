#!/usr/bin/env node
// Generates the Google Play graphics from the design sources (docs/design): the store icon, the Android launcher icons
// (adaptive layers, monochrome layer, legacy and round PNGs), the feature graphic and the phone screenshots (full-screen captures of the design's phone frames, no captions).
// Inputs: docs/design/icon.svg and the "Mobile" frames of docs/design/viewdocs-design-system.html. Run: node scripts/gen-store-assets.mjs
// Playwright is resolved with require() so a global install (NODE_PATH) works as well as a workspace one.
import { createRequire } from "node:module";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. Paths: this script is apps/mobile/scripts
const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "../../..");
const designDir = join(repoRoot, "docs/design");
const resDir = resolve(here, "../android/app/src/main/res");
const metaDir = resolve(here, "../store/android/metadata/en-US");
const iconDir = resolve(here, "../store/android/icon-sources");

// 2. The launcher background is the design's light canvas
const LAUNCHER_BG = "#F2F3F8";
// Single quotes only: FONT is placed inside style="..." attributes, a double quote would end the attribute early
const FONT = `Inter, 'Segoe UI', system-ui, -apple-system, sans-serif`;

// 3. Play limits the listing text must respect (Play Console: title 30, short description 80, full description 4000, release notes 500)
const TEXT_LIMITS = { "title.txt": 30, "short_description.txt": 80, "full_description.txt": 4000 };

/** Loads Playwright or stops with a readable message (the repository does not depend on it for the app itself). */
function loadPlaywright() {
  const require = createRequire(import.meta.url);
  try {
    // require() honours NODE_PATH, which `npm i -g playwright` relies on
    return require("playwright");
  } catch {
    throw new Error("Playwright is needed to draw the graphics: install it (npm i -g playwright) and set NODE_PATH.");
  }
}

/** Writes a file, creating its folder first. */
function put(file, data) {
  // The folders are created on demand so the script works on a clean checkout
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, data);
}

/** Draws an SVG string to a PNG buffer of the given pixel size; transparent where the SVG is. */
async function svgToPng(page, svg, px) {
  // 1. Pin the SVG to the requested size, whatever width/height its source declares
  const sized = svg.replace(/<svg ([^>]*?)width="[\d.]+" height="[\d.]+"/, `<svg $1width="${px}" height="${px}"`);
  // 2. A bare page with no margin so the screenshot is exactly the SVG
  await page.setViewportSize({ width: px, height: px });
  await page.setContent(`<body style="margin:0;background:transparent">${sized}</body>`);
  // 3. omitBackground keeps the transparency (adaptive layers and the round icon need it)
  return page.screenshot({ type: "png", omitBackground: true, clip: { x: 0, y: 0, width: px, height: px } });
}

/** The icon variants, all derived from the design's icon.svg so the artwork has one source. */
function iconVariants() {
  const src = readFileSync(join(designDir, "icon.svg"), "utf8");
  // 1. The rounded-rectangle badge with its margin is the legacy launcher icon as designed
  const legacy = src;
  // 2. Full bleed: no margin, no rounded corners; Play and the launchers apply their own mask
  const fullBleed = src.replace("translate(40 40) scale(0.9219)", "translate(0 0) scale(1)").replace('rx="224"', 'rx="0"');
  // 3. Round legacy icon: the same full-bleed artwork clipped to a circle
  const round = fullBleed.replace('<rect width="1024" height="1024" rx="0"/>', '<circle cx="512" cy="512" r="512"/>');
  // 4. Adaptive foreground: a 108 dp canvas whose visible window is a 72 dp circle (safe zone 66 dp). The badge is drawn 58 dp wide
  //    so its rounded corners stay inside the circle: 944 is the badge width in icon.svg units (1024 minus the 2 x 40 margin)
  const body = src.slice(src.indexOf("<defs>"), src.lastIndexOf("</svg>"));
  const k = 58 / 944;
  const offset = 54 - 512 * k;
  const foreground = `<svg xmlns="http://www.w3.org/2000/svg" width="108" height="108" viewBox="0 0 108 108"><g transform="translate(${offset} ${offset}) scale(${k})">${body}</g></svg>`;
  // 5. Monochrome layer for themed icons (Android 13+): only the alpha matters. Four tiles, a clear ring and a disc with an eye cut out
  const mono = `<svg xmlns="http://www.w3.org/2000/svg" width="108" height="108" viewBox="0 0 108 108"><defs><mask id="m">
    <rect width="108" height="108" fill="#000"/>
    <g fill="#fff"><rect x="26" y="26" width="26" height="26" rx="6"/><rect x="56" y="26" width="26" height="26" rx="6"/><rect x="26" y="56" width="26" height="26" rx="6"/><rect x="56" y="56" width="26" height="26" rx="6"/></g>
    <circle cx="54" cy="54" r="13.5" fill="#000"/><circle cx="54" cy="54" r="10.5" fill="#fff"/>
    <g fill="none" stroke="#000" stroke-width="1.8" stroke-linecap="round"><path d="M47.5 55.5A7 7 0 0 1 60.5 55.5"/><circle cx="54" cy="54.5" r="2.2"/></g>
    </mask></defs><rect width="108" height="108" fill="#000" mask="url(#m)"/></svg>`;
  return { legacy, fullBleed, round, foreground, mono };
}

/** Writes the store icon and every launcher resource. */
async function makeIcons(page) {
  const v = iconVariants();
  // 1. Play Console icon: 512 x 512, 32-bit PNG, full bleed (Play rounds it itself)
  put(join(metaDir, "images/icon.png"), await svgToPng(page, v.fullBleed, 512));
  // 2. The editable sources travel with the repository so a later change needs no reverse engineering
  put(join(iconDir, "ic_launcher_foreground.svg"), v.foreground);
  put(join(iconDir, "ic_launcher_monochrome.svg"), v.mono);
  put(join(iconDir, "ic_launcher_fullbleed.svg"), v.fullBleed);
  // 3. The background layer colour lives in one place: this script writes it, the adaptive icon XML refers to it by name
  put(join(resDir, "values/colors.xml"), `<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <!-- Background layer of the adaptive launcher icon (the design's light canvas) -->\n    <color name="ic_launcher_background">${LAUNCHER_BG}</color>\n</resources>\n`);
  // 4. Per density: legacy and round icons are 48 dp, adaptive layers are 108 dp (px = dp x density)
  const densities = { mdpi: 1, hdpi: 1.5, xhdpi: 2, xxhdpi: 3, xxxhdpi: 4 };
  for (const [name, scale] of Object.entries(densities)) {
    const dir = join(resDir, `mipmap-${name}`);
    put(join(dir, "ic_launcher.png"), await svgToPng(page, v.legacy, Math.round(48 * scale)));
    put(join(dir, "ic_launcher_round.png"), await svgToPng(page, v.round, Math.round(48 * scale)));
    put(join(dir, "ic_launcher_foreground.png"), await svgToPng(page, v.foreground, Math.round(108 * scale)));
    put(join(dir, "ic_launcher_monochrome.png"), await svgToPng(page, v.mono, Math.round(108 * scale)));
  }
}

/**
 * Runs inside the design sheet's page: fills one phone frame with realistic sample content and adds the Android system bars.
 * The sheet's placeholders ("Lorem ipsum", 5 spreadsheet rows) are replaced here because a store screenshot has to show a
 * document worth reading; the app itself paints the real pages from the engine (design: "the engine paints real content").
 */
function dressFrame({ id, kind }) {
  const frame = document.querySelector(`#${id} > div > div > div`);
  // 1. A 360 x 720 dp phone (a common Android size) with no border: captured at 3x it is 1080 x 2160, the 2:1 maximum Play accepts
  frame.style.cssText += ";width:360px;height:720px;border:0;margin:0;display:flex;flex-direction:column;overflow:hidden;position:relative";
  const shell = frame.querySelector(".vd-shell");
  shell.style.cssText += ";flex:1 1 0;min-height:0;height:auto";
  // The shell sits directly in the frame on the Word screens and inside a .vd-mobile wrapper on the others: stack in its real parent
  const column = shell.parentElement;
  if (column !== frame) column.style.cssText += ";display:flex;flex-direction:column;height:100%;min-height:0";

  // 2. Sample documents. Colours reuse the icon's tiles so the screenshots share the brand
  const chart = `<svg viewBox="0 0 300 120" style="width:100%;margin:10px 0 4px;display:block" role="img" aria-label="Revenue by quarter">
    <g fill="#1B5CC0"><rect x="14" y="62" width="48" height="48" rx="4" opacity=".45"/><rect x="82" y="48" width="48" height="62" rx="4" opacity=".6"/><rect x="150" y="34" width="48" height="76" rx="4" opacity=".8"/><rect x="218" y="12" width="48" height="98" rx="4"/></g>
    <g font-size="10" font-weight="600" fill="currentColor" text-anchor="middle"><text x="38" y="58">2.1</text><text x="106" y="44">2.6</text><text x="174" y="30">3.1</text><text x="242" y="8">3.7</text></g></svg>`;
  const report = `<div style="font:600 10px/1 var(--font-sans);letter-spacing:.1em;color:#1B5CC0">Q3 2026 · FINANCE</div>
    <h4 style="margin:8px 0 6px;font-size:23px;line-height:28px">Quarterly Business Review</h4>
    <p style="font-size:12.5px;line-height:18px">Revenue grew 18% over last year, led by subscriptions. Operating costs stayed flat, so margin improved for the third quarter in a row.</p>
    ${chart}
    <div style="font:500 10px/14px var(--font-sans);color:#5F6368;text-align:center">Revenue by quarter, millions</div>
    <h4 style="margin:14px 0 4px;font-size:15px;line-height:20px">Highlights</h4>
    <ul style="margin:0;padding-left:18px;font-size:12.5px;line-height:19px"><li>Subscriptions reached 62% of revenue</li><li>Support response time down to 4 hours</li><li>Three new regions launched on schedule</li></ul>
    <h4 style="margin:14px 0 4px;font-size:15px;line-height:20px">Outlook</h4>
    <p style="font-size:12.5px;line-height:18px">We expect the next quarter to follow the same pattern, with hiring paced to demand and no change to the price list.</p>`;
  // 3. The search screen needs the hit marks the design already styles (.hit and .cur): the first match is the current one
  let seen = 0;
  const withHits = report.replace(/subscriptions/gi, (w) => `<mark class="${seen++ === 0 ? "cur" : "hit"}">${w}</mark>`);

  // 3b. The search bar must agree with the highlights: the query is the highlighted word and the counter matches the two hits shown
  const field = frame.querySelector(".vd-search__field");
  if (field && kind === "search") {
    field.value = "subscriptions";
    [...frame.querySelectorAll("span")].filter((el) => el.textContent === "3 of 17").forEach((el) => { el.textContent = "1 of 2"; });
  }

  // 4. Word pages: the report on the paper, tighter padding so the page reads at phone width
  frame.querySelectorAll(".vd-paper").forEach((paper) => {
    paper.style.padding = "26px 24px";
    // The sheet's paper is a short placeholder; a real page is taller than the screen, so the canvas crops it at the bottom edge
    paper.style.cssText += ";aspect-ratio:auto;height:auto;min-height:1100px;max-height:none";
    paper.innerHTML = kind === "search" ? withHits : report;
  });

  // 5. Spreadsheet: a budget big enough to fill the screen, the total row selected and its formula shown
  const grid = frame.querySelector(".vd-grid tbody");
  if (grid) {
    const rows = [["Item", "Q1", "Q2", "Q3", "Q4"], ["Rent", 1200, 1200, 1200, 1200], ["Salary", 8000, 8000, 8500, 8500], ["Software", 640, 640, 720, 720], ["Travel", 300, 450, 380, 520], ["Marketing", 2100, 2400, 2900, 3300], ["Training", 450, 300, 600, 350], ["Legal", 900, 900, 1100, 900], ["Utilities", 380, 360, 340, 410], ["Total", 14970, 15250, 15740, 16100]];
    // Empty rows below the total, as in a real sheet, so the grid fills the screen instead of ending mid-way
    for (let k = 0; k < 14; k++) rows.push(["", "", "", "", ""]);
    // The first row is the frozen header; the total (row 10) carries the selected cell in column B
    grid.innerHTML = rows.map((r, i) => {
      const last = i === 9;
      const cells = r.map((v, c) => {
        // Header cells are frozen, numbers right-aligned by "num"; column B of the data rows is the selected range
        const cls = i === 0 ? "frozen" : c === 0 ? "" : "num" + (last && c === 1 ? " is-cell" : c === 1 && i < 9 ? " in-range" : "");
        return `<td class="${cls}">${typeof v === "number" ? v.toLocaleString("en-US") : v}</td>`;
      }).join("");
      return `<tr><td class="rowh${last ? " is-sel" : ""}">${i + 1}</td>${cells}</tr>`;
    }).join("");
    frame.querySelector(".vd-cellbar__addr").firstChild.textContent = "B10";
    frame.querySelector(".vd-cellbar__formula").value = "=SUM(B2:B9)";
  }

  // 6. Slides: a colourful slide instead of the empty white card, and speaker notes to match
  const slide = frame.querySelector(".vd-slide");
  if (slide) {
    slide.style.cssText += ";background:linear-gradient(135deg,#1B5CC0,#14803F);color:#fff;padding:20px 22px;gap:8px";
    slide.innerHTML = `<div style="font:600 10px/1 var(--font-sans);letter-spacing:.12em;opacity:.85">GROWTH</div>
      <h4 style="font:700 28px/32px var(--font-sans);color:#fff">Revenue up 38%</h4>
      <p style="color:#fff;opacity:.9;font-size:13px;line-height:18px">Three new regions and a stronger enterprise pipeline.</p>
      <svg viewBox="0 0 200 40" style="width:70%;margin-top:6px"><polyline points="0,34 40,28 80,30 120,18 160,12 200,3" fill="none" stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
    frame.querySelector(".vd-notes__body").textContent = "Lead with the customer problem, then show the demo and close on the growth numbers.";
  }

  // 7. Android system bars, so the capture looks like a real phone screen. The status bar takes the top bar's colour, the gesture pill the canvas colour
  const bar = document.createElement("div");
  bar.style.cssText = "flex:none;height:26px;display:flex;align-items:center;justify-content:space-between;padding:0 18px;font:600 12px var(--font-sans);color:var(--text);background:var(--topbar)";
  bar.innerHTML = `<span>9:41</span><svg width="52" height="12" viewBox="0 0 52 12" fill="currentColor"><path d="M1 10h2V7H1zM5 10h2V5H5zM9 10h2V3H9zM13 10h2V1h-2z"/><path d="M22 3a9 9 0 0 1 12 0l-1 1.2a7.4 7.4 0 0 0-10 0zM24.5 5.8a5.5 5.5 0 0 1 7 0L30 7.4a3.4 3.4 0 0 0-4 0zM28 9.5a1.4 1.4 0 1 1 0 .01z"/><rect x="38" y="2" width="12" height="8" rx="2" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="39.5" y="3.5" width="8" height="5" rx="1"/></svg>`;
  column.insertBefore(bar, shell);
  const nav = document.createElement("div");
  nav.style.cssText = "flex:none;height:18px;display:flex;align-items:center;justify-content:center;background:var(--canvas)";
  nav.innerHTML = `<div style="width:108px;height:4px;border-radius:2px;background:var(--text);opacity:.55"></div>`;
  column.appendChild(nav);
}

/** The phone screens of the set, in Play order. "kind" picks the sample content in dressFrame. */
const SHOTS = [
  { id: "m-MobileScreen", kind: "word", theme: "light" },
  { id: "m-MobileExcelScreen", kind: "sheet", theme: "light" },
  { id: "m-MobileSlidesScreen", kind: "slides", theme: "light" },
  { id: "m-MobileSearchScreen", kind: "search", theme: "light" },
  { id: "m-MobileDrawerScreen", kind: "word", theme: "light" },
  { id: "m-MobileScreen", kind: "word", theme: "dark" },
  { id: "m-MobileSlidesScreen", kind: "slides", theme: "dark" },
  { id: "m-MobileExcelScreen", kind: "sheet", theme: "dark" },
];
// The "More" menu frame (m-MobileMenuScreen) is left out on purpose: it lists Download original, Print and Keyboard shortcuts,
// which the app does not offer (docs/design/README.md); a store screenshot of a missing feature is misleading.

/** Captures every phone screen full-screen at 1080 x 2160 as JPEG (Play rejects PNG screenshots that have an alpha channel). */
async function makeScreens(browser) {
  const frames = new Map();
  let n = 1;
  for (const shot of SHOTS) {
    // 1. A fresh page per shot: dressFrame rewrites the frame, and the same card is used by a light and a dark shot
    const page = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: 3 });
    await page.goto("file://" + join(designDir, "viewdocs-design-system.html"));
    await page.waitForTimeout(1200);
    // 2. The sheet keys its colours off data-theme on the root element
    await page.evaluate((t) => document.documentElement.setAttribute("data-theme", t), shot.theme);
    await page.evaluate(dressFrame, shot);
    const frame = await page.$(`#${shot.id} > div > div > div`);
    if (!frame) throw new Error(`design frame ${shot.id} not found: the sheet changed`);
    await frame.scrollIntoViewIfNeeded();
    // 3. The capture is the screenshot itself: nothing around it, no caption, no device frame. The clip is exactly 360 x 720 css px
    //    (1080 x 2160 at 3x): an element capture can come out a pixel taller, which would pass Play's 2:1 limit
    const box = await frame.boundingBox();
    const clip = { x: Math.round(box.x), y: Math.round(box.y), width: 360, height: 720 };
    put(join(metaDir, `images/phoneScreenshots/${n}.jpg`), await page.screenshot({ type: "jpeg", quality: 95, clip }));
    // 4. The feature graphic reuses two of the captures (light word, dark slides) as PNG
    if (n === 1 || n === 7) frames.set(n, (await page.screenshot({ type: "png", clip })).toString("base64"));
    await page.close();
    n += 1;
  }
  // 5. Feature graphic: exactly 1024 x 500
  const page = await browser.newPage({ viewport: { width: 1024, height: 500 } });
  const iconB64 = readFileSync(join(metaDir, "images/icon.png")).toString("base64");
  await page.setContent(featureHtml(iconB64, frames.get(1), frames.get(7)));
  put(join(metaDir, "images/featureGraphic.jpg"), await page.screenshot({ type: "jpeg", quality: 95 }));
  await page.close();
}

/** The 1024 x 500 feature graphic: icon, name, tagline and two phones. */
function featureHtml(iconB64, lightB64, darkB64) {
  // 1. Two slightly rotated phones on the right; the second sits lower so the pair reads as a stack, both are cropped by the edge
  // 2. The text stays inside the left 500 px so the phones never cover it (Play crops the graphic differently on some surfaces)
  const phone = (b64, left, top, rot) => `<div style="position:absolute;left:${left}px;top:${top}px;width:250px;padding:6px;border-radius:30px;background:#0B0F14;transform:rotate(${rot}deg);box-shadow:0 14px 40px #0007"><img src="data:image/png;base64,${b64}" style="display:block;width:238px;border-radius:25px"></div>`;
  return `<body style="margin:0;width:1024px;height:500px;overflow:hidden;position:relative;font-family:${FONT};color:#fff;background:linear-gradient(135deg,#1E293B 0%,#1B5CC0 100%)">
    <img src="data:image/png;base64,${iconB64}" style="position:absolute;left:64px;top:96px;width:132px;height:132px;border-radius:30px">
    <div style="position:absolute;left:64px;top:252px;font-size:64px;font-weight:700;letter-spacing:-1px">ViewDocs</div>
    <div style="position:absolute;left:64px;top:336px;width:430px;font-size:28px;line-height:1.3;opacity:.95">Read DOCX, XLSX, PPTX and PDF files. Read-only, private, offline.</div>
    ${phone(lightB64, 560, 70, 6)}${phone(darkB64, 790, 130, 6)}</body>`;
}

/** Fails when a listing text is over its Play limit, so a later edit cannot ship a rejected listing. */
function checkTexts() {
  const problems = [];
  for (const [file, limit] of Object.entries(TEXT_LIMITS)) {
    // Play counts characters, not bytes; trailing newline is not part of the text
    const len = [...readFileSync(join(metaDir, file), "utf8").replace(/\n$/, "")].length;
    if (len > limit) problems.push(`${file}: ${len} characters, limit ${limit}`);
  }
  return problems;
}

// 4. Main: icons first (the feature graphic reuses the store icon), then the screenshots, then the text check
const { chromium } = loadPlaywright();
const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  await makeIcons(page);
  await makeScreens(browser);
} finally {
  await browser.close();
}
const problems = checkTexts();
for (const p of problems) process.stderr.write(p + "\n");
process.exit(problems.length ? 1 : 0);
