// Builds the extension into dist/: type-checks and compiles the workspace packages, then bundles the extension host (Node CJS), the
// engine worker (Node CJS) and the webview (browser IIFE with its stylesheet) with esbuild, and writes the OFL font pack, brotli-compressed.
// Usage: node scripts/build.mjs [--watch] [--production]
//   --watch       rebuild the three bundles on change (the packages are compiled once at start)
//   --production  minify the webview, leave source maps out (scripts/package.mjs uses it)
import { mkdirSync, rmSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";
import { build, context } from "esbuild";
import { packFonts } from "./pack-fonts.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(root, "..", "..");
const dist = join(root, "dist");
const watch = process.argv.includes("--watch");
const production = process.argv.includes("--production");

/** Marks the plugin's own resolve calls so they are not intercepted again. */
const DEDUPE = Symbol("dedupe");

/**
 * Ported from apps/desktop/scripts/build.mjs @ 42fc6d7; keep behaviour in step.
 * esbuild plugin: one copy of each package name and version in a bundle, whatever the install layout. A package reached through two
 * folders would otherwise be bundled twice (zod was, at about 0.8 MB each time).
 */
function dedupePackages() {
  // The first folder seen for a name@version is the one every later import of it uses
  const canonical = new Map();
  const marker = `${sep}node_modules${sep}`;
  return {
    name: "dedupe-packages",
    setup(b) {
      b.onResolve({ filter: /^[^./]/ }, async (args) => {
        // 1. Entry points, relative paths and the plugin's own calls resolve normally
        if (args.kind === "entry-point" || args.pluginData === DEDUPE) return undefined;
        const r = await b.resolve(args.path, { kind: args.kind, importer: args.importer, resolveDir: args.resolveDir, pluginData: DEDUPE });
        const at = r.path.lastIndexOf(marker);
        if (r.errors.length > 0 || r.external || at < 0) return r;
        // 2. The package folder is the segment after the last node_modules (two for a scope); its package.json names it
        const parts = r.path.slice(at + marker.length).split(sep);
        const folder = r.path.slice(0, at + marker.length) + parts.slice(0, parts[0]?.startsWith("@") ? 2 : 1).join(sep);
        const pkg = createRequire(join(folder, "noop.js"))("./package.json");
        const key = `${pkg.name}@${pkg.version}`;
        // 3. Redirect into the first copy; its relative imports then stay inside it
        if (!canonical.has(key)) canonical.set(key, folder);
        const first = canonical.get(key);
        return first === folder ? r : { ...r, path: first + r.path.slice(folder.length) };
      });
    },
  };
}

// 1. Compile the workspace packages the extension imports (their package.json exports point at dist/)
// Run tsc's own script with this Node: spawning "npx" fails on Windows, where it is npx.cmd and execFileSync does not use a shell
const tsc = createRequire(join(repo, "package.json")).resolve("typescript/bin/tsc");
execFileSync(process.execPath, [tsc, "-b", "packages/core", "packages/engine-ts", "packages/node", "packages/protocol", "packages/react", "packages/ui-dom", "packages/tokens"], { cwd: repo, stdio: "inherit" });

// 2. Fresh output folder (a watch run keeps what the watchers write)
rmSync(dist, { recursive: true, force: true });
mkdirSync(dist, { recursive: true });

/** Node-side bundles: one file each, everything but `vscode` inlined (the packaged extension has no node_modules). */
const node = {
  bundle: true, platform: "node", format: "cjs", target: "node22", sourcemap: !production, minifyWhitespace: true, minifySyntax: true,
  external: ["vscode"], plugins: [dedupePackages()], logLevel: "info",
};
/** The webview: a browser bundle for the Chromium of VS Code's Electron; no inline script or style (the page's policy forbids them). */
const web = {
  bundle: true, platform: "browser", format: "iife", target: "chrome134", sourcemap: !production, minify: production, jsx: "automatic",
  define: { "process.env.NODE_ENV": JSON.stringify(production ? "production" : "development") }, loader: { ".css": "css" },
  plugins: [dedupePackages()], logLevel: "info",
};
const jobs = [
  { ...node, entryPoints: [join(root, "src/extension.ts")], outfile: join(dist, "host/extension.cjs") },
  { ...node, entryPoints: [join(root, "src/engine/worker.ts")], outfile: join(dist, "engine/worker.cjs") },
  { ...web, entryPoints: [join(root, "src/webview/index.tsx")], outfile: join(dist, "webview/main.js") },
];

// 3. Bundle: once, or watching all three
if (watch) {
  const contexts = await Promise.all(jobs.map((job) => context(job)));
  await Promise.all(contexts.map((c) => c.watch()));
} else {
  for (const job of jobs) await build(job);
}

// 4. The font pack next to the worker: the worker reads it from ../fonts. The files are the ones the desktop app ships, each stored brotli-compressed
// (`files/<name>.ttf.br`, 3.7 MB instead of 4.5 MB in the VSIX); `src/engine/font-pack.ts` decodes and verifies them. A compressed font is cached by
// content in `.tsbuild/fonts-br`, so only the first build pays for the slow, smallest brotli setting.
const fonts = packFonts({ source: join(repo, "packages/fonts"), target: join(dist, "fonts"), cache: join(root, ".tsbuild/fonts-br") });

// 5. Sizes and budgets: a warning in the build log, never a failure, so the reviewer sees the number when it moves
const BUDGETS = [
  ["extension host (host/extension.cjs)", "host/extension.cjs", 400 * 1024],
  ["engine worker (engine/worker.cjs)", "engine/worker.cjs", 2.4 * 1024 * 1024],
  ["webview script (webview/main.js)", "webview/main.js", production ? 450 * 1024 : 3 * 1024 * 1024],
];
for (const [label, file, budget] of BUDGETS) {
  const bytes = statSync(join(dist, file)).size;
  const line = `  ${label.padEnd(42)} ${(bytes / 1024).toFixed(0).padStart(6)} KB  (budget ${(budget / 1024).toFixed(0)} KB)`;
  console.log(bytes > budget ? `WARNING over budget:${line}` : `size ok:${line}`);
}
const fontBudget = 4 * 1024 * 1024;
const fontLine = `  ${"font pack (fonts/files, compressed)".padEnd(42)} ${(fonts.packedBytes / 1024).toFixed(0).padStart(6)} KB  (budget ${(fontBudget / 1024).toFixed(0)} KB; ${(fonts.plainBytes / 1024).toFixed(0)} KB decoded)`;
console.log(fonts.packedBytes > fontBudget ? `WARNING over budget:${fontLine}` : `size ok:${fontLine}`);
if (watch) console.log("watching for changes (Ctrl+C to stop)");
