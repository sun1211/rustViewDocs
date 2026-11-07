// Writes the V8 code cache of the engine bundle (`<host.cjs>.cache`, read by src/engine/boot.ts). Run by build.mjs with this repo's
// Electron binary in Node mode (ELECTRON_RUN_AS_NODE=1): a cache is only accepted by the V8 version and flags that made it.
// The bundle is booted first (fonts, services, settings in a throw-away folder) so the functions that run at every start are
// compiled and land in the cache too; then the process exits. Usage: electron make-code-cache.mjs <dist/engine/host.cjs>
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import Module, { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { setTimeout } from "node:timers";
import { dirname, join } from "node:path";
import { Script } from "node:vm";

/** How long the boot may take before the cache is written without it (ms). */
const BOOT_TIMEOUT_MS = 20000;

/** Compiles and boots the bundle, then writes the cache next to it. */
async function main() {
  // 1. Compile exactly as boot.ts does: the same wrapper around the same bytes (V8 ties the cache to that source)
  const host = process.argv[2];
  if (!host) throw new Error("usage: make-code-cache.mjs <host.cjs>");
  const script = new Script(Module.wrap(readFileSync(host, "utf8")), { filename: host });
  // 2. A stand-in for Electron's parent port: the host reads it at load and posts "ready" when its services are up
  const data = mkdtempSync(join(tmpdir(), "viewdocs-cache-"));
  process.env.VIEWDOCS_DATA_DIR = data;
  const ready = new Promise((resolve) => {
    process.parentPort = { on: () => {}, postMessage: (message) => { if (message?.type === "ready") resolve(true); } };
    setTimeout(() => { resolve(false); }, BOOT_TIMEOUT_MS);
  });
  // 3. Boot, then serialise everything compiled so far
  const module = { exports: {} };
  script.runInThisContext()(module.exports, createRequire(host), module, host, dirname(host));
  const booted = await ready;
  const cache = script.createCachedData();
  writeFileSync(`${host}.cache`, cache);
  rmSync(data, { recursive: true, force: true });
  process.stdout.write(`  ${host}.cache  ${(cache.length / 1024).toFixed(0)}kb${booted ? "" : " (boot timed out: top level only)"}\n`);
}

// The host keeps its event loop alive (it waits for main), so the script ends the process itself
main().then(() => { process.exit(0); }, (error) => { process.stderr.write(`${String(error?.stack ?? error)}\n`); process.exit(1); });
