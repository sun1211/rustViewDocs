#!/usr/bin/env node
// Assets (convention §11.7): every font file has a manifest row and an ATTRIBUTION.md row with a matching SHA-256.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const dir = "packages/fonts";
const manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
const attribution = readFileSync(join(dir, "ATTRIBUTION.md"), "utf8");
const allowed = new Set(["OFL-1.1", "Apache-2.0", "MIT", "CC0-1.0"]);
const problems = [];
for (const file of readdirSync(join(dir, "files"))) {
  const rel = `files/${file}`;
  const row = manifest.fonts.find((f) => f.file === rel);
  const sha = createHash("sha256").update(readFileSync(join(dir, rel))).digest("hex");
  // Each file: manifest entry, allowed licence, hash match, attribution row with the same hash
  if (!row) problems.push(`${rel}: no manifest row`);
  else if (!allowed.has(row.licence)) problems.push(`${rel}: licence ${row.licence} not allowed`);
  else if (row.sha256 !== sha) problems.push(`${rel}: manifest hash mismatch`);
  if (!attribution.includes(rel) || !attribution.includes(sha)) problems.push(`${rel}: missing ATTRIBUTION.md row`);
}
for (const p of problems) console.log(p);
console.log(problems.length ? `\n${problems.length} asset problem(s).` : "check:assets OK");
process.exit(problems.length ? 1 : 0);
