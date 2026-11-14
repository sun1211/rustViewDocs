// Runs the end-to-end suite: builds the extension, then drives the real VS Code with Playwright (test/e2e/run.mjs).
// Usage: node scripts/run-e2e.mjs [--no-build] [--spec=<name>] [--grep=<text>] [--update-baselines]
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);

// 1. Build first (a run of a stale build proves nothing); --no-build keeps the existing dist/
if (!argv.includes("--no-build")) {
  const built = spawnSync(process.execPath, [join(root, "scripts/build.mjs")], { cwd: root, stdio: "inherit" });
  if (built.status !== 0) process.exit(built.status ?? 1);
}
// 2. The suite itself; the flags it understands are passed on
const result = spawnSync(process.execPath, [join(root, "test/e2e/run.mjs"), ...argv.filter((a) => a !== "--no-build")], { cwd: root, stdio: "inherit" });
process.exit(result.status ?? 1);
