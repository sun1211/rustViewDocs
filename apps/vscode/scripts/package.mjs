// Packages the extension (plan VS5-06): a production build (minified webview, no source maps), then `vsce package` into one universal VSIX.
// Everything is bundled, so no dependencies are installed or checked (`--no-dependencies`), and `.vscodeignore` ships only dist/, media/ and the docs.
// Usage: node scripts/package.mjs [--no-build]   -> apps/vscode/DocViewer-<version>.vsix
import { readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import { unzipSync } from "fflate";
import { createVSIX } from "@vscode/vsce";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const out = join(root, `${manifest.name}-${manifest.version}.vsix`);

// 1. A production build first: the VSIX must hold what `--production` made, never a development bundle
if (!process.argv.includes("--no-build")) {
  const built = spawnSync(process.execPath, [join(root, "scripts/build.mjs"), "--production"], { cwd: root, stdio: "inherit" });
  if (built.status !== 0) process.exit(built.status ?? 1);
}

// 2. Pack. vsce prints warnings (a missing repository field, an SVG in the README…) and they stay visible: a clean pack has none
await createVSIX({ cwd: root, packagePath: out, dependencies: false, useYarn: false, allowStarActivation: false, skipLicense: false, gitHubIssueLinking: false, gitLabIssueLinking: false });

// 3. What shipped, read back from the package: nothing but the allowed folders (no sources, tests, maps, dependencies)
const files = Object.keys(unzipSync(new Uint8Array(readFileSync(out)))).filter((f) => f.startsWith("extension/")).map((f) => f.slice("extension/".length));
// (vsce stores README.md, CHANGELOG.md and LICENSE as readme.md, changelog.md and LICENSE.txt)
const stray = files.filter((f) => !/^(dist\/|media\/|package\.json$|package\.nls\.json$|readme\.md$|changelog\.md$|LICENSE\.txt$)/i.test(f));
if (stray.length > 0) { console.error(`files that should not ship:\n  ${stray.join("\n  ")}`); process.exit(1); }
if (files.some((f) => f.endsWith(".map"))) { console.error("source maps would ship"); process.exit(1); }
const bytes = statSync(out).size;
const budget = 20 * 1024 * 1024;
console.log(`${out.split("/").pop()}: ${(bytes / 1024 / 1024).toFixed(2)} MB, ${files.length} files (budget ${(budget / 1024 / 1024).toFixed(0)} MB)`);
if (bytes > budget) { console.error("the VSIX is over its size budget"); process.exit(1); }
