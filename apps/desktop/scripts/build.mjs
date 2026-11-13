// Builds the desktop app into dist/: type-checks and compiles the workspace packages, bundles main, engine and preload
// with esbuild (Node CJS, Electron external, minified), bundles the renderer with Vite, copies the OFL font pack and makes the
// engine's V8 code cache. Development, tests and the packaged app all run this same output (scripts/package.mjs ships it).
import { cpSync, mkdirSync, readdirSync, rmSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";
import { build } from "esbuild";
import react from "@vitejs/plugin-react";
import { build as viteBuild } from "vite";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(root, "..", "..");
const dist = join(root, "dist");
/** Path of this repo's Electron binary (the `electron` package exports it). */
const electronBinary = createRequire(import.meta.url)("electron");

/** Marks the plugin's own resolve calls so they are not intercepted again. */
const DEDUPE = Symbol("dedupe");

/**
 * esbuild plugin: one copy of each package name and version in a bundle, whatever the install layout. A package reached through
 * two folders (stale links of an older install, or two dependents resolving apart) would otherwise be bundled twice: zod
 * was, at about 0.8 MB each time.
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

// 1. Compile the workspace packages the app imports (their package.json exports point at dist/)
execFileSync("npx", ["tsc", "-b", "packages/core", "packages/engine-ts", "packages/node", "packages/protocol", "packages/react", "packages/ui-dom", "packages/tokens"], { cwd: repo, stdio: "inherit" });

// 2. Fresh output folder
rmSync(dist, { recursive: true, force: true });
mkdirSync(dist, { recursive: true });

// 3. Node-side bundles: one file each, everything but Electron inlined (the packaged app has no node_modules). Whitespace and
// syntax are minified, identifiers are not: error names stay readable in logs, and `keepNames` (needed with mangling) wraps inner
// closures in calls that slowed opening by up to 20 % (desktop-performance §8, S-4). Source maps stay outside the package
const shared = {
  bundle: true, platform: "node", format: "cjs", target: "node22", sourcemap: true, minifyWhitespace: true, minifySyntax: true,
  external: ["electron"], plugins: [dedupePackages()], logLevel: "info",
};
await build({ ...shared, entryPoints: [join(root, "src/main/main.ts")], outfile: join(dist, "main/main.cjs") });
await build({ ...shared, entryPoints: [join(root, "src/engine/host.ts")], outfile: join(dist, "engine/host.cjs") });
await build({ ...shared, entryPoints: [join(root, "src/engine/boot.ts")], outfile: join(dist, "engine/boot.cjs") });
await build({ ...shared, entryPoints: [join(root, "src/preload/preload.ts")], outfile: join(dist, "preload/preload.cjs") });

// 4. The renderer: a normal browser bundle (relative asset URLs because it loads from file://)
await viteBuild({
  root: join(root, "src/renderer"),
  base: "./",
  plugins: [react()],
  resolve: { dedupe: ["react", "react-dom", "scheduler", "zustand"] },
  build: { outDir: join(dist, "renderer"), emptyOutDir: true, target: "chrome140", sourcemap: true },
  logLevel: "warn",
});

// 5. The font pack next to the engine bundle: the engine host reads it from ../fonts
mkdirSync(join(dist, "fonts"), { recursive: true });
for (const item of ["manifest.json", "files", "licenses", "ATTRIBUTION.md"]) cpSync(join(repo, "packages/fonts", item), join(dist, "fonts", item), { recursive: true });

// 6. The engine's V8 code cache, made by this Electron's V8 after a boot of the bundle (needs the fonts of step 5)
execFileSync(electronBinary, [join(root, "scripts/make-code-cache.mjs"), join(dist, "engine/host.cjs")], { env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" }, stdio: "inherit" });

// 7. Size budgets (performance round 3, N-14): every byte of the engine bundle is read and compiled before the engine is ready, and the
// renderer's bundle before the window can paint. Exceeding a budget is a warning in the build log, never a failure, so that a feature is
// not blocked by it; the reviewer sees the number when it moves.
const BUDGETS = [
  ["engine bundle (host.cjs)", () => statSync(join(dist, "engine/host.cjs")).size, 2.2 * 1024 * 1024],
  ["renderer scripts (renderer/assets/*.js)", () => readdirSync(join(dist, "renderer/assets")).filter((f) => f.endsWith(".js")).reduce((sum, f) => sum + statSync(join(dist, "renderer/assets", f)).size, 0), 450 * 1024],
];
for (const [label, size, budget] of BUDGETS) {
  const bytes = size();
  const line = `  ${label.padEnd(42)} ${(bytes / 1024).toFixed(0).padStart(6)} KB  (budget ${(budget / 1024).toFixed(0)} KB)`;
  console.log(bytes > budget ? `WARNING over budget:${line}` : `size ok:${line}`);
}

