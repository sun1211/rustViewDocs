#!/usr/bin/env node
// The shipping bundle must contain none of the end-to-end seam (plan MOB-33, ADR 0028). Bundles the app twice with Metro, once as a
// release build and once as an E2E build, and checks that sentinel strings of the seam appear only in the second. Checking the
// artifact that ships (the bundle), not its inputs, is the lesson of the sibling project.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. Strings that exist only in the seam: the overlay's ids and the command channel's error text
const SENTINELS = ["e2e-toggle", "e2e-result", "hex command is malformed"];
const here = dirname(fileURLToPath(import.meta.url));
const app = resolve(here, "..");
const cli = resolve(app, "../../node_modules/.bin/react-native");
const scratch = mkdtempSync(join(tmpdir(), "viewdocs-verify-"));

/** Bundles for iOS and returns the bundle text; `e2e` sets the build flag the way the E2E build does. */
function bundle(e2e) {
  // The same entry file and Metro config both times; only the build flag differs
  const out = join(scratch, e2e ? "e2e.jsbundle" : "release.jsbundle");
  // argv as an array and no shell (convention §11.3)
  const run = spawnSync(cli, ["bundle", "--platform", "ios", "--dev", "false", "--entry-file", "index.js", "--bundle-output", out, "--reset-cache"], {
    cwd: app, encoding: "utf8", maxBuffer: 64 * 1024 * 1024, env: { ...process.env, VIEWDOCS_E2E: e2e ? "1" : "" },
  });
  if (run.status !== 0) {
    process.stderr.write(run.stderr || run.stdout);
    process.exit(run.status ?? 1);
  }
  return readFileSync(out, "utf8");
}

// 2. The release bundle must be clean, and the E2E bundle must carry the seam (or the check proves nothing)
try {
  const release = bundle(false);
  const e2e = bundle(true);
  const leaked = SENTINELS.filter((s) => release.includes(s));
  const missing = SENTINELS.filter((s) => !e2e.includes(s));
  if (leaked.length > 0) {
    process.stderr.write(`verify-no-e2e: the release bundle contains seam code: ${leaked.join(", ")}\n`);
    process.exit(1);
  }
  if (missing.length > 0) {
    process.stderr.write(`verify-no-e2e: the E2E bundle lacks ${missing.join(", ")}: the check is not testing anything\n`);
    process.exit(1);
  }
  process.stdout.write(`verify-no-e2e OK (release ${(release.length / 1e6).toFixed(1)} MB clean, E2E ${(e2e.length / 1e6).toFixed(1)} MB carries the seam)\n`);
} finally {
  // Always remove the scratch bundles
  rmSync(scratch, { recursive: true, force: true });
}
