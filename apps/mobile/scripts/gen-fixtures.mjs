#!/usr/bin/env node
// Generates the documents the end-to-end tests open (plan MOB-33) into e2e/.fixtures with a manifest.json (key → file name).
// The documents are made by desktop's fixture script (no proprietary files); it is run as a child process, not imported,
// because apps never import each other (convention §6) and its engine fixtures are TypeScript that vite-node resolves.
import { spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. Paths: this script is apps/mobile/scripts; desktop's generator is a sibling app
const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "../../..");
const outDir = resolve(here, "../e2e/.fixtures");
const generator = join(repoRoot, "apps/desktop/e2e/make-fixtures.mjs");

// 2. Start from an empty folder so a removed fixture cannot linger
rmSync(outDir, { recursive: true, force: true });
mkdirSync(outDir, { recursive: true });

// 3. Run the generator through vite-node (argv as an array, no shell); it prints name → path as JSON on its last line
const viteNode = createRequire(import.meta.url).resolve("vite-node/vite-node.mjs");
const run = spawnSync(process.execPath, [viteNode, generator, outDir], { cwd: repoRoot, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
if (run.status !== 0) {
  process.stderr.write(run.stderr);
  process.exit(run.status ?? 1);
}

// 4. Keep only the file names: the app finds each fixture by key inside its own bundle
const byKey = JSON.parse(run.stdout.trim().split("\n").pop());
const manifest = Object.fromEntries(Object.entries(byKey).map(([key, path]) => [key, basename(path)]));
writeFileSync(join(outDir, "manifest.json"), JSON.stringify(manifest, undefined, 2));
const count = Object.keys(manifest).length;
process.stdout.write(`${count} fixtures written to ${outDir} (${readFileSync(join(outDir, "manifest.json")).length} byte manifest)\n`);
