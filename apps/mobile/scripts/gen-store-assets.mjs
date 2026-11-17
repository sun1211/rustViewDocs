#!/usr/bin/env node
// Generates the Google Play graphics from the design sources (docs/design): the store icon, the Android launcher icons
// (adaptive layers, monochrome layer, legacy and round PNGs), the feature graphic and the phone screenshots.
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

// 2. Brand colours come from the icon's own tiles (docs/design/icon.svg); the launcher background is the design's light canvas
const BRAND = { blue: "#1B5CC0", green: "#14803F", orange: "#B85400", slate: "#1E293B" };
const LAUNCHER_BG = "#F1F3F4";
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

/** Captures one design frame (390 px wide phone) at 3x so the screenshots stay sharp. */
async function captureFrames(browser, wanted) {
  // 1. A 3x page: the frame is 390 css px, so the capture is 1170 px wide
  const page = await browser.newPage({ viewport: { width: 1400, height: 900 }, deviceScaleFactor: 3 });
  await page.goto("file://" + join(designDir, "viewdocs-design-system.html"));
  await page.waitForTimeout(1500);
  const out = new Map();
  for (const { screen, theme } of wanted) {
    // 2. The sheet keys its colours off data-theme on the root element
    await page.evaluate((t) => document.documentElement.setAttribute("data-theme", t), theme);
    // 3. The phone frame is the first div three levels inside the card's stage
    const frame = await page.$(`#m-Mobile${screen} > div > div > div`);
    if (!frame) throw new Error(`design frame m-Mobile${screen} not found: the sheet changed`);
    await frame.scrollIntoViewIfNeeded();
    out.set(`${screen}-${theme}`, (await frame.screenshot({ type: "png" })).toString("base64"));
  }
  await page.close();
  return out;
}

/** The marketing screenshot: caption on a brand colour, the phone below it, cropped by the bottom edge. */
function screenshotHtml(shot, imgB64) {
  // 1. Layout in px on a 1080 x 1920 (9:16) canvas: Play wants 16:9 or 9:16 and each side 320 to 3840
  // 2. The phone is 820 wide, so its top edge at 420 leaves the caption room and the bottom edge is cropped by the canvas
  // 3. White caption text: the brand backgrounds above are all dark enough for at least 4.5:1 contrast
  return `<body style="margin:0;width:1080px;height:1920px;overflow:hidden;background:${shot.bg};font-family:${FONT};color:#fff;position:relative">
    <div style="position:absolute;left:0;right:0;top:110px;text-align:center;padding:0 70px">
      <div style="font-size:84px;font-weight:700;line-height:1.1;letter-spacing:-1px">${shot.title}</div>
      <div style="font-size:40px;font-weight:400;opacity:.92;margin-top:26px;line-height:1.3">${shot.sub}</div>
    </div>
    <div style="position:absolute;left:130px;top:420px;width:820px;padding:14px;border-radius:70px;background:#0B0F14;box-shadow:0 30px 80px #0008">
      <img src="data:image/png;base64,${imgB64}" style="display:block;width:792px;border-radius:58px">
    </div></body>`;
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

/** Draws every screenshot and the feature graphic as JPEG (Play rejects PNGs with an alpha channel for these). */
async function makeScreens(browser) {
  // 1. What each phone screenshot shows. Screens are design frames; the "More" menu frame is left out on purpose:
  //    it lists Download original, Print and Keyboard shortcuts, which the app does not offer (docs/design/README.md)
  const shots = [
    { screen: "Screen", theme: "light", bg: BRAND.blue, title: "Read Word documents", sub: "Smooth pages, pinch to zoom" },
    { screen: "ExcelScreen", theme: "light", bg: BRAND.green, title: "Browse spreadsheets", sub: "Sheets, formulas and tabs, read-only" },
    { screen: "SlidesScreen", theme: "light", bg: BRAND.orange, title: "Flip through slides", sub: "Swipe, jump to any slide, or present" },
    { screen: "SearchScreen", theme: "light", bg: BRAND.slate, title: "Find text instantly", sub: "Search the whole document" },
    { screen: "DrawerScreen", theme: "light", bg: BRAND.blue, title: "Jump with the outline", sub: "Headings and thumbnails one tap away" },
    { screen: "SlidesScreen", theme: "dark", bg: BRAND.slate, title: "Easy on the eyes", sub: "Light and dark themes" },
    { screen: "ExcelScreen", theme: "dark", bg: BRAND.green, title: "View only, by design", sub: "Nothing is edited, saved or uploaded" },
  ];
  const frames = await captureFrames(browser, shots);
  const page = await browser.newPage({ viewport: { width: 1080, height: 1920 } });
  // 2. One JPEG per screenshot, numbered the way fastlane's supply expects (1.jpg, 2.jpg, ...)
  let n = 1;
  for (const shot of shots) {
    await page.setContent(screenshotHtml(shot, frames.get(`${shot.screen}-${shot.theme}`)));
    put(join(metaDir, `images/phoneScreenshots/${n}.jpg`), await page.screenshot({ type: "jpeg", quality: 95 }));
    n += 1;
  }
  // 3. Feature graphic: exactly 1024 x 500
  const iconB64 = readFileSync(join(metaDir, "images/icon.png")).toString("base64");
  await page.setViewportSize({ width: 1024, height: 500 });
  await page.setContent(featureHtml(iconB64, frames.get("Screen-light"), frames.get("SlidesScreen-dark")));
  put(join(metaDir, "images/featureGraphic.jpg"), await page.screenshot({ type: "jpeg", quality: 95 }));
  await page.close();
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
