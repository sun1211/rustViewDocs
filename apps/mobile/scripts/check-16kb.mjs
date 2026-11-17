#!/usr/bin/env node
// Checks that every 64-bit native library in an APK or AAB can run on a device with 16 KB memory pages (plan MOB-38). Google Play
// requires this for apps that target Android 15 or later: each LOAD segment of an ELF library must be aligned to at least 16384 bytes.
// 32-bit libraries are exempt. Usage: node scripts/check-16kb.mjs <file.apk|file.aab>
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// 1. The 16 KB rule, and the ABIs it applies to
const REQUIRED_ALIGN = 16384;
const ABIS_64 = ["arm64-v8a", "x86_64"];

/** Every file below a folder. */
function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    // A folder is searched in turn, anything else is a file of the result
    return statSync(path).isDirectory() ? walk(path) : [path];
  });
}

/** The alignment of every LOAD segment of a 64-bit little-endian ELF file (what Android native libraries are). */
function loadAlignments(file) {
  // Header fields: class at byte 4 (2 = 64-bit), program header table offset at 0x20, entry size at 0x36, count at 0x38
  const bytes = readFileSync(file);
  if (bytes.toString("latin1", 1, 4) !== "ELF" || bytes[4] !== 2) throw new Error(`${file} is not a 64-bit ELF file`);
  const tableOffset = Number(bytes.readBigUInt64LE(0x20));
  const entrySize = bytes.readUInt16LE(0x36);
  const count = bytes.readUInt16LE(0x38);
  const out = [];
  // Each program header: type at 0 (1 = LOAD), alignment at 48
  for (let i = 0; i < count; i += 1) {
    const at = tableOffset + i * entrySize;
    if (bytes.readUInt32LE(at) === 1) out.push(Number(bytes.readBigUInt64LE(at + 48)));
  }
  return out;
}

const target = process.argv[2];
if (!target) {
  process.stderr.write("usage: check-16kb.mjs <file.apk|file.aab>\n");
  process.exit(2);
}

// 2. Unpack only the native libraries (an APK keeps them under lib/, an AAB under <module>/lib/)
const work = mkdtempSync(join(tmpdir(), "viewdocs-16kb-"));
try {
  execFileSync("unzip", ["-qq", "-o", target, "*/lib/*", "lib/*", "-d", work], { stdio: ["ignore", "ignore", "ignore"] });
} catch {
  // unzip exits non-zero when one of the two patterns matches nothing (an APK has no <module>/lib); the files that matched are there
}

// 3. Check each 64-bit library
const problems = [];
let checked = 0;
for (const file of walk(work).filter((f) => f.endsWith(".so"))) {
  if (!ABIS_64.some((abi) => file.includes(`/lib/${abi}/`))) continue;
  checked += 1;
  const aligns = loadAlignments(file);
  const bad = aligns.filter((a) => a < REQUIRED_ALIGN);
  if (bad.length > 0) problems.push(`${file.slice(work.length + 1)}: LOAD alignment ${bad.join(", ")} (needs ${REQUIRED_ALIGN})`);
}
rmSync(work, { recursive: true, force: true });

// 4. Report: nothing found is a failure too (a wrong path must not look like a pass)
if (checked === 0) {
  process.stderr.write(`check-16kb: no 64-bit native library found in ${target}\n`);
  process.exit(1);
}
for (const p of problems) process.stdout.write(`${p}\n`);
process.stdout.write(problems.length > 0 ? `\n${problems.length} of ${checked} libraries are not 16 KB aligned.\n` : `check-16kb OK (${checked} 64-bit libraries, all 16 KB aligned)\n`);
process.exit(problems.length > 0 ? 1 : 0);
