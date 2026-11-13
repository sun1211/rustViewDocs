#!/usr/bin/env node
// Coverage contract (convention §15): every feature id in the current plan study has at least one test named "[F-…]".
// Exemptions (features marked "out" with an owner decision) are listed in tools/trace-exemptions.json.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

// Feature ids declared in the plans (first column of the feature tables), from every plan file
const plan = readdirSync("docs/plan").filter((n) => n.endsWith(".md")).map((n) => readFileSync(join("docs/plan", n), "utf8")).join("\n");
const ids = [...new Set([...plan.matchAll(/^\| (F-[A-Z]+-\d+) \|/gm)].map((m) => m[1]))];
const exempt = new Set(JSON.parse(readFileSync("tools/trace-exemptions.json", "utf8")).exempt.map((e) => e.id));

// Collect test sources from every package's test folder
const tests = [];
const walk = (d) => { for (const n of readdirSync(d)) { const p = join(d, n); if (statSync(p).isDirectory()) walk(p); else if (/\.test\.tsx?$/.test(n) || /^run\.mjs$/.test(n) || /\.spec\.mjs$/.test(n) || /\.e2e\.ts$/.test(n)) tests.push(readFileSync(p, "utf8")); } };
for (const pkg of readdirSync("packages")) { try { walk(join("packages", pkg, "test")); } catch { /* package without tests */ } }
// App tests: unit tests next to the app and the end-to-end suite (its test names carry the ids too)
for (const app of readdirSync("apps")) for (const sub of ["test", "e2e"]) { try { walk(join("apps", app, sub)); } catch { /* app without that folder */ } }
const all = tests.join("\n");

// An id is covered when it appears in brackets in a test or suite name
const missing = ids.filter((id) => !exempt.has(id) && !all.includes(`[${id}]`));
for (const id of missing) console.log(`untested feature: ${id}`);
console.log(missing.length ? `\n${missing.length} feature id(s) without a test (convention §15).` : `check:trace OK (${ids.length} ids, ${exempt.size} exempt)`);
process.exit(missing.length ? 1 : 0);
