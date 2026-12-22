// Records the bytes `$SRC`'s transition compositor gives, one FNV-1a hash per kind and option over every progress.
// Run from the `$SRC` checkout:
//   TRANSITIONS_OUT=<transitions.json> ELECTRON_RUN_AS_NODE=1 <electron> <vite-node.mjs> <this file>
import { writeFileSync } from "node:fs";

// The target is named in the environment and must be a JSON file, so no program argument is ever written over
const out = process.env["TRANSITIONS_OUT"];
if (!out?.endsWith(".json")) throw new Error("set TRANSITIONS_OUT to a .json file");
const { compositeTransition } = await import(`${process.cwd()}/packages/engine-ts/src/slides/anim.ts`);

interface Bitmap { width: number; height: number; rgba: Uint8Array }
const layered = ["flip", "prism", "gallery", "conveyor", "switch", "doors", "window", "ferris", "flythrough", "fallOver", "drape", "curtains", "wind", "prestige"];
const flat = ["cut", "fade", "flash", "push", "pan", "cover", "pull", "uncover", "reveal", "wipe", "split", "circle", "diamond", "plus", "zoom", "newsflash", "wheel", "clock", "wedge", "blinds", "checker", "comb", "strips", "randomBar", "dissolve", "glitter", "shred", "cube", "ripple", "vortex", "honeycomb", "rotate", "orbit", "unknownKind", ""];
const options = ["", "l", "r", "u", "d", "lu", "rd", "ru", "ld", "horz", "vert", "in", "out", "horzin", "vertout", "throughBlack", "2", "8", "counterClockwise", "wedge"];
const layeredOptions = ["", "l", "r", "u", "d", "horz", "vert", "in", "out", "content", "u-inverted", "u-content-inverted", "invX", "out-bounce"];
const progress = [0, 0.04, 0.25, 0.5, 0.77, 0.99, 1, -0.5, 1.5, Number.NaN];

const generator = (n: number): (() => number) => {
  let r = (n * 2654435761) >>> 0 || 1;
  return () => { r ^= r << 13; r >>>= 0; r ^= r >>> 17; r ^= r << 5; r >>>= 0; return r / 4294967296; };
};
const frame = (next: () => number, width: number, height: number): Bitmap => ({
  width, height,
  rgba: Uint8Array.from({ length: width * height * 4 }, (_, i) => (i % 4 === 3 ? (next() < 0.9 ? 255 : Math.floor(next() * 256)) : Math.floor(next() * 256))),
});
const fnv = (h: number, bytes: Uint8Array): number => {
  for (const b of bytes) h = Math.imul(h ^ b, 16777619) >>> 0;
  return h;
};

let n = 0;
const cases: [string, string, number, string][] = [];
const run = (kind: string, option: string, large: boolean): void => {
  const next = generator(++n);
  const w = large ? 96 : 1 + Math.floor(next() * 23), h = large ? 54 : 1 + Math.floor(next() * 23);
  const to = frame(next, w, h);
  let from = !large && n % 8 === 0 ? frame(next, 1 + Math.floor(next() * 23), 1 + Math.floor(next() * 23)) : frame(next, w, h);
  if (!large && n % 13 === 0) from = { ...from, rgba: from.rgba.subarray(0, Math.floor(from.rgba.length / 2)) };
  let hash = 2166136261;
  for (const p of progress) hash = fnv(hash, compositeTransition(kind, from, to, p, option).rgba);
  cases.push([kind, option, n, hash.toString(16)]);
};
for (const kind of [...flat, ...layered]) for (const option of options) run(kind, option, false);
for (const kind of layered) for (const option of layeredOptions) run(kind, option, true);
writeFileSync(out, `${JSON.stringify(cases)}\n`);
console.log(`${cases.length} cases`);
