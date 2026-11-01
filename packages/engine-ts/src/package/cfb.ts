// Compound File Binary (OLE2) reader: the container of legacy .doc/.xls and of encrypted OOXML packages.
// Read-only and bounds-checked; sector chains are followed with loop detection (WordCraft doc/src/cfb_guard.rs idea).

import { CorruptDocumentError, LimitError } from "@viewdocs/core";

/** A parsed compound file with access to its streams by name (case-insensitive, any storage depth). */
export interface CompoundFile {
  readonly names: readonly string[];
  stream(name: string): Uint8Array | undefined;
}

const SIG = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const FREE = 0xffffffff, END = 0xfffffffe;

/** Parses a compound file; `maxBytes` caps any single stream. */
export function parseCfb(b: Uint8Array, maxBytes: number): CompoundFile {
  // Header signature and minimum size
  if (b.length < 512 || !SIG.every((v, i) => b[i] === v)) throw new CorruptDocumentError("not a compound file");
  const u16 = (o: number): number => (b[o] ?? 0) | ((b[o + 1] ?? 0) << 8);
  const u32 = (o: number): number => (u16(o) | (u16(o + 2) << 16)) >>> 0;
  // 1. Header: sector sizes and the starting points of the FAT, directory, mini FAT and DIFAT
  // Sector sizes: 512 (v3) or 4096 (v4) bytes; mini sectors are usually 64
  const sectorShift = u16(30), miniShift = u16(32);
  if (sectorShift !== 9 && sectorShift !== 12) throw new CorruptDocumentError("sector size");
  const ss = 1 << sectorShift, mss = 1 << miniShift;
  const numFat = u32(44), dirStart = u32(48), miniCutoff = u32(56), miniFatStart = u32(60), difatStart = u32(68), numDifat = u32(72);
  const sectorCount = Math.floor((b.length - ss) / ss) + 1;
  const sectorOff = (s: number): number => (s + 1) * ss;
  if (numFat > sectorCount) throw new CorruptDocumentError("FAT size");
  // 2. FAT sector list: 109 entries in the header, the rest in the DIFAT chain
  const fatSectors: number[] = [];
  for (let i = 0; i < 109 && fatSectors.length < numFat; i++) fatSectors.push(u32(76 + i * 4));
  let d = difatStart;
  for (let n = 0; n < numDifat && d !== END && d !== FREE && d < sectorCount && fatSectors.length < numFat; n++) {
    const o = sectorOff(d);
    for (let i = 0; i < ss / 4 - 1 && fatSectors.length < numFat; i++) fatSectors.push(u32(o + i * 4));
    d = u32(o + ss - 4);
  }
  const fat = new Uint32Array(fatSectors.length * (ss / 4));
  fatSectors.forEach((s, k) => { const o = sectorOff(s); for (let i = 0; i < ss / 4; i++) fat[k * (ss / 4) + i] = o + i * 4 + 4 <= b.length ? u32(o + i * 4) : FREE; });
  // 3. Chain walker with loop detection and a size cap
  const chain = (start: number, table: Uint32Array, limit: number): number[] => {
    // Follow a FAT chain; loops and out-of-table sectors are corruption, long chains a limit
    const out: number[] = [];
    const seen = new Set<number>();
    for (let s = start; s !== END && s !== FREE; s = table[s] ?? END) {
      if (seen.has(s) || s >= table.length) throw new CorruptDocumentError("sector chain");
      seen.add(s);
      out.push(s);
      if (out.length > limit) throw new LimitError("maxPartBytes");
    }
    // Sector numbers in file order
    return out;
  };
  const read = (start: number, size: number): Uint8Array => {
    // Regular streams: copy sector by sector, the last one partially
    if (size > maxBytes) throw new LimitError("maxPartBytes", size, maxBytes);
    const out = new Uint8Array(size);
    let o = 0;
    // The chain may not be longer than the declared size needs
    for (const s of chain(start, fat, Math.ceil(size / ss) + 1)) {
      const off = sectorOff(s);
      const n = Math.min(ss, size - o);
      if (n <= 0) break;
      out.set(b.subarray(off, Math.min(b.length, off + n)), o);
      o += n;
    }
    return out;
  };
  // 4. Directory entries (128 bytes each): name, type, start sector, size
  const dirBytes: number[] = chain(dirStart, fat, 100_000);
  const entries: { name: string; type: number; start: number; size: number }[] = [];
  for (const s of dirBytes) for (let k = 0; k < ss / 128; k++) {
    const o = sectorOff(s) + k * 128;
    const nlen = Math.min(64, u16(o + 64));
    let name = "";
    for (let i = 0; i + 2 < nlen; i += 2) name += String.fromCharCode(u16(o + i));
    entries.push({ name, type: b[o + 66] ?? 0, start: u32(o + 116), size: u32(o + 120) });
  }
  // The first entry must be the root storage; it owns the mini stream
  const root = entries[0];
  if (!root || root.type !== 5) throw new CorruptDocumentError("root entry");
  // 5. Mini stream (small streams live in 64-byte sectors inside the root entry's stream)
  const ministream = root.size > 0 ? read(root.start, root.size) : new Uint8Array(0);
  const miniFatList = miniFatStart === END || miniFatStart === FREE ? [] : chain(miniFatStart, fat, 100_000);
  const miniFat = new Uint32Array(miniFatList.length * (ss / 4));
  miniFatList.forEach((s, k) => { const o = sectorOff(s); for (let i = 0; i < ss / 4; i++) miniFat[k * (ss / 4) + i] = u32(o + i * 4); });
  const readMini = (start: number, size: number): Uint8Array => {
    // Small streams live in the mini stream, addressed by mini-sector index
    const out = new Uint8Array(size);
    let o = 0;
    // Same chain walk, over the mini FAT
    for (const s of chain(start, miniFat, Math.ceil(size / mss) + 1)) {
      const n = Math.min(mss, size - o);
      if (n <= 0) break;
      out.set(ministream.subarray(s * mss, s * mss + n), o);
      o += n;
    }
    return out;
  };
  return {
    // Only stream entries (type 2) are exposed, looked up case-insensitively
    names: entries.filter((e) => e.type === 2).map((e) => e.name),
    stream(name: string): Uint8Array | undefined {
      // Streams below the cutoff live in the mini stream
      const e = entries.find((x) => x.type === 2 && x.name.toLowerCase() === name.toLowerCase());
      if (!e) return undefined;
      return e.size < miniCutoff ? readMini(e.start, e.size) : read(e.start, e.size);
    },
  };
}
