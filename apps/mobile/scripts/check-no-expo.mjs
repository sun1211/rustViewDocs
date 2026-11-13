#!/usr/bin/env node
// Convention §18: mobile is bare React Native. Fails when an `expo` package, `use_expo_modules!` or an Expo Gradle plugin shows up in
// the app, in ui-native or in the native projects (plan MOB-06).
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// 1. The folders to look at: the app's manifest and native build files, and ui-native's manifest
const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const problems = [];

/** Reports a dependency or setting that names Expo. */
const flag = (where, what) => { problems.push(`${where}: ${what}`); };

// 2. package.json files: any dependency whose name is `expo` or starts with `expo-` or `@expo/`
for (const manifest of ["apps/mobile/package.json", "packages/ui-native/package.json"]) {
  const json = JSON.parse(readFileSync(join(root, manifest), "utf8"));
  for (const group of ["dependencies", "devDependencies", "peerDependencies"]) {
    for (const name of Object.keys(json[group] ?? {})) {
      if (name === "expo" || name.startsWith("expo-") || name.startsWith("@expo/")) flag(manifest, `${group} lists ${name}`);
    }
  }
}

// 3. Native build files (never the generated Pods or build folders)
const nativeFiles = [];
const walk = (dir) => {
  // Generated folders are skipped: they hold third-party Pods and build output, not what we configured
  // Native build files are the ones that could pull Expo in: Podfile, Gradle, the Xcode project and the app delegates
  for (const name of readdirSync(dir)) {
    if (["Pods", "build", "build-e2e", "build-real", ".gradle", ".cxx", "node_modules"].includes(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/(^Podfile$|\.gradle$|\.kts$|\.pbxproj$|AppDelegate\.|MainApplication\.)/.test(name)) nativeFiles.push(path);
  }
};
for (const dir of ["apps/mobile/ios", "apps/mobile/android"]) if (existsSync(join(root, dir))) walk(join(root, dir));
for (const file of nativeFiles) {
  const text = readFileSync(file, "utf8");
  if (/use_expo_modules!|expo-modules-autolinking|ExpoModulesCore|expo-root-project|apply plugin: ["']expo/i.test(text)) flag(file.slice(root.length + 1), "mentions Expo");
}

// 4. Report
if (problems.length > 0) {
  process.stderr.write(`check:mobile: Expo found (convention §18):\n${problems.map((p) => `  ${p}`).join("\n")}\n`);
  process.exit(1);
}
process.stdout.write(`check:mobile OK (no Expo in ${nativeFiles.length} native files and 2 manifests)\n`);
