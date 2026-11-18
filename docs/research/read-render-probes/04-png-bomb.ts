// Probe: a PNG whose header says 1x1 but whose IDAT stream inflates to hundreds of MiB. Is the inflated size bounded by the header?
import { performance } from "node:perf_hooks";

// The repo root: run the probe from there
const REPO = process.cwd();
const { decodeImage } = await import(`${REPO}/packages/engine-ts/dist/image/decode.js`);
const { zlibSync } = await import(`${REPO}/node_modules/fflate/esm/index.mjs`);

/** Writes a big-endian u32. */
const be32 = (n: number): number[] => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
/** One PNG chunk (the decoder does not check CRCs, so zeros stand in for them). */
const chunk = (type: string, data: Uint8Array): number[] => [...be32(data.length), ...[...type].map((c) => c.charCodeAt(0)), ...data, 0, 0, 0, 0];

for (const mib of [4, 64, 320]) {
  // 1x1, 8-bit RGBA: the header allows 4 bytes of pixels plus one filter byte, i.e. 5 bytes of inflated data
  const ihdr = new Uint8Array([...be32(1), ...be32(1), 8, 6, 0, 0, 0]);
  const idat = zlibSync(new Uint8Array(mib * 1024 * 1024), { level: 1 });
  const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, ...chunk("IHDR", ihdr), ...chunk("IDAT", idat), ...chunk("IEND", new Uint8Array())]);
  const rss0 = process.memoryUsage().rss, ext0 = process.memoryUsage().arrayBuffers, t0 = performance.now();
  const img = decodeImage(png);
  const dRss = Math.round((process.memoryUsage().rss - rss0) / 1048576);
  console.log(`IDAT inflates to ${mib} MiB (file ${Math.round(png.length / 1024)} KiB, ratio ${Math.round((mib * 1048576) / png.length)}:1), header allows 5 bytes -> decoded ${img ? `${img.width}x${img.height}` : "undefined"}, ${Math.round(performance.now() - t0)} ms, RSS change ${dRss} MiB (peak RSS now ${Math.round(process.resourceUsage().maxRSS / 1024)} MiB)`);
  void ext0;
}
