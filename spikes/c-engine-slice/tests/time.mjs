// $SRC draws the same scenes: median of 10, first cold and then after 200 warm-up runs (what a long-running
// engine reaches). Prints one JSON line.   VIEWDOCS_SRC=<v1.0 worktree> (cd it && npx vite-node <this file> -- /x)
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC;
const src = (p) => import(/* @vite-ignore */ join(SRC, p));
const { renderScene, ImageCache } = await src("packages/engine-ts/src/scene/render-scene.ts");
const { FontDb } = await src("packages/engine-ts/src/fonts/font-db.ts");
const { readFontPack } = await src("packages/node/src/fonts.ts");

const fonts = new FontDb();
fonts.add(readFontPack(join(SRC, "packages/fonts")));
const oracle = join(import.meta.dirname, "../../../fixtures/oracle/scenes");
const median = (scene, scale) => {
  const times = [];
  for (let i = 0; i < 10; i++) {
    const start = process.hrtime.bigint();
    renderScene(scene, { scale }, fonts, new ImageCache());
    times.push(Number(process.hrtime.bigint() - start) / 1e6);
  }
  times.sort((a, b) => a - b);
  return (times[4] + times[5]) / 2;
};
const out = {};
for (const name of ["text", "path", "shadow"]) {
  const scene = JSON.parse(readFileSync(join(oracle, `${name}.json`), "utf8"));
  for (const scale of [1, 2]) {
    const cold = median(scene, scale);
    for (let i = 0; i < 200; i++) renderScene(scene, { scale }, fonts, new ImageCache());
    out[`${name}@${scale}`] = { cold, warm: median(scene, scale) };
  }
}
console.log(JSON.stringify(out));
