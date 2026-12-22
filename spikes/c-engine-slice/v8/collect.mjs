// Records the arguments and results of V8's maths functions while $SRC renders the whole corpus: the "real scenes"
// of card P0-04. Each distinct argument pair is kept once, so one busy caller cannot fill the sample. Writes <out>/<name>.f64 as little-endian triples (x, y, V8 result); `y` is 0 for one argument.
//   VIEWDOCS_SRC=<v1.0 worktree> (cd $VIEWDOCS_SRC && npx vite-node <this file> -- <absolute out dir>)
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC;
const out = process.argv.find((a, i) => i >= 2 && a.startsWith("/"));
const corpus = join(import.meta.dirname, "../../../fixtures/corpus");
const src = (p) => import(/* @vite-ignore */ join(SRC, p));
const { createTsEngine } = await src("packages/engine-ts/src/index.ts");
const { readFontPack } = await src("packages/node/src/fonts.ts");
const { limitsFor } = await src("packages/core/src/index.ts");

/** Triples kept per function. */
const CAP = 100_000;
const calls = {};
const wrap = (name, arity) => {
  const real = Math[name];
  const store = (calls[name] = { values: [], total: 0, seen: new Set() });
  Math[name] = (...args) => {
    const r = real(...args);
    // Only the call shapes the engine uses (one or two numbers)
    if (args.length === arity) {
      store.total++;
      if (store.values.length < CAP * 3) {
        const key = arity === 2 ? `${args[0]},${args[1]}` : args[0];
        if (!store.seen.has(key)) {
          store.seen.add(key);
          store.values.push(+args[0], arity === 2 ? +args[1] : 0, r);
        }
      }
    }
    return r;
  };
};
for (const n of ["sin", "cos", "tan", "exp", "log"]) wrap(n, 1);
for (const n of ["atan2", "pow", "hypot"]) wrap(n, 2);

const engine = createTsEngine();
await engine.registerFonts(readFontPack(join(SRC, "packages/fonts")));
const manifest = new Map(readFileSync(join(corpus, "MANIFEST.md"), "utf8").split("\n").filter((l) => l.startsWith("| ") && l.includes("/"))
  .map((l) => l.slice(2).split(" | ")).map((c) => [c[0], { name: c[1], password: c[2] }]));
const files = readdirSync(corpus, { recursive: true, encoding: "utf8" })
  .filter((f) => f.includes("/") && !f.startsWith("images/") && !f.split("/").pop().startsWith(".") && statSync(join(corpus, f)).isFile()).sort();
let opened = 0, drawn = 0;
for (const f of files) {
  const entry = manifest.get(f);
  if (!entry) throw new Error(`no manifest row: ${f}`);
  let doc;
  try {
    const bytes = new Uint8Array(readFileSync(join(corpus, f)));
    doc = await engine.open({ name: entry.name, bytes, limits: limitsFor("desktop"), ...(entry.password ? { password: entry.password } : {}) });
  } catch { continue; }
  opened++;
  if (doc.kind !== "sheet") {
    const slides = doc.kind === "slides";
    for (let i = 0; i < Math.min(slides ? doc.slideCount : doc.pageCount, 3); i++) {
      try { await doc.render(slides ? { slide: i, scale: 1 } : { page: i, scale: 1 }); drawn++; } catch { /* a typed error is expected for hostile files */ }
    }
  }
  doc.dispose();
}
mkdirSync(out, { recursive: true });
for (const [name, store] of Object.entries(calls)) {
  writeFileSync(join(out, `${name}.f64`), Buffer.from(new Float64Array(store.values).buffer));
  console.log(`${name}: ${store.total} calls, ${store.values.length / 3} distinct kept`);
}
// A fixed sweep, the same on every run: exp and ln are never called by the corpus, so the real set cannot judge them
let seed = 1;
const next = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
const SWEEP = { sin: () => [(next() - 0.5) * 14], cos: () => [(next() - 0.5) * 14], tan: () => [(next() - 0.5) * 3],
  exp: () => [(next() - 0.5) * 40], log: () => [next() * 1e6], atan2: () => [next() - 0.5, next() - 0.5],
  pow: () => [next() * 10, (next() - 0.5) * 8], hypot: () => [(next() - 0.5) * 2000, (next() - 0.5) * 2000] };
mkdirSync(join(out, "sweep"), { recursive: true });
for (const [name, args] of Object.entries(SWEEP)) {
  const values = [];
  for (let i = 0; i < CAP; i++) {
    const [x, y = 0] = args();
    values.push(x, y, name === "atan2" || name === "pow" || name === "hypot" ? Math[name](x, y) : Math[name](x));
  }
  writeFileSync(join(out, "sweep", `${name}.f64`), Buffer.from(new Float64Array(values).buffer));
}
console.log(`files ${files.length}, opened ${opened}, pages drawn ${drawn}`);
