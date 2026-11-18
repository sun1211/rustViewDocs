// Drawing primitives → SVG text (GridCraft engine/chart_svg.rs equivalent). Everything interpolated is validated or
// escaped: primitives come from untrusted documents.

import type { DrawItem, DrawXform, Drawing } from "../../domain/draw.js";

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

/** SVG transform attribute for a flip and rotation about a point ("" when there is nothing to apply). Numbers are sanitised. */
function xform(xf: DrawXform | undefined): string {
  if (!xf || (!xf.rot && !xf.flipH && !xf.flipV)) return "";
  // SVG applies the list right to left: flip about the centre first, then rotate about the centre
  const flip = xf.flipH || xf.flipV ? ` translate(${num(xf.cx)} ${num(xf.cy)}) scale(${xf.flipH ? -1 : 1} ${xf.flipV ? -1 : 1}) translate(${num(-xf.cx)} ${num(-xf.cy)})` : "";
  return ` transform="rotate(${num(xf.rot)} ${num(xf.cx)} ${num(xf.cy)})${flip}"`;
}

/** One primitive as an SVG element ("" when it cannot be drawn safely). */
function item(it: DrawItem): string {
  switch (it.type) {
    case "rect": {
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<rect x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}"${xform(it.xf)}${it.dash ? ' stroke-dasharray="4 3"' : ""}${it.radius ? ` rx="${num(it.radius)}"` : ""} fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "line":
      return `<line x1="${num(it.x1)}" y1="${num(it.y1)}" x2="${num(it.x2)}" y2="${num(it.y2)}" stroke="${color(it.color) ?? "#000"}" stroke-width="${num(it.width)}"${it.dash ? ' stroke-dasharray="4 3"' : ""}/>`;
    case "path": {
      // Path data outside the strict character set is dropped rather than escaped
      if (!PATH.test(it.d)) return "";
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<path d="${it.d}"${xform(it.xf)}${it.dash ? ' stroke-dasharray="4 3"' : ""} fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "text": {
      // Font names come from the document: strip quotes, then escape
      const family = esc(it.font.family.replace(/['"\\]/g, ""));
      return `<text x="${num(it.x)}" y="${num(it.y)}" font-family="${family}" font-size="${num(it.font.size)}"${it.font.bold ? ' font-weight="bold"' : ""}${it.font.italic ? ' font-style="italic"' : ""} fill="${color(it.color) ?? "#000"}"${it.anchor && it.anchor !== "start" ? ` text-anchor="${it.anchor}"` : ""} xml:space="preserve">${esc(it.text)}</text>`;
    }
    case "image":
      // Only raster image types may be embedded as data URIs
      if (!MIME.test(it.mime)) return "";
    {
      const href = `data:${it.mime};base64,${base64(it.bytes)}`;
      const c = it.crop;
      // Without a crop the picture fills its box
      if (!c || (!c.l && !c.t && !c.r && !c.b)) return `<image x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}"${xform(it.xf)} preserveAspectRatio="none" href="${href}"/>`;
      // With a crop the picture is enlarged so the kept part fills the box (kept fraction never below 1%, so the scale stays finite)
      const fw = it.w / Math.max(0.01, 1 - c.l - c.r), fh = it.h / Math.max(0.01, 1 - c.t - c.b);
      // A nested <svg> clips to its own box; the flip/rotation goes on a wrapping group because transforms on nested <svg> are not portable
      return `<g${xform(it.xf)}><svg x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}" overflow="hidden"><image x="${num(-c.l * fw)}" y="${num(-c.t * fh)}" width="${num(fw)}" height="${num(fh)}" preserveAspectRatio="none" href="${href}"/></svg></g>`;
    }
  }
}

/** A whole drawing as a standalone SVG document. */
export function drawingToSvg(d: Drawing): string {
  const w = num(d.width), h = num(d.height);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${d.items.map(item).join("")}</svg>`;
}
