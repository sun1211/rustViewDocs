// Renders media/icon.svg (a copy of docs/design/icon.svg) into media/icon.png, the 256 px icon the manifest names (the Marketplace and
// VS Code do not accept an SVG icon). It uses this repo's Electron as the SVG renderer, so no extra dependency is needed.
// Usage: electron scripts/make-icon.mjs   (run through `node scripts/make-icon.mjs`, which starts Electron)
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const here = dirname(fileURLToPath(import.meta.url));
const media = join(here, "..", "media");
const SIZE = 256;

/** In Electron: draw the SVG at SIZE × SIZE on a transparent window and save the capture as a PNG. */
async function render() {
  // The renderer API is only loaded inside Electron
  const { app, BrowserWindow } = await import("electron");
  await app.whenReady();
  const svg = readFileSync(join(media, "icon.svg"), "utf8");
  // 1. A hidden, transparent window exactly the icon's size, showing the SVG as an image
  const win = new BrowserWindow({ width: SIZE, height: SIZE, show: false, transparent: true, frame: false, useContentSize: true, webPreferences: { offscreen: true } });
  const html = `<!doctype html><style>html,body{margin:0;overflow:hidden;background:transparent}img{display:block}</style><body><img width="${SIZE}" height="${SIZE}" src="data:image/svg+xml;base64,${Buffer.from(svg).toString("base64")}"></body>`;
  await win.loadURL(`data:text/html;base64,${Buffer.from(html).toString("base64")}`);
  // 2. Give the image a moment to decode and paint, then capture
  await new Promise((resolve) => setTimeout(resolve, 400));
  const image = await win.webContents.capturePage();
  const png = image.resize({ width: SIZE, height: SIZE }).toPNG();
  writeFileSync(join(media, "icon.png"), png);
  console.log(`wrote media/icon.png (${png.length} bytes)`);
  app.quit();
}

if (process.versions.electron) {
  render();
} else {
  // Started with plain node: run this file again under the repo's Electron
  const electron = createRequire(import.meta.url)("electron");
  const result = spawnSync(electron, [fileURLToPath(import.meta.url)], { stdio: "inherit" });
  process.exit(result.status ?? 1);
}
