// OPC package (ZIP + relationships) with safety limits. Read-only.

import { unzipSync } from "fflate";
import { DEFAULT_LIMITS, ViewDocsError, corrupt, limitExceeded, type OpenLimits } from "@viewdocs/core";
import { parseXml, kids, type XNode } from "./xml.js";

const u16 = (b: Uint8Array, o: number) => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
const u32 = (b: Uint8Array, o: number) => (u16(b, o) | (u16(b, o + 2) << 16)) >>> 0;

interface Entry { name: string; csize: number; usize: number }

export interface Relationship { id: string; type: string; target: string; external: boolean }

export function resolvePartName(base: string, target: string): string {
  const parts = (target.startsWith("/") ? target.slice(1) : `${base.slice(0, base.lastIndexOf("/") + 1)}${target}`).split("/");
  const out: string[] = [];
  for (const p of parts) {
    if (p === "" || p === ".") continue;
    if (p === "..") out.pop(); else out.push(p);
  }
  return out.join("/");
}

const MAX_DEFLATE_RATIO = 1032; // theoretical maximum expansion of DEFLATE

export class OpcPackage {
  private readonly entries = new Map<string, Entry>();
  private readonly lower = new Map<string, string>();
  private readonly xmlCache = new Map<string, XNode>();
  private total = 0;

  constructor(private readonly zip: Uint8Array, readonly limits: OpenLimits = DEFAULT_LIMITS) {
    this.readDirectory();
  }

  private readDirectory(): void {
    const b = this.zip;
    let eocd = -1;
    for (let i = b.length - 22; i >= Math.max(0, b.length - 22 - 65535); i--) {
      if (u32(b, i) === 0x06054b50) { eocd = i; break; }
    }
    if (eocd < 0) throw corrupt("no ZIP directory");
    const count = u16(b, eocd + 10);
    if (count > this.limits.maxEntries) throw limitExceeded("ZIP entry count");
    let p = u32(b, eocd + 16);
    const dec = new TextDecoder();
    for (let n = 0; n < count; n++) {
      if (p + 46 > b.length || u32(b, p) !== 0x02014b50) throw corrupt("bad ZIP directory");
      const flags = u16(b, p + 8);
      const csize = u32(b, p + 20), usize = u32(b, p + 24);
      const nl = u16(b, p + 28), el = u16(b, p + 30), cl = u16(b, p + 32);
      const name = dec.decode(b.subarray(p + 46, p + 46 + nl));
      p += 46 + nl + el + cl;
      if (name.endsWith("/")) continue;
      if (flags & 1) throw new ViewDocsError("NEEDS_PASSWORD", "This file is password protected. Enter the password to open it.");
      if (this.entries.has(name) || this.lower.has(name.toLowerCase())) throw corrupt("duplicate ZIP entry");
      if (usize > this.limits.maxPartBytes) throw limitExceeded(`part ${name} size`);
      this.total += usize;
      if (this.total > this.limits.maxTotalBytes) throw limitExceeded("total uncompressed size");
      // Only large parts are ratio-checked; tiny XML legitimately compresses very well.
      if (usize > 1024 * 1024 && usize / Math.max(csize, 1) > this.limits.maxRatio) throw limitExceeded(`part ${name} compression ratio`);
      this.entries.set(name, { name, csize, usize });
      this.lower.set(name.toLowerCase(), name);
    }
  }

  get names(): string[] { return [...this.entries.keys()]; }
  has(name: string): boolean { return this.lower.has(name.toLowerCase()); }

  bytes(name: string): Uint8Array | undefined {
    const real = this.lower.get(name.toLowerCase());
    if (!real) return undefined;
    const e = this.entries.get(real)!;
    let out: Uint8Array | undefined;
    try {
      const r = unzipSync(this.zip, { filter: (f) => f.name === real });
      out = r[real];
    } catch (err) {
      throw corrupt(`cannot read part ${real}`, err);
    }
    if (out && out.length > this.limits.maxPartBytes) throw limitExceeded(`part ${real} size`);
    return out;
  }

  text(name: string): string | undefined {
    const b = this.bytes(name);
    if (!b) return undefined;
    // UTF-16 parts are rare but legal.
    if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder("utf-16le").decode(b);
    if (b[0] === 0xfe && b[1] === 0xff) return new TextDecoder("utf-16be").decode(b);
    return new TextDecoder("utf-8").decode(b);
  }

  xml(name: string): XNode | undefined {
    const real = this.lower.get(name.toLowerCase());
    if (!real) return undefined;
    const hit = this.xmlCache.get(real);
    if (hit) return hit;
    const t = this.text(real);
    if (t === undefined) return undefined;
    const x = parseXml(t, { maxDepth: this.limits.maxXmlDepth, maxNodes: this.limits.maxXmlNodes });
    this.xmlCache.set(real, x);
    return x;
  }

  /** Relationships of a part ("" for the package root), targets resolved to part names. */
  rels(part: string): Relationship[] {
    const slash = part.lastIndexOf("/");
    const relName = `${part.slice(0, slash + 1)}_rels/${part.slice(slash + 1)}.rels`;
    const x = this.xml(relName);
    if (!x) return [];
    return kids(x, "Relationship").map((r) => {
      const external = r.attrs.TargetMode === "External";
      const target = r.attrs.Target ?? "";
      return { id: r.attrs.Id ?? "", type: (r.attrs.Type ?? "").split("/").pop() ?? "", target: external ? target : resolvePartName(part, target), external };
    });
  }

  relById(part: string, id: string | undefined): Relationship | undefined {
    if (!id) return undefined;
    return this.rels(part).find((r) => r.id === id);
  }

  relsOfType(part: string, type: string): Relationship[] { return this.rels(part).filter((r) => r.type === type); }
}

const MIME: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", bmp: "image/bmp", webp: "image/webp", svg: "image/svg+xml" };
export function mimeForPart(name: string): string | undefined {
  return MIME[name.slice(name.lastIndexOf(".") + 1).toLowerCase()];
}
