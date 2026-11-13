#!/usr/bin/env node
// Native build step (iOS run-script phase, Android Gradle task): copies the resources the host reads at boot into the app bundle.
//   1. the font pack of @viewdocs/fonts, after checking every file's SHA-256 against manifest.json (plan MOB-12: hashes are
//      checked at build time, so the app does not hash 9 MB of fonts on every start);
//   2. for the end-to-end build only (VIEWDOCS_E2E=1), the generated fixtures. A shipping build removes any stale copy.
// Usage: node scripts/copy-resources.mjs <destination folder inside the app bundle>
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. Where things are: this script is apps/mobile/scripts, the font package is a sibling workspace package
const here = dirname(fileURLToPath(import.meta.url));
const fontsSrc = resolve(here, "../../../packages/fonts");
const fixturesSrc = resolve(here, "../e2e/.fixtures");
const dest = process.argv[2];
if (!dest) {
  process.stderr.write("usage: copy-resources.mjs <destination>\n");
  process.exit(2);
}

// 2. Verify the font pack against its manifest before anything is copied: a tampered or missing file fails the build
const manifest = JSON.parse(readFileSync(join(fontsSrc, "manifest.json"), "utf8"));
for (const font of manifest.fonts) {
  const bytes = readFileSync(join(fontsSrc, font.file));
  const sha = createHash("sha256").update(bytes).digest("hex");
  if (sha !== font.sha256) {
    process.stderr.write(`font ${font.file} does not match manifest.json (sha256)\n`);
    process.exit(1);
  }
}

// 3. Copy the manifest and the files, replacing what an earlier build left
const fontsDest = join(dest, "fonts");
rmSync(fontsDest, { recursive: true, force: true });
mkdirSync(fontsDest, { recursive: true });
cpSync(join(fontsSrc, "manifest.json"), join(fontsDest, "manifest.json"));
cpSync(join(fontsSrc, "files"), join(fontsDest, "files"), { recursive: true });

// 4. Fixtures belong to the end-to-end build only; a shipping build never carries them (scripts/verify-no-e2e.mjs checks this)
const fixturesDest = join(dest, "e2e-fixtures");
rmSync(fixturesDest, { recursive: true, force: true });
if (process.env.VIEWDOCS_E2E === "1") {
  if (!existsSync(fixturesSrc)) {
    process.stderr.write("e2e/.fixtures is missing: run `pnpm --filter @viewdocs/mobile e2e:fixtures` first\n");
    process.exit(1);
  }
  cpSync(fixturesSrc, fixturesDest, { recursive: true });
}
process.stdout.write(`resources copied to ${dest}\n`);
