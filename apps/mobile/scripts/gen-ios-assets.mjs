#!/usr/bin/env node
// Generates the iOS app icon and the launch logo from the app icon's vector source (store/android/icon-sources/ic_launcher_fullbleed.svg).
// That SVG draws the same artwork as the store icon store/android/metadata/en-US/images/icon.png (compared pixel by pixel after
// flattening the PNG on white: mean difference under 1 of 255, anti-aliasing only), but at 1024 px, so nothing is scaled up.
// macOS only: QuickLook (qlmanage) draws the SVG and sips resizes it; the alpha channel is removed here, in Node. Run: node scripts/gen-ios-assets.mjs
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { crc32, deflateSync, inflateSync } from "node:zlib";
import { fileURLToPath } from "node:url";

// 1. Paths: this script is apps/mobile/scripts
const here = dirname(fileURLToPath(import.meta.url));
const source = resolve(here, "../store/android/icon-sources/ic_launcher_fullbleed.svg");
const catalog = resolve(here, "../ios/ViewDocs/Images.xcassets");
const iconDir = join(catalog, "AppIcon.appiconset");
const logoDir = join(catalog, "LaunchLogo.imageset");
// The launch logo is drawn 120 pt wide; the three files are the 1x, 2x and 3x pixel sizes
const LOGO_SIZES = [["launch-logo.png", 120], ["launch-logo@2x.png", 240], ["launch-logo@3x.png", 360]];

/** Runs a macOS tool and returns what it printed. */
function run(tool, args) {
  return execFileSync(tool, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

/** Reads one image property with sips (`pixelWidth`, `hasAlpha`). */
function property(file, name) {
  const line = run("sips", ["-g", name, file]).split("\n").find((l) => l.includes(`${name}:`)) ?? "";
  return line.split(":")[1]?.trim() ?? "";
}

/** One PNG chunk: length, type, data, CRC of type and data. */
function chunk(type, data) {
  // 4 bytes length, 4 bytes type, the data, then a CRC over the type and the data
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  out.write(type, 4, "latin1");
  data.copy(out, 8);
  out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
  return out;
}

/** Reads an 8-bit RGBA PNG (what QuickLook and sips write) into one buffer per row, with the per-row filters undone. */
function readRgba(file) {
  // 1. Read the chunks: the header and the compressed pixel data
  const png = readFileSync(file);
  let width = 0;
  let height = 0;
  const parts = [];
  for (let at = 8; at < png.length; ) {
    const length = png.readUInt32BE(at);
    const type = png.toString("latin1", at + 4, at + 8);
    const data = png.subarray(at + 8, at + 8 + length);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      // Only the layout the tools write is handled: 8-bit RGBA, not interlaced
      if (data[8] !== 8 || data[9] !== 6 || data[12] !== 0) throw new Error("expected an 8-bit RGBA PNG without interlacing");
    }
    if (type === "IDAT") parts.push(data);
    at += 12 + length;
  }
  // 2. Undo the per-row filters, keeping the previous row for the filters that look back
  const raw = inflateSync(Buffer.concat(parts));
  const stride = width * 4;
  const rows = [];
  let previous = Buffer.alloc(stride);
  for (let y = 0; y < height; y += 1) {
    // Each row starts with its filter type, followed by its bytes
    const filter = raw[y * (stride + 1)];
    const row = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let i = 0; i < stride; i += 1) {
      const left = i >= 4 ? row[i - 4] : 0;
      const up = previous[i];
      const upLeft = i >= 4 ? previous[i - 4] : 0;
      let add = 0;
      if (filter === 1) add = left;
      else if (filter === 2) add = up;
      else if (filter === 3) add = (left + up) >> 1;
      else if (filter === 4) {
        // Paeth: the neighbour closest to left + up - upLeft
        const guess = left + up - upLeft;
        const dl = Math.abs(guess - left);
        const du = Math.abs(guess - up);
        const dul = Math.abs(guess - upLeft);
        add = dl <= du && dl <= dul ? left : du <= dul ? up : upLeft;
      }
      // The stored byte is the difference to the prediction, modulo 256
      row[i] = (row[i] + add) & 255;
    }
    rows.push(row);
    previous = row;
  }
  return { width, height, rows };
}

/** Writes a PNG whose rows are `channels` bytes per pixel (3 = RGB, 4 = RGBA), all with filter 0. */
function writePng(file, width, height, channels, rows) {
  // 1. Every row gets a leading filter byte of 0 (no filter)
  const stride = width * channels;
  const data = Buffer.alloc((stride + 1) * height);
  rows.forEach((row, y) => { row.copy(data, y * (stride + 1) + 1); });
  // 2. The header: size, 8 bits per channel, colour type 2 (RGB) or 6 (RGBA); the other three bytes stay 0
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = channels === 3 ? 2 : 6;
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  writeFileSync(file, Buffer.concat([signature, chunk("IHDR", header), chunk("IDAT", deflateSync(data, { level: 9 })), chunk("IEND", Buffer.alloc(0))]));
}

/** Re-encodes an RGBA PNG as RGB, after checking that no pixel is transparent. sips cannot drop the channel. */
function dropAlpha(from, to) {
  // 1. Decode, then rebuild every row with three bytes per pixel
  const { width, height, rows } = readRgba(from);
  // 2. Keep the colour, refuse to lose a transparent pixel: the result must look the same
  const out = rows.map((row) => {
    // One RGB row from one RGBA row
    const rgb = Buffer.alloc(width * 3);
    for (let x = 0; x < width; x += 1) {
      if (row[x * 4 + 3] !== 255) throw new Error("the icon has a transparent pixel; it must be flattened first");
      row.copy(rgb, x * 3, x * 4, x * 4 + 3);
    }
    return rgb;
  });
  writePng(to, width, height, 3, out);
}

/** Rounds the corners of a square RGBA PNG the way iOS rounds an app icon (radius 22.37 percent of the side), edges anti-aliased. */
function roundCorners(file) {
  const { width, height, rows } = readRgba(file);
  const radius = width * 0.2237;
  const centre = (width - 1) / 2;
  const half = width / 2;
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      // Distance from this pixel's centre to the rounded square: negative inside, positive outside
      const qx = Math.abs(x - centre) - (half - radius);
      const qy = Math.abs(y - centre) - (half - radius);
      const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - radius;
      // One pixel of ramp across the edge; the alpha of the source (opaque) is scaled by it
      const coverage = Math.min(1, Math.max(0, 0.5 - outside));
      rows[y][x * 4 + 3] = Math.round(rows[y][x * 4 + 3] * coverage);
    }
  }
  writePng(file, width, height, 4, rows);
}

// 2. Draw the vector at 1024 px; QuickLook flattens the transparent gap between the four tiles onto white, which is how the icon
//    looks in the stores
const work = mkdtempSync(join(tmpdir(), "viewdocs-ios-assets-"));
try {
  run("qlmanage", ["-t", "-s", "1024", "-o", work, source]);
  const drawn = join(work, "ic_launcher_fullbleed.svg.png");
  if (property(drawn, "pixelWidth") !== "1024") throw new Error("the SVG was not drawn at 1024 px");

  // 3. The App Store icon must be opaque with no alpha channel at all (App Store Connect rejects it otherwise)
  mkdirSync(iconDir, { recursive: true });
  const icon = join(iconDir, "AppIcon-1024.png");
  dropAlpha(drawn, icon);
  if (property(icon, "hasAlpha") !== "no") throw new Error("the App Store icon still has an alpha channel");

  // 4. The launch logo at its three pixel sizes, with the iOS icon corners (a launch storyboard may not round them at run time)
  mkdirSync(logoDir, { recursive: true });
  for (const [name, px] of LOGO_SIZES) {
    const logo = join(logoDir, name);
    run("sips", ["-z", String(px), String(px), drawn, "--out", logo]);
    roundCorners(logo);
  }

  process.stdout.write(`iOS icon and launch logo written under ${catalog}\n`);
} finally {
  // 5. The temporary drawings are never kept
  rmSync(work, { recursive: true, force: true });
}
