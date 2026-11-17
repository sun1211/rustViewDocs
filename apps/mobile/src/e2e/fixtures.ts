// The fixtures of the end-to-end build live in the app bundle (`e2e-fixtures/`, copied by scripts/copy-resources.mjs, E2E build only).
// A command names one by key or by file name; it is copied into the sandbox so the host opens it exactly like a picked file.
import { exists, mkdir, unlink } from "@dr.pogodin/react-native-fs";
import { bundleFileExists, copyBundleFile, readBundleText } from "../adapters/bundle-assets.js";
import { IMPORT_DIR } from "../adapters/native-host-io.js";

/** Folder of the fixtures inside the app (relative to the resource root: a bundle folder on iOS, APK assets on Android). */
const BUNDLE_FIXTURES = "e2e-fixtures";

/** Where E2E copies of fixtures go, apart from real imports so `reset` can wipe them. */
const COPY_DIR = `${IMPORT_DIR}/e2e`;

/** A counter that keeps copies of the same fixture in different folders. */
let copySeq = 0;

/** The manifest: fixture key → file name. */
async function readManifest(): Promise<Readonly<Record<string, string>>> {
  return JSON.parse(await readBundleText(`${BUNDLE_FIXTURES}/manifest.json`)) as Record<string, string>;
}

/** Copies the named fixtures (keys or file names) into the sandbox and returns the copies' paths. */
export async function copyFixtures(names: readonly string[]): Promise<readonly string[]> {
  // 1. Resolve each name through the manifest; an unknown key is taken as a file name
  const manifest = await readManifest();
  const out: string[] = [];
  for (const name of names) {
    const fileName = manifest[name] ?? name;
    const from = `${BUNDLE_FIXTURES}/${fileName}`;
    if (!(await bundleFileExists(from))) throw new Error(`no such fixture: ${name}`);
    // 2. A folder per copy, so two opens of the same name are two files
    copySeq += 1;
    const dir = `${COPY_DIR}/${copySeq}`;
    await mkdir(dir);
    const to = `${dir}/${fileName}`;
    await copyBundleFile(from, to);
    out.push(to);
  }
  return out;
}

/** Deletes every imported file and the app's data folder. */
export async function wipeSandbox(dataDir: string): Promise<void> {
  // Imports (caches) and settings (documents) are separate folders; either may not exist yet
  for (const dir of [IMPORT_DIR, dataDir]) {
    if (await exists(dir)) await unlink(dir);
  }
}
