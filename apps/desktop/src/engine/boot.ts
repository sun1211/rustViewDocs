// Entry of the engine utility process (architect §6.1). It only loads `host.cjs`, the engine bundle, with the V8 code cache that
// the build made for it (`host.cjs.cache`, desktop-performance O-5): compiling the 2 MB bundle was the largest part of the
// engine's start, and an entry file that small lets the process start running before the bundle is even read.
// The cache is made at build time by this Electron's own V8 and shipped read-only next to the code; it is never written at run
// time, because V8 trusts a cache that passes its version, flags and length checks without re-reading the source. If V8 refuses
// it (another Electron, other flags) or it is missing, the bundle is compiled as usual: same behaviour, only slower.
import { readFileSync } from "node:fs";
import { createRequire, wrap } from "node:module";
import { join } from "node:path";
import { Script } from "node:vm";

/** The engine bundle, next to this file. */
const HOST = join(__dirname, "host.cjs");

/** The cache bytes, or `undefined` when the build did not make one (another platform than the build machine's). */
function readCache(): Buffer | undefined {
  // A missing or unreadable cache only costs the compile time it would have saved
  try {
    return readFileSync(`${HOST}.cache`);
  } catch {
    return undefined;
  }
}

/** Compiles the bundle as a CommonJS module (with the cache when there is one) and runs it. */
function loadHost(): void {
  // 1. The same wrapper Node puts around a CommonJS file, so the bundle sees exports, require, module and its own paths
  const cachedData = readCache();
  const script = new Script(wrap(readFileSync(HOST, "utf8")), { filename: HOST, ...(cachedData ? { cachedData } : {}) });
  // 2. Run it: its top level starts the engine host, exactly as if it had been the entry file
  const module = { exports: {} };
  const run = script.runInThisContext() as (exports: object, require: NodeJS.Require, module: object, filename: string, dirname: string) => void;
  run(module.exports, createRequire(HOST), module, HOST, __dirname);
}

loadHost();
