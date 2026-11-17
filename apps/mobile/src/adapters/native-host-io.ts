// The UI runtime's implementation of `HostIo` (plan MOB-12): the app sandbox through the file-system module, the system picker,
// the clipboard and the browser. Documents are only ever read: picked files are copied into the cache first and the host reads that copy.
import { Linking } from "react-native";
import Clipboard from "@react-native-clipboard/clipboard";
import { errorCodes, isErrorWithCode, keepLocalCopy, pick, types } from "@react-native-documents/picker";
import { CachesDirectoryPath, DocumentDirectoryPath, exists, mkdir, moveFile, readFile, stat, unlink, writeFile } from "@dr.pogodin/react-native-fs";
import { NotFoundError } from "@viewdocs/core/errors";
import type { FontFile } from "@viewdocs/core";
import type { FileStat, HostIo } from "../engine/host-io.js";
import { readBundleBytes, readBundleText } from "./bundle-assets.js";

/** Folder of the app's own data inside the documents directory (settings). */
const DATA_DIR = `${DocumentDirectoryPath}/viewdocs`;
/** The settings file and its temporary sibling. */
const SETTINGS_FILE = `${DATA_DIR}/settings.json`;
const SETTINGS_TMP = `${DATA_DIR}/settings.json.tmp`;
/** Where picked and opened-in files are copied: the cache, so the system may reclaim the space (a recent whose copy is gone shows "file not found"). */
export const IMPORT_DIR = `${CachesDirectoryPath}/imports`;
/** The font pack copied into the app at build time (scripts/copy-resources.mjs), relative to the resource root (see bundle-assets.ts). */
const FONTS_DIR = "fonts";

/** One manifest row of @viewdocs/fonts. */
interface ManifestFont { readonly file: string; readonly family: string; readonly style: FontFile["style"] }

/** Turns a `file://` URI (percent-encoded) into a sandbox path. */
export function pathFromUri(uri: string): string {
  // The native modules return file URLs; the file-system module wants plain paths
  const stripped = uri.startsWith("file://") ? uri.slice("file://".length) : uri;
  return decodeURIComponent(stripped);
}

/** The base name of a path. */
function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** True for a plain object (JSON `null` and arrays of values are not settings maps). */
function isRecord(value: unknown): value is Record<string, unknown> {
  // `Boolean(value)` rules out JSON null without writing the literal (convention §7)
  return typeof value === "object" && Boolean(value);
}

/** Reads the settings file; a half-finished replace (target gone, temporary file left) is recovered from the temporary file. */
async function readSettingsText(): Promise<string | undefined> {
  // 1. The normal case
  if (await exists(SETTINGS_FILE)) return readFile(SETTINGS_FILE, "utf8");
  // 2. A crash between "remove the old file" and "rename the new one" leaves only the temporary file
  if (await exists(SETTINGS_TMP)) return readFile(SETTINGS_TMP, "utf8");
  return undefined;
}

/** Creates the device capabilities for the host. */
export function createNativeHostIo(): HostIo {
  return {
    async loadSettings(): Promise<Readonly<Record<string, string>>> {
      // A missing or damaged file starts empty: start-up must never be blocked by settings
      try {
        const text = await readSettingsText();
        if (text === undefined) return {};
        const parsed: unknown = JSON.parse(text);
        const out: Record<string, string> = {};
        if (isRecord(parsed)) {
          // Only string values are kept: settings are a map of JSON texts
          for (const [k, v] of Object.entries(parsed)) if (typeof v === "string") out[k] = v;
        }
        return out;
      } catch {
        return {};
      }
    },

    async saveSettings(entries): Promise<void> {
      // Write the temporary file first, then replace the target (the file-system module cannot rename over an existing file)
      await mkdir(DATA_DIR);
      await writeFile(SETTINGS_TMP, JSON.stringify(entries), "utf8");
      if (await exists(SETTINGS_FILE)) await unlink(SETTINGS_FILE);
      await moveFile(SETTINGS_TMP, SETTINGS_FILE);
    },

    async stat(path): Promise<FileStat> {
      // Only regular files are documents; a missing path is "not found" without the path in the message
      try {
        const s = await stat(path);
        if (!s.isFile()) throw new NotFoundError("file");
        return { name: baseName(path), size: s.size };
      } catch (e) {
        // A typed error passes through; anything native (no such file, no access) becomes "not found" without the path
        if (e instanceof NotFoundError) throw e;
        throw new NotFoundError("file");
      }
    },

    async read(path): Promise<Uint8Array> {
      // The module hands back an ArrayBuffer: the bytes are not copied through a string
      return new Uint8Array(await readFile(path, "ArrayBuffer"));
    },

    pick: pickIntoCache,

    async copyText(text): Promise<void> {
      Clipboard.setString(text);
    },

    async openUrl(url): Promise<void> {
      // The URL already passed the link policy in core; the system decides which app opens it
      await Linking.openURL(url);
    },

    async loadFonts(): Promise<readonly FontFile[]> {
      // The manifest lists every file; their hashes were checked when the app was built
      // (the bundle reader hides where the resources live: a folder on iOS, APK assets on Android)
      const manifest = JSON.parse(await readBundleText(`${FONTS_DIR}/manifest.json`)) as { fonts: readonly ManifestFont[] };
      const out: FontFile[] = [];
      for (const f of manifest.fonts) {
        out.push({ id: `pack:${f.file}`, family: f.family, style: f.style, bytes: new Uint8Array(await readBundleBytes(`${FONTS_DIR}/${f.file}`)) });
      }
      return out;
    },
  };
}

/** Shows the system document picker and copies what the user chose into the cache; `undefined` when cancelled. */
async function pickIntoCache(multiple: boolean): Promise<readonly string[] | undefined> {
  // 1. The picker is system UI: it runs in another process and returns URLs the app may read for a short time
  let picked;
  try {
    picked = await pick({ type: [types.allFiles], allowMultiSelection: multiple });
  } catch (e) {
    // Cancelling is a normal outcome, not an error
    if (isErrorWithCode(e) && e.code === errorCodes.OPERATION_CANCELED) return undefined;
    throw e;
  }
  const files = picked.filter((p) => typeof p.name === "string");
  const first = files[0];
  if (!first) return undefined;
  // 2. Copy each file into the cache so the host reads a stable sandbox file, not a security-scoped URL
  const copies = await keepLocalCopy({
    files: [
      { uri: first.uri, fileName: first.name ?? "document" },
      ...files.slice(1).map((p) => ({ uri: p.uri, fileName: p.name ?? "document" })),
    ],
    destination: "cachesDirectory",
  });
  const paths: string[] = [];
  for (const c of copies) if (c.status === "success") paths.push(pathFromUri(c.localUri));
  return paths.length > 0 ? paths : undefined;
}
