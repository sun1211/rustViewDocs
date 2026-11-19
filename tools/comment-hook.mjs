#!/usr/bin/env node
// Runs tools/check-comments.mjs (convention §7.1) on just the files a commit or an agent edit touched.
// --staged : pre-commit (.githooks/pre-commit) — checks the staged in-scope files.
// --hook   : Claude Code PostToolUse (.claude/settings.json) — checks the one edited file; exit 2 so Claude sees it.
import { readFileSync } from "node:fs";
import { execFileSync, spawnSync } from "node:child_process";
import { URL, fileURLToPath } from "node:url";

// Run from the repository root wherever the hook was started (fileURLToPath keeps Windows drive letters right)
process.chdir(fileURLToPath(new URL("..", import.meta.url)));

// Matches the checker's own roots: package/app src, scripts, e2e and test folders, plus every tool script
const IN_SCOPE = /^((packages|apps)\/[^/]+\/(src|scripts|e2e|test)\/.+\.(tsx?|mjs)|tools\/.+\.(tsx?|mjs))$/;
// Declarations, fixtures and build output are never checked
const isExempt = (file) => file.endsWith(".d.ts") || /\/(fixtures|dist|node_modules)\//.test(file);
const inScope = (file) => IN_SCOPE.test(file) && !isExempt(file);

/** Returns the in-scope files this run should check, or an empty list when there is nothing to do. */
function selectFiles() {
  // 1. Pre-commit: exactly what is about to be committed (added, copied, modified, renamed)
  if (process.argv.includes("--staged")) {
    const staged = execFileSync("git", ["diff", "--cached", "--name-only", "--diff-filter=ACMR"], { encoding: "utf8" });
    return staged.split("\n").filter((f) => f !== "" && inScope(f));
  }
  // 2. Claude Code hook: the PostToolUse event on stdin names the edited file by absolute path
  if (process.argv.includes("--hook")) {
    const event = JSON.parse(readFileSync(0, "utf8") || "{}");
    const abs = event.tool_input?.file_path ?? "";
    const root = process.cwd() + "/";
    // Files outside this repository are not ours to check
    if (!abs.startsWith(root)) return [];
    const rel = abs.slice(root.length);
    return inScope(rel) ? [rel] : [];
  }
  // 3. Anything else is a usage error: fail loudly rather than silently checking nothing
  console.error("usage: node tools/comment-hook.mjs --staged | --hook");
  process.exit(64);
}

const files = selectFiles();
// Nothing in scope (docs, config, files elsewhere) → nothing to check
if (files.length === 0) process.exit(0);

const result = spawnSync(process.execPath, ["tools/check-comments.mjs", ...files], { encoding: "utf8" });
// Clean → stay quiet so commits and edits are not noisy
if (result.status === 0) process.exit(0);

const report = `${result.stdout}${result.stderr}`.trim();
// The hook reports on stderr with exit 2 (Claude Code feeds it back); pre-commit prints and exits 1 to block the commit
if (process.argv.includes("--hook")) {
  console.error(`${report}\nAdd the missing step comments now (convention §7.1).`);
  process.exit(2);
}
console.error(`${report}\nCommit blocked: add step comments (convention §7.1), then stage and commit again.`);
process.exit(1);
