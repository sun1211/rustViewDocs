// Reads what the app carries inside itself: the font pack and, in the end-to-end build only, the fixtures (copied in at build time by
// scripts/copy-resources.mjs). Paths are relative to the resource root, e.g. `fonts/manifest.json`.
//   iOS:     the resources are plain files in the main bundle folder, read with the normal file calls.
//   Android: they are entries of the APK ("assets"), which are not files on disk and have no path; they go through the assets calls.
import { Platform } from "react-native";
import { MainBundlePath, copyFile, copyFileAssets, exists, existsAssets, readFile, readFileAssets } from "@dr.pogodin/react-native-fs";

/** True on Android, where `MainBundlePath` is not defined and resources live in the APK. */
const ANDROID = Platform.OS === "android";

/** The absolute path of a resource on iOS. */
function bundlePath(path: string): string {
  return `${MainBundlePath}/${path}`;
}

/** Reads a text resource (UTF-8). */
export function readBundleText(path: string): Promise<string> {
  // The assets call takes the path as it is inside the APK; the file call takes an absolute path
  return ANDROID ? readFileAssets(path, "utf8") : readFile(bundlePath(path), "utf8");
}

/** Reads a binary resource without turning it into a string. */
export function readBundleBytes(path: string): Promise<ArrayBuffer> {
  return ANDROID ? readFileAssets(path, "ArrayBuffer") : readFile(bundlePath(path), "ArrayBuffer");
}

/** True when the resource exists. */
export function bundleFileExists(path: string): Promise<boolean> {
  return ANDROID ? existsAssets(path) : exists(bundlePath(path));
}

/** Copies a resource to a sandbox path (the folder of `to` must exist). */
export function copyBundleFile(from: string, to: string): Promise<void> {
  return ANDROID ? copyFileAssets(from, to) : copyFile(bundlePath(from), to);
}
