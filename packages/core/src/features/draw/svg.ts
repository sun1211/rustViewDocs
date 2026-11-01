// Drawing primitives → SVG text (GridCraft engine/chart_svg.rs equivalent). Everything interpolated is validated or
// escaped: primitives come from untrusted documents.

import type { DrawItem, Drawing } from "../../domain/draw.js";

const COLOR = /^#[0-9a-fA-F]{3,8}$/;
const PATH = /^[MLHVCSQTAZmlhvcsqtaz0-9eE.,\s-]*$/;
const MIME = /^image\/(png|jpeg|gif|bmp|webp)$/;

/** XML text/attribute escaping. */
function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}
/** A colour only if it is a plain hex colour; anything else is dropped. */
function color(c: string | undefined): string | undefined {
  return c && COLOR.test(c) ? c : undefined;
}
/** Finite numbers rounded to 2 decimals; NaN/Infinity become 0. */
function num(n: number): string {
  return Number.isFinite(n) ? String(Math.round(n * 100) / 100) : "0";
}

/** Base64 without btoa/Buffer (not available on every runtime, e.g. Hermes). */
export function base64(bytes: Uint8Array): string {
  // Standard alphabet with "=" padding
  const T = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let out = "";
  // Three input bytes → four output characters; "=" pads a short final group
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i]!, b = bytes[i + 1], c = bytes[i + 2];
    out += T[a >> 2]! + T[((a & 3) << 4) | ((b ?? 0) >> 4)]!;
    out += b === undefined ? "=" : T[((b & 15) << 2) | ((c ?? 0) >> 6)]!;
    out += c === undefined ? "=" : T[c & 63]!;
  }
  return out;
}

/** One primitive as an SVG element ("" when it cannot be drawn safely). */
function item(it: DrawItem): string {
  switch (it.type) {
    case "rect": {
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<rect x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}"${it.radius ? ` rx="${num(it.radius)}"` : ""} fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "line":
      return `<line x1="${num(it.x1)}" y1="${num(it.y1)}" x2="${num(it.x2)}" y2="${num(it.y2)}" stroke="${color(it.color) ?? "#000"}" stroke-width="${num(it.width)}"${it.dash ? ' stroke-dasharray="4 3"' : ""}/>`;
    case "path": {
      // Path data outside the strict character set is dropped rather than escaped
      if (!PATH.test(it.d)) return "";
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<path d="${it.d}" fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "text": {
      // Font names come from the document: strip quotes, then escape
      const family = esc(it.font.family.replace(/['"\\]/g, ""));
      return `<text x="${num(it.x)}" y="${num(it.y)}" font-family="${family}" font-size="${num(it.font.size)}"${it.font.bold ? ' font-weight="bold"' : ""}${it.font.italic ? ' font-style="italic"' : ""} fill="${color(it.color) ?? "#000"}"${it.anchor && it.anchor !== "start" ? ` text-anchor="${it.anchor}"` : ""} xml:space="preserve">${esc(it.text)}</text>`;
    }
    case "image":
      // Only raster image types may be embedded as data URIs
      if (!MIME.test(it.mime)) return "";
      return `<image x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}" preserveAspectRatio="none" href="data:${it.mime};base64,${base64(it.bytes)}"/>`;
  }
}

/** A whole drawing as a standalone SVG document. */
export function drawingToSvg(d: Drawing): string {
  const w = num(d.width), h = num(d.height);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${d.items.map(item).join("")}</svg>`;
}
