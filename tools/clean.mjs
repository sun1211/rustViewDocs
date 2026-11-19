#!/usr/bin/env node
// Removes everything the repo GENERATES (package and app builds, tsc incremental state, installers, Android and iOS build
// output, Gradle caches, Detox/E2E run output) so the next build starts from scratch and the disk space comes back.
//
//   pnpm clean             remove generated build output
//   pnpm clean --dry-run   only list what would be removed, with sizes (deletes nothing)
//   pnpm clean --deps      also remove every node_modules and the downloaded VS Code test host (run `pnpm install` afterwards)
//
// Safety, because this deletes files:
//   - only paths on the allowlists below are ever considered (never a blanket `git clean -X`, which would also wipe
//     local.properties, .xcode.env.local and Xcode's per-user state);
//   - each path must be inside the repo AND git-ignored at the moment of deletion, and git must track nothing under it,
//     so a typo in a list can never remove committed files (the Podfile, debug.keystore, ...);
//   - symlinks are removed as links, never followed;
//   - an unknown flag aborts instead of running (so `--dryrun` cannot turn into a real clean).
// Node built-ins only, so it still works after `--deps` has removed node_modules.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

// Step 1: parse flags. A bare `--` (added by some pnpm versions) is ignored; anything unknown aborts.
const USAGE = "usage: pnpm clean [--dry-run] [--deps]";
const flags = process.argv.slice(2).filter((flag) => flag !== "--");
const unknownFlags = flags.filter((flag) => !["--dry-run", "--deps", "--help"].includes(flag));
if (unknownFlags.length > 0) {
  console.error(`error: unknown option ${unknownFlags.join(", ")}\n${USAGE}`);
  process.exit(1);
}
if (flags.includes("--help")) {
  console.log(USAGE);
  process.exit(0);
}
const dryRun = flags.includes("--dry-run");
const withDeps = flags.includes("--deps");

// Step 2: the repo root is the parent of this tools/ folder, whatever directory pnpm was started from.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

// Step 3: the allowlists, all relative to the root and all covered by a .gitignore.
// Outputs any workspace package or app can have. `dist` and `.tsbuild`/`*.tsbuildinfo` MUST go together: tsc -b
// reads the .tsbuildinfo to decide what is up to date, so deleting only `dist` would make it skip the rebuild.
const WORKSPACE_OUTPUTS = ["dist", "coverage", ".turbo", ".tsbuild"];
// File-name patterns matched directly inside a workspace folder: tsc incremental state and VS Code packages.
const WORKSPACE_FILE_SUFFIXES = [".tsbuildinfo", ".vsix"];
// Outputs only one app has, keyed by workspace folder.
const APP_OUTPUTS = {
  // Electron installers (`pnpm dist`) and the E2E screenshots.
  "apps/desktop": ["release", "e2e/screenshots"],
  // The E2E screenshots and run folders of the VS Code extension.
  "apps/vscode": ["test/e2e/screenshots", "test/e2e/.runs"],
  // Android (Gradle, CMake, Kotlin caches; app/build holds the release .aab), CocoaPods and Detox run output.
  "apps/mobile": [
    "android/build",
    "android/.gradle",
    "android/.cxx",
    "android/.kotlin",
    "android/app/build",
    "android/app/.cxx",
    "ios/Pods",
    "e2e/.artifacts",
    "e2e/.fixtures",
  ],
};
// Opt-in with --deps: re-downloading VS Code (integration tests) is slow, like a re-install.
const DEPS_OUTPUTS = { "apps/vscode": [".vscode-test"] };
// Folder-name prefixes matched inside one folder: Xcode build dirs (build, build-e2e, build-real) and the
// files Metro leaves behind when it checks that the file watcher works.
const PREFIX_OUTPUTS = [
  { dir: "apps/mobile/ios", prefix: "build" },
  { dir: "apps/mobile", prefix: ".metro-health-check" },
];
// The signed bundle `pnpm android:release` produces; cleaning deletes it, so the run says so first.
const RELEASE_BUNDLE = "apps/mobile/android/app/build/outputs/bundle/release/app-release.aab";

// Step 4: find the workspace folders (apps/* and packages/* that have a package.json).
const workspaces = ["apps", "packages"].flatMap((group) => {
  const groupDir = path.join(root, group);
  // A repo without that group (or a partial checkout) simply has no workspaces there.
  if (!fs.existsSync(groupDir)) {
    return [];
  }
  // Every entry of the group becomes `group/name`; only folders that are real workspaces (have a package.json) stay.
  return fs
    .readdirSync(groupDir)
    .map((name) => `${group}/${name}`)
    .filter((rel) => fs.existsSync(path.join(root, rel, "package.json")));
});

// Step 5: does this path exist? lstat, so a dangling symlink still counts.
function exists(absPath) {
  try {
    fs.lstatSync(absPath);
    return true;
  } catch {
    // ENOENT (or no permission to look): nothing we could delete anyway.
    return false;
  }
}

// Step 6: the names directly inside a folder that satisfy a test, as paths relative to the root.
function namesIn(dirRel, test) {
  const dirAbs = path.join(root, dirRel);
  // A missing folder has no matches.
  if (!fs.existsSync(dirAbs)) {
    return [];
  }
  // Keep the entries the caller's test accepts and report them relative to the root, like every other candidate.
  return fs
    .readdirSync(dirAbs)
    .filter(test)
    .map((name) => `${dirRel}/${name}`);
}

// Step 7: expand the allowlists into concrete candidate paths.
const candidates = [".turbo", "coverage", "dist"];
for (const workspace of workspaces) {
  candidates.push(...WORKSPACE_OUTPUTS.map((output) => `${workspace}/${output}`));
  candidates.push(...namesIn(workspace, (name) => WORKSPACE_FILE_SUFFIXES.some((suffix) => name.endsWith(suffix))));
  candidates.push(...(APP_OUTPUTS[workspace] ?? []).map((output) => `${workspace}/${output}`));
}
for (const { dir, prefix } of PREFIX_OUTPUTS) {
  candidates.push(...namesIn(dir, (name) => name.startsWith(prefix)));
}
// Dependencies are opt-in: re-installing is slow and (pnpm clones from its store) frees little real disk.
if (withDeps) {
  candidates.push("node_modules", ...workspaces.map((workspace) => `${workspace}/node_modules`));
  for (const [workspace, outputs] of Object.entries(DEPS_OUTPUTS)) {
    candidates.push(...outputs.map((output) => `${workspace}/${output}`));
  }
}

// Step 8: keep only paths that exist, sit inside the repo, and are git-ignored right now.
const targets = [];
for (const rel of [...new Set(candidates)]) {
  const abs = path.resolve(root, rel);
  if (!exists(abs)) {
    continue;
  }
  // 8a: guard against anything resolving outside the repo.
  if (!abs.startsWith(root + path.sep)) {
    console.warn(`skipped   ${rel} (outside the repo)`);
    continue;
  }
  // 8b: `git check-ignore -q` exits 0 = ignored, 1 = not ignored, other = could not tell. Delete only on 0.
  const verdict = spawnSync("git", ["check-ignore", "-q", "--", rel], { cwd: root });
  if (verdict.status !== 0) {
    console.warn(`skipped   ${rel} (${verdict.status === 1 ? "not git-ignored" : "cannot verify with git"})`);
    continue;
  }
  // 8c: `check-ignore` says nothing about a force-added file inside an ignored folder, so also require that
  // git tracks nothing under the path (`ls-files` prints the tracked files, so any output means "keep").
  const tracked = spawnSync("git", ["ls-files", "-z", "--", rel], { cwd: root, encoding: "utf8" });
  if (tracked.status !== 0 || (tracked.stdout ?? "").length > 0) {
    console.warn(`skipped   ${rel} (contains files tracked by git)`);
    continue;
  }
  targets.push({ rel, abs });
}

// Step 9: sizes via `du -sk` (kilobytes); a failure just means "unknown size".
function sizeKb(absPath) {
  const result = spawnSync("du", ["-sk", absPath], { encoding: "utf8" });
  const kb = Number.parseInt(result.stdout ?? "", 10);
  return Number.isNaN(kb) ? 0 : kb;
}
function human(kb) {
  // 1024 KB per MB and 1024 MB per GB; whole MB is precise enough for a clean-up report.
  if (kb >= 1024 * 1024) {
    return `${(kb / 1024 / 1024).toFixed(1)} GB`;
  }
  if (kb >= 1024) {
    return `${Math.round(kb / 1024)} MB`;
  }
  // Under 1 MB the raw kilobytes are the clearer number.
  return `${kb} KB`;
}
// Free space on the volume holding the repo, in KB (`df -k` column 4 is "Available").
function freeKb() {
  const result = spawnSync("df", ["-k", root], { encoding: "utf8" });
  // Line 0 is the header, line 1 the volume; split it on whitespace and take the 4th field.
  const dataLine = (result.stdout ?? "").trim().split("\n")[1] ?? "";
  const kb = Number(dataLine.trim().split(/\s+/)[3]);
  // An unparsable answer (df missing, odd locale) reads as "unknown", never as a wrong number.
  return Number.isNaN(kb) ? 0 : kb;
}

if (targets.length === 0) {
  console.log("Nothing to clean.");
  process.exit(0);
}

// Step 10: refuse to clean while a build is running, because deleting its output (and stopping its Gradle
// daemon below) would break it half way. Idle Gradle daemons are normal and fine: this only matches live
// build CLIENT processes, anchored to the START of the command line so a command that merely mentions
// these tools (an editor, a shell one-liner) never matches. A dry run only reads, so it skips this check.
const BUILD_PROCESSES = [
  { label: "Gradle build", pattern: /^\S*\/java\s.*-Dorg\.gradle\.appname=gradlew/ },
  { label: "xcodebuild", pattern: /^\S*\/xcodebuild(?:\s|$)/ },
  { label: "pod install", pattern: /^\S*ruby\S*\s+\S*\/pod\s+(?:install|update)\b/ },
];
if (!dryRun) {
  const commandLines = (spawnSync("ps", ["-axo", "command="], { encoding: "utf8" }).stdout ?? "").split("\n");
  const active = BUILD_PROCESSES.filter(({ pattern }) => commandLines.some((line) => pattern.test(line.trim())));
  if (active.length > 0) {
    console.error(`error: a build is running (${active.map(({ label }) => label).join(", ")}); cleaning now would break it.`);
    console.error("Wait for it to finish (or stop it), then run `pnpm clean` again. Nothing was deleted.");
    process.exit(1);
  }
}

// Step 11: a Gradle daemon still writing into android/**/build makes the delete fail with
// "Directory not empty", so stop the daemons first (best effort; a clean implies nothing is building).
const mobileAndroid = path.join(root, "apps/mobile/android");
const gradlew = path.join(mobileAndroid, "gradlew");
if (!dryRun && targets.some(({ rel }) => rel.includes("/android/")) && exists(gradlew)) {
  console.log("Stopping Gradle daemons...");
  spawnSync(gradlew, ["--stop"], { cwd: mobileAndroid, stdio: "ignore", timeout: 60_000 });
}

// Step 12: the release bundle is the one generated file that costs a signed rebuild, so name it before it goes.
const bundleAbs = path.join(root, RELEASE_BUNDLE);
if (exists(bundleAbs) && targets.some(({ rel }) => RELEASE_BUNDLE.startsWith(`${rel}/`))) {
  console.log(`note: this ${dryRun ? "would remove" : "removes"} the release bundle ${RELEASE_BUNDLE} (${human(sizeKb(bundleAbs))}); copy it first to keep it.\n`);
}

// Step 13: remove (or, with --dry-run, just list) each target and total the freed space.
const freeBefore = freeKb();
let totalKb = 0;
const failed = [];
const removed = [];
for (const { rel, abs } of targets) {
  const kb = sizeKb(abs);
  totalKb += kb;
  if (dryRun) {
    console.log(`would remove  ${human(kb).padStart(8)}  ${rel}`);
    continue;
  }
  try {
    // maxRetries rides out ENOTEMPTY races with Finder re-creating .DS_Store files mid-delete.
    fs.rmSync(abs, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
    removed.push(rel);
    console.log(`removed       ${human(kb).padStart(8)}  ${rel}`);
  } catch (error) {
    failed.push(rel);
    console.error(`FAILED        ${rel}: ${error.message}`);
  }
}

// Step 14: summarise, then say what to run to get back to a buildable state.
if (dryRun) {
  console.log(`\nDry run: ${targets.length} paths, ${human(totalKb)} would be removed. Nothing was deleted.`);
  process.exit(0);
}
const freeAfter = freeKb();
console.log(`\nRemoved ${removed.length} paths (~${human(totalKb)}). Free on this volume: ${human(freeBefore)} -> ${human(freeAfter)}.`);
const next = [];
if (removed.some((rel) => rel.endsWith("node_modules"))) {
  next.push("pnpm install                                # restores node_modules");
}
// The packages' dist/ feeds vitest, Metro and the apps, and `tsc -b` (typecheck) is what rebuilds it.
if (removed.some((rel) => rel.endsWith("/dist") || rel.endsWith("/.tsbuild") || rel === "dist")) {
  next.push("pnpm typecheck                              # rebuilds the packages' dist/ (tests and Metro read it)");
}
if (removed.includes("apps/vscode/dist")) {
  next.push("pnpm vscode:build                           # rebuilds the VS Code extension");
}
if (removed.includes("apps/desktop/dist")) {
  next.push("pnpm --filter @viewdocs/desktop build       # rebuilds the desktop app (`pnpm desktop` builds and starts it)");
}
if (removed.includes("apps/mobile/ios/Pods")) {
  next.push("cd apps/mobile/ios && pod install           # reinstalls CocoaPods (downloads the React Native dependencies again)");
}
if (removed.includes("apps/mobile/android/app/build")) {
  next.push("pnpm android:release                        # rebuilds the signed .aab for Google Play");
}
if (next.length > 0) {
  console.log(`\nTo build again:\n  ${next.join("\n  ")}`);
}
if (failed.length > 0) {
  console.error(`\n${failed.length} path(s) could not be removed (see FAILED above); close whatever is using them and retry.`);
  process.exit(1);
}
