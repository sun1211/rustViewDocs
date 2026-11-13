// OPC package (ZIP + relationships) with safety limits. Read-only.

import { unzipSync } from "fflate";
import { CorruptDocumentError, LimitError, LruCache, NeedsPasswordError, type OpenLimits } from "@viewdocs/core";
import { parseXml, kids, type XNode, type XmlHooks } from "./xml.js";

const corrupt = (reason: string, cause?: unknown): CorruptDocumentError => new CorruptDocumentError(reason, cause === undefined ? undefined : { cause });

const u16 = (b: Uint8Array, o: number) => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
const u32 = (b: Uint8Array, o: number) => (u16(b, o) | (u16(b, o + 2) << 16)) >>> 0;

interface Entry { name: string; csize: number; usize: number }

/** Byte budget for the inflated media parts of one package (pictures, audio, video); a part above it is never kept. */
const MEDIA_BUDGET_BYTES = 64 * 1024 * 1024;

/** True for parts that are pictures or other media: the only parts whose inflated bytes are kept between reads. */
function isMediaPart(name: string): boolean {
  // A picture type by extension, a media folder (Office keeps pictures, audio and video there) or an image store (design files)
  return mimeForPart(name) !== undefined || /(^|\/)(media|images)\//i.test(name);
}

export interface Relationship { id: string; type: string; target: string; external: boolean }

export function resolvePartName(base: string, target: string): string {
  // Absolute targets start at the package root; relative ones are resolved against the source part's folder
  const parts = (target.startsWith("/") ? target.slice(1) : `${base.slice(0, base.lastIndexOf("/") + 1)}${target}`).split("/");
  const out: string[] = [];
  for (const p of parts) {
    // Skip empty and "." segments
    if (p === "" || p === ".") continue;
    // ".." removes the previous segment; popping an empty list stays inside the package (no path escape)
    if (p === "..") out.pop(); else out.push(p);
  }
  return out.join("/");
}


export class OpcPackage {
  private readonly entries = new Map<string, Entry>();
  private readonly lower = new Map<string, string>();
  private readonly xmlCache = new Map<string, XNode>();
  /** Inflated media parts. A picture shown by many slides, layouts or drawings is read from the ZIP once, so it is always the same array. */
  private readonly media: LruCache<Uint8Array>;
  private total = 0;

  constructor(private readonly zip: Uint8Array, readonly limits: OpenLimits) {
    this.readDirectory();
    // The budget never exceeds what the package may hold in total (a small limit set stays small)
    this.media = new LruCache<Uint8Array>(Math.min(MEDIA_BUDGET_BYTES, limits.maxTotalBytes), (b) => b.byteLength);
  }

  private readDirectory(): void {
    const b = this.zip;
    // Locate the ZIP end-of-central-directory record by scanning backwards
    let eocd = -1;
    for (let i = b.length - 22; i >= Math.max(0, b.length - 22 - 65535); i--) {
      if (u32(b, i) === 0x06054b50) { eocd = i; break; }
    }
    // No directory: not a ZIP
    if (eocd < 0) throw corrupt("no ZIP directory");
    const count = u16(b, eocd + 10);
    // Entry-count budget (zip-bomb defence)
    if (count > this.limits.maxZipEntries) throw new LimitError("maxZipEntries", count, this.limits.maxZipEntries);
    let p = u32(b, eocd + 16);
    const dec = new TextDecoder();
    // Read each 46-byte central directory header: flags, sizes, name
    for (let n = 0; n < count; n++) {
      if (p + 46 > b.length || u32(b, p) !== 0x02014b50) throw corrupt("bad ZIP directory");
      const flags = u16(b, p + 8);
      const csize = u32(b, p + 20), usize = u32(b, p + 24);
      const nl = u16(b, p + 28), el = u16(b, p + 30), cl = u16(b, p + 32);
      const name = dec.decode(b.subarray(p + 46, p + 46 + nl));
      p += 46 + nl + el + cl;
      // Directory entries hold no data
      if (name.endsWith("/")) continue;
      // Bit 0 = ZIP-level encryption: report it instead of failing with garbage
      if (flags & 1) throw new NeedsPasswordError();
      // Duplicate names (even differing only by case) are ambiguous and a classic smuggling trick: refuse
      if (this.entries.has(name) || this.lower.has(name.toLowerCase())) throw corrupt("duplicate ZIP entry");
      // Declared uncompressed size above the per-part budget
      if (usize > this.limits.maxPartBytes) throw new LimitError("maxPartBytes", usize, this.limits.maxPartBytes);
      // Running total across all parts
      this.total += usize;
      if (this.total > this.limits.maxTotalBytes) throw new LimitError("maxTotalBytes", this.total, this.limits.maxTotalBytes);
      // Only large parts are ratio-checked; tiny XML legitimately compresses very well.
      // Only large parts are ratio-checked; tiny XML legitimately compresses very well
      if (usize > 1024 * 1024 && usize / Math.max(csize, 1) > this.limits.maxCompressionRatio) throw new LimitError("maxCompressionRatio");
      this.entries.set(name, { name, csize, usize });
      this.lower.set(name.toLowerCase(), name);
    }
  }

  get names(): string[] { return [...this.entries.keys()]; }
  has(name: string): boolean { return this.lower.has(name.toLowerCase()); }

  /**
   * The inflated bytes of a part. Media parts are kept, so the same picture is always the same `Uint8Array` (the picture cache is
   * keyed by that identity: one decode per picture however many slides show it). **Callers must treat the array as read-only**;
   * nothing in the engine writes into it.
   */
  bytes(name: string): Uint8Array | undefined {
    // Part names are case-insensitive in practice; resolve to the stored spelling
    const real = this.lower.get(name.toLowerCase());
    if (!real) return undefined;
    // 1. A media part read before is answered from memory (same array, no inflate)
    const media = isMediaPart(real);
    const kept = media ? this.media.get(real) : undefined;
    if (kept) return kept;
    // 2. Inflate only the requested entry (the filter skips every other part)
    let out: Uint8Array | undefined;
    try {
      // fflate decodes just the matching part into memory
      const r = unzipSync(this.zip, { filter: (f) => f.name === real });
      out = r[real];
    } catch (err) {
      throw corrupt(`cannot read part ${real}`, err);
    }
    // Actual size check: the declared size in the header can lie
    if (out && out.length > this.limits.maxPartBytes) throw new LimitError("maxPartBytes", out.length, this.limits.maxPartBytes);
    // 3. Keep media parts for the next read (XML parts are parsed once and their text dropped, so they stay uncached)
    if (out && media) this.media.set(real, out);
    return out;
  }

  text(name: string): string | undefined {
    const b = this.bytes(name);
    if (!b) return undefined;
    // UTF-16 parts are rare but legal.
    // UTF-16 parts (BOM FF FE / FE FF) are rare but legal in OPC
    if (b[0] === 0xff && b[1] === 0xfe) return new TextDecoder("utf-16le").decode(b);
    if (b[0] === 0xfe && b[1] === 0xff) return new TextDecoder("utf-16be").decode(b);
    return new TextDecoder("utf-8").decode(b);
  }

  /**
   * Drops the kept media parts (the host is hidden, idle or suspended). The next read inflates the part again, as a new array: the
   * pictures decoded from the old one were dropped at the same time, so the next draw decodes once from the new array. Bytes that a
   * document model or a cached slide scene still refers to stay alive through that reference, so this frees only what nothing else holds.
   */
  releaseMedia(): void {
    // Evicting down to zero gives every byte back; nothing is pinned in this cache
    this.media.trimTo(0);
  }

  /** Bytes of inflated media parts kept now (a probe for tests and diagnostics). */
  get mediaBytes(): number { return this.media.bytes; }

  /**
   * The first `maxBytes` bytes of a part as text, for a look at the start of a large part. The part is inflated (a ZIP entry cannot
   * be read from its middle) but only the head is decoded; a UTF-16 part falls back to decoding it whole.
   */
  textHead(name: string, maxBytes: number): string | undefined {
    const b = this.bytes(name);
    if (!b) return undefined;
    // UTF-16 (byte-order mark FF FE or FE FF) cannot be cut at an arbitrary byte: decode all of it, as `text` does
    if ((b[0] === 0xff && b[1] === 0xfe) || (b[0] === 0xfe && b[1] === 0xff)) return this.text(name)?.slice(0, maxBytes);
    return new TextDecoder("utf-8").decode(b.subarray(0, maxBytes));
  }

  xml(name: string): XNode | undefined {
    const real = this.lower.get(name.toLowerCase());
    if (!real) return undefined;
    // Parsed trees are cached: relationships and styles are read many times
    const hit = this.xmlCache.get(real);
    if (hit) return hit;
    const t = this.text(real);
    if (t === undefined) return undefined;
    // Limits from OpenLimits bound depth and node count
    const x = parseXml(t, { maxDepth: this.limits.maxXmlDepth, maxNodes: this.limits.maxXmlNodes });
    this.xmlCache.set(real, x);
    return x;
  }

  /**
   * The part parsed with streaming hooks, for parts too large to hold as a tree (a sheet with a million rows). The tree is NOT
   * cached: elements the hook took over are missing from it, so only the one reader that passed the hook may use it.
   */
  xmlStreamed(name: string, hooks: XmlHooks): XNode | undefined {
    const real = this.lower.get(name.toLowerCase());
    if (!real) return undefined;
    const t = this.text(real);
    if (t === undefined) return undefined;
    // The same limits as `xml`: depth and node count are bounded whatever the hook does
    return parseXml(t, { maxDepth: this.limits.maxXmlDepth, maxNodes: this.limits.maxXmlNodes }, hooks);
  }

  /** Relationships of a part ("" for the package root), targets resolved to part names. */
  rels(part: string): Relationship[] {
    // Relationships of "a/b.xml" live in "a/_rels/b.xml.rels"
    const slash = part.lastIndexOf("/");
    const relName = `${part.slice(0, slash + 1)}_rels/${part.slice(slash + 1)}.rels`;
    const x = this.xml(relName);
    if (!x) return [];
    // External targets (URLs) are kept verbatim and never fetched; internal ones become package part names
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

const MIME: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", bmp: "image/bmp", webp: "image/webp", svg: "image/svg+xml", emf: "image/x-emf", wmf: "image/x-wmf" };
export function mimeForPart(name: string): string | undefined {
  return MIME[name.slice(name.lastIndexOf(".") + 1).toLowerCase()];
}
