#!/usr/bin/env node
// Sets or checks the app version on both platforms, which must stay equal (plan MOB-38).
//   node scripts/set-version.mjs 1.2.0 [build]   sets the version name (and the build number; one more than now when omitted)
//   node scripts/set-version.mjs --check          fails when Android and iOS disagree (run by `pnpm check:mobile`)
// Android: versionName / versionCode in android/app/build.gradle. iOS: MARKETING_VERSION / CURRENT_PROJECT_VERSION in the Xcode project.
// The app itself: APP_VERSION in src/app-version.ts, which the settings sheet's About group shows (React Native has no built-in way to read it).
// Google Play needs a higher versionCode for every upload and App Store Connect a higher build number for every build of a version.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. The two files that hold the version: this script is apps/mobile/scripts
const here = dirname(fileURLToPath(import.meta.url));
const gradleFile = resolve(here, "../android/app/build.gradle");
const projectFile = resolve(here, "../ios/ViewDocs.xcodeproj/project.pbxproj");
const appVersionFile = resolve(here, "../src/app-version.ts");

// 2. Each value is written the same way in every place it appears
const GRADLE_NAME = /^(\s*versionName\s+")([^"]*)(")/m;
const GRADLE_CODE = /^(\s*versionCode\s+)(\d+)/m;
const PROJECT_NAME = /(MARKETING_VERSION = )([^;]+)(;)/g;
const PROJECT_CODE = /(CURRENT_PROJECT_VERSION = )(\d+)(;)/g;
const APP_NAME = /^(export const APP_VERSION = ")([^"]*)(";)/m;

/** Every value a pattern matches (the iOS project has one per build configuration of the app target). */
function valuesOf(text, pattern) {
  return [...text.matchAll(new RegExp(pattern.source, pattern.flags.includes("g") ? pattern.flags : `${pattern.flags}g`))].map((m) => m[2]);
}

/** Reads the version as both platforms hold it. */
function readVersions() {
  // 1. Both files are read fresh each time, so a check always sees what is on disk
  const gradle = readFileSync(gradleFile, "utf8");
  const project = readFileSync(projectFile, "utf8");
  const appVersion = readFileSync(appVersionFile, "utf8");
  // 2. Each value as a list: Android has one of each, iOS one per build configuration of the app target, the app file one name
  return {
    appName: valuesOf(appVersion, APP_NAME),
    androidName: valuesOf(gradle, GRADLE_NAME),
    androidCode: valuesOf(gradle, GRADLE_CODE),
    iosName: valuesOf(project, PROJECT_NAME),
    iosCode: valuesOf(project, PROJECT_CODE),
  };
}

/** Prints the problem and stops. */
function fail(message) {
  process.stderr.write(`set-version: ${message}\n`);
  process.exit(1);
}

const args = process.argv.slice(2);
const current = readVersions();

if (args[0] === "--check") {
  // 3. Check: one value per place, and the same on both platforms
  const all = [...current.androidName, ...current.iosName, ...current.appName];
  const codes = [...current.androidCode, ...current.iosCode];
  if (current.androidName.length !== 1 || current.androidCode.length !== 1) fail("android/app/build.gradle must hold exactly one versionName and one versionCode");
  if (current.iosName.length < 1 || current.iosCode.length < 1) fail("the Xcode project holds no MARKETING_VERSION or CURRENT_PROJECT_VERSION");
  if (current.appName.length !== 1) fail("src/app-version.ts must hold exactly one APP_VERSION");
  if (new Set(all).size !== 1) fail(`the version names differ: Android ${current.androidName}, iOS ${current.iosName}, app ${current.appName}`);
  if (new Set(codes).size !== 1) fail(`the build numbers differ: Android ${current.androidCode}, iOS ${current.iosCode}`);
  process.stdout.write(`check:version OK (${all[0]} build ${codes[0]})\n`);
  process.exit(0);
}

// 4. Set: a version like 1.2 or 1.2.3, and a build number above the current one
const [name, buildArg] = args;
if (!name || !/^\d+\.\d+(\.\d+)?$/.test(name)) fail("usage: set-version.mjs <major.minor[.patch]> [build number] | --check");
const previous = Number(current.androidCode[0]);
const build = buildArg === undefined ? previous + 1 : Number(buildArg);
if (!Number.isInteger(build) || build <= previous) fail(`the build number must be an integer above the current ${previous}`);

// 5. Rewrite the three files, refusing to continue if a pattern no longer matches (the file format changed)
const gradle = readFileSync(gradleFile, "utf8");
const project = readFileSync(projectFile, "utf8");
const appVersion = readFileSync(appVersionFile, "utf8");
if (!APP_NAME.test(appVersion)) fail("APP_VERSION not found in src/app-version.ts");
if (!GRADLE_NAME.test(gradle) || !GRADLE_CODE.test(gradle)) fail("versionName / versionCode not found in android/app/build.gradle");
if (valuesOf(project, PROJECT_NAME).length < 1 || valuesOf(project, PROJECT_CODE).length < 1) fail("MARKETING_VERSION / CURRENT_PROJECT_VERSION not found in the Xcode project");
writeFileSync(gradleFile, gradle.replace(GRADLE_NAME, `$1${name}$3`).replace(GRADLE_CODE, `$1${build}`));
writeFileSync(projectFile, project.replace(PROJECT_NAME, `$1${name}$3`).replace(PROJECT_CODE, `$1${build}$3`));
writeFileSync(appVersionFile, appVersion.replace(APP_NAME, `$1${name}$3`));
process.stdout.write(`version set to ${name} build ${build} (Android, iOS and the app's own constant)\n`);
