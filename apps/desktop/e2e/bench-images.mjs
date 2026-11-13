// Image micro-benchmarks (performance round 3, phase 0): the numbers of review §6, at fixed sizes, on the TypeScript sources.
// Run through vite-node:  pnpm bench:images [runs]   (default 5; the median is printed, each run uses fresh buffers so no cache
// hides the cost). Plain Node, not Electron: treat the numbers as a hypothesis and confirm with bench:engine and bench:calls.
// Not part of the pass/fail suite.
import { performance } from "node:perf_hooks";
import { Canvas, parseColor } from "../../../packages/engine-ts/src/raster/canvas.js";
import { reduceBox } from "../../../packages/engine-ts/src/raster/reduce.js";
import { decodeJpeg } from "../../../packages/engine-ts/src/image/jpeg.js";
import { decodePng } from "../../../packages/engine-ts/src/image/png.js";
import { createTsEngine } from "../../../packages/engine-ts/src/index.js";
import { limitsFor } from "@viewdocs/core/formats";
import { photoJpeg, photoPixels, photoPng, scanPdf } from "../../../packages/engine-ts/test/fixtures/photos.js";

const RUNS = Number(process.argv[2] ?? 5);
/** Median of a list of numbers. */
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
/** Time of one call in milliseconds. */
const ms = (fn) => { const t = performance.now(); fn(); return performance.now() - t; };
/** Prints one result line. */
const show = (label, samples) => console.log(`${label.padEnd(58)} ${median(samples).toFixed(1).padStart(8)} ms`);

/** A picture object with fresh pixel bytes (a new buffer defeats the reduced-copy cache). */
const picture = (w, h, alpha) => {
  const rgba = photoPixels(w, h, 1);
  // A translucent variant: every other pixel is half transparent, so the alpha paths are exercised
  if (alpha) for (let i = 3; i < rgba.length; i += 8) rgba[i] = 128;
  return { width: w, height: h, rgba };
};

// ---- Canvas.drawImage ------------------------------------------------------------------------------------------
const draw = (src, dw, dh, label, alpha = false) => {
  // One timed draw per run; the median of the runs is printed
  const samples = [];
  for (let r = 0; r < RUNS; r++) {
    // A fresh canvas and picture each run (a reused picture would hit the reduced-copy cache); the canvas is the destination's size
    // so the whole draw is inside it
    const img = picture(src[0], src[1], alpha);
    const canvas = new Canvas(dw, dh, parseColor("#ffffff"));
    samples.push(ms(() => canvas.drawImage(img, 0, 0, dw, dh)));
  }
  show(label, samples);
};
draw([3000, 2000], 1700, 1133, "drawImage 3000x2000 -> 1700x1133 (page width, scale 1.5)");
draw([3000, 2000], 2550, 1700, "drawImage 3000x2000 -> 2550x1700 (page width, retina)");
draw([3000, 2000], 2550, 1700, "drawImage 3000x2000 -> 2550x1700, translucent source", true);
draw([1200, 800], 2550, 1700, "drawImage 1200x800 -> 2550x1700 (enlarged)");

// ---- reduceBox (thumbnail) ---------------------------------------------------------------------------------------
{
  const samples = [];
  for (let r = 0; r < RUNS; r++) {
    // The first reduction of a picture (a new buffer each run) by the factor a thumbnail needs
    const img = picture(3000, 2000, false);
    samples.push(ms(() => reduceBox(img, 12, 12)));
  }
  show("reduceBox 3000x2000 by 12 (thumbnail, first time)", samples);
}

// ---- decoders ------------------------------------------------------------------------------------------------------
{
  // The 12 MP pictures are made once; decoding reads them again every run
  const jpg = photoJpeg(4000, 3000, 1), png = photoPng(4000, 3000, 1);
  const decode = (label, fn, bytes) => {
    const samples = [];
    for (let r = 0; r < Math.min(RUNS, 3); r++) samples.push(ms(() => { if (!fn(bytes, 40_000_000)) throw new Error(`${label} did not decode`); }));
    show(label, samples);
  };
  decode("decodeJpeg 4000x3000 (12 MP, 4:2:0)", decodeJpeg, jpg);
  decode("decodePng 4000x3000 (12 MP, RGB)", decodePng, png);
  // N-6b: the same picture decoded at 1/2, 1/4 and 1/8 of its size (the work of the transform and the colour conversion shrinks)
  for (const d of [2, 4, 8]) decode(`decodeJpeg 4000x3000 at 1/${d} size (N-6b)`, (bytes, max) => decodeJpeg(bytes, max, d), jpg);
}

// ---- PDF: a scanned page ---------------------------------------------------------------------------------------------
// Two scan pages (2500x3300 pixels each, a JPEG per page): the first render decodes, the later ones reuse what is cached. Measured
// with the reduced JPEG decode of N-6b on and off (the engine option), so its effect is a pair of lines, not a guess.
{
  const bytes = scanPdf({ count: 2, w: 2500, h: 3300, filter: "dct" });
  for (const reducedJpeg of [true, false]) {
    const first = [], again = [], thumb = [], tiles = [];
    for (let r = 0; r < Math.min(RUNS, 3); r++) {
      // A fresh engine per run: nothing is cached from the previous run
      const engine = createTsEngine({ reducedJpeg });
      const doc = await engine.open({ name: "scan.pdf", bytes, limits: limitsFor("desktop") });
      let t = performance.now();
      await doc.render({ page: 0, scale: 2 });
      first.push(performance.now() - t);
      t = performance.now();
      await doc.render({ page: 0, scale: 2 });
      again.push(performance.now() - t);
      t = performance.now();
      await doc.render({ page: 0, scale: 0.3 });
      thumb.push(performance.now() - t);
      // Four tiles of the page at scale 2 (a zoomed view draws tiles, each one reduces the image again today)
      t = performance.now();
      for (let k = 0; k < 4; k++) await doc.renderArea({ page: 0, scale: 2, area: { x: (k % 2) * 306, y: Math.floor(k / 2) * 396, w: 306, h: 396 } });
      tiles.push(performance.now() - t);
      doc.dispose?.();
    }
    const tag = reducedJpeg ? "reduced decode on " : "reduced decode off";
    show(`pdf scan 2500x3300 [${tag}]: page 0 at scale 2, first render`, first);
    show(`pdf scan 2500x3300 [${tag}]: page 0 at scale 2, again`, again);
    show(`pdf scan 2500x3300 [${tag}]: page 0 thumbnail (scale 0.3)`, thumb);
    show(`pdf scan 2500x3300 [${tag}]: page 0 four tiles at scale 2`, tiles);
  }
}
