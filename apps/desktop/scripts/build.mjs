// Builds the desktop app into dist/: type-checks and compiles the workspace packages, bundles main, engine and preload
// with esbuild (Node CJS, Electron external), bundles the renderer with Vite, and copies the OFL font pack.
import { cpSync, mkdirSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";
import { build } from "esbuild";
import react from "@vitejs/plugin-react";
import { build as viteBuild } from "vite";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = join(root, "..", "..");
const dist = join(root, "dist");

// 1. Compile the workspace packages the app imports (their package.json exports point at dist/)
execFileSync("npx", ["tsc", "-b", "packages/core", "packages/engine-ts", "packages/node", "packages/protocol", "packages/react", "packages/ui-dom", "packages/tokens"], { cwd: repo, stdio: "inherit" });

// 2. Fresh output folder
rmSync(dist, { recursive: true, force: true });
mkdirSync(dist, { recursive: true });

// 3. Node-side bundles: one file each, everything but Electron inlined (the packaged app has no node_modules)
const shared = { bundle: true, platform: "node", format: "cjs", target: "node22", sourcemap: true, external: ["electron"], logLevel: "info" };
await build({ ...shared, entryPoints: [join(root, "src/main/main.ts")], outfile: join(dist, "main/main.cjs") });
await build({ ...shared, entryPoints: [join(root, "src/engine/host.ts")], outfile: join(dist, "engine/host.cjs") });
await build({ ...shared, entryPoints: [join(root, "src/preload/preload.ts")], outfile: join(dist, "preload/preload.cjs") });

// 4. The renderer: a normal browser bundle (relative asset URLs because it loads from file://)
await viteBuild({
  root: join(root, "src/renderer"),
  base: "./",
  plugins: [react()],
  build: { outDir: join(dist, "renderer"), emptyOutDir: true, target: "chrome140", sourcemap: true },
  logLevel: "warn",
});

// 5. The font pack next to the engine bundle: the engine host reads it from ../fonts
mkdirSync(join(dist, "fonts"), { recursive: true });
for (const item of ["manifest.json", "files", "licenses", "ATTRIBUTION.md"]) cpSync(join(repo, "packages/fonts", item), join(dist, "fonts", item), { recursive: true });
