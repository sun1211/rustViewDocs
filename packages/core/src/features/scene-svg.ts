// Scene -> SVG string. Everything interpolated is validated or escaped (scenes come from untrusted files).

import type { Scene, SceneItem } from "../domain/scene.js";

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const COLOR = /^#[0-9a-fA-F]{3,8}$/;
const color = (c: string | undefined) => (c && COLOR.test(c) ? c : undefined);
const num = (n: number) => (Number.isFinite(n) ? String(Math.round(n * 100) / 100) : "0");
const PATH = /^[MLHVCSQTAZmlhvcsqtaz0-9eE.,\s-]*$/;
const MIME = /^image\/(png|jpeg|gif|bmp|webp|svg\+xml)$/;

export function base64(bytes: Uint8Array): string {
  // Standard base64 alphabet; written by hand because btoa/Buffer are not available on every target (Hermes)
  const T = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let out = "";
  // Encode three input bytes into four output characters at a time
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i]!, b = bytes[i + 1], c = bytes[i + 2];
    out += T[a >> 2]! + T[((a & 3) << 4) | ((b ?? 0) >> 4)]!;
    // Pad with "=" when the input length is not a multiple of three
    out += b === undefined ? "=" : T[((b & 15) << 2) | ((c ?? 0) >> 6)]!;
    out += c === undefined ? "=" : T[c & 63]!;
  }
  return out;
}

function item(it: SceneItem): string {
  switch (it.type) {
    // Colours are validated by color() so a hostile file cannot inject attributes or markup
    case "rect": {
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<rect x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}"${it.radius ? ` rx="${num(it.radius)}"` : ""} fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "line":
      return `<line x1="${num(it.x1)}" y1="${num(it.y1)}" x2="${num(it.x2)}" y2="${num(it.y2)}" stroke="${color(it.color) ?? "#000"}" stroke-width="${num(it.width)}"${it.dash ? ' stroke-dasharray="4 3"' : ""}/>`;
    // The path string comes from the engine, but is still checked against a strict character set before use
    case "path": {
      // Anything outside path-data characters is dropped rather than escaped
      if (!PATH.test(it.d)) return "";
      const fill = color(it.fill), stroke = color(it.stroke);
      return `<path d="${it.d}" fill="${fill ?? "none"}"${stroke ? ` stroke="${stroke}" stroke-width="${num(it.strokeWidth ?? 1)}"` : ""}/>`;
    }
    case "text": {
      const deco = [it.underline ? "underline" : "", it.strike ? "line-through" : ""].filter(Boolean).join(" ");
      // Font names come from the document: strip quotes and escape so they stay inside the attribute
      const family = esc(it.font.family.replace(/['"\\]/g, ""));
      return `<text x="${num(it.x)}" y="${num(it.y)}" font-family="${family}" font-size="${num(it.font.size)}"${it.font.bold ? ' font-weight="bold"' : ""}${it.font.italic ? ' font-style="italic"' : ""}${deco ? ` text-decoration="${deco}"` : ""} fill="${color(it.color) ?? "#000"}"${it.anchor && it.anchor !== "start" ? ` text-anchor="${it.anchor}"` : ""} xml:space="preserve">${esc(it.text)}</text>`;
    }
    // Only raster/SVG mime types may be embedded as data URIs; anything else (e.g. text/html) is dropped
    case "image":
      if (!MIME.test(it.mime)) return "";
      return `<image x="${num(it.x)}" y="${num(it.y)}" width="${num(it.w)}" height="${num(it.h)}" preserveAspectRatio="none" href="data:${it.mime};base64,${base64(it.bytes)}"/>`;
  }
}

export function sceneToSvg(s: Scene): string {
  const w = num(s.width), h = num(s.height);
  const bg = color(s.background);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${bg ? `<rect width="${w}" height="${h}" fill="${bg}"/>` : ""}${s.items.map(item).join("")}</svg>`;
}

/** Rough memory cost of a scene, for cache budgets. */
export function sceneBytes(s: Scene): number {
  // Fixed overhead per scene plus per item below; only needs to be roughly right for the cache budget
  let n = 64;
  for (const it of s.items) {
    n += 64;
    // Image bytes dominate the cost of a scene
    if (it.type === "image") n += it.bytes.byteLength;
    else if (it.type === "text") n += it.text.length * 2;
    else if (it.type === "path") n += it.d.length * 2;
  }
  return n;
}
