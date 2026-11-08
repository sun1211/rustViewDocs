// Everything about files that only the main process may do: show the open dialog, validate dropped or launched paths,
// and hand paths to the engine process. The renderer never supplies a path (it gets tokens, see engine/masked-viewer).
import { extname, isAbsolute } from "node:path";
import { dialog, type BrowserWindow } from "electron";
import { DOCUMENT_KINDS } from "@viewdocs/core/domain";
import { SUPPORTED_FORMATS, extensionsFor } from "@viewdocs/core/formats";

/** Most paths accepted from one drop or launch. */
const MAX_PATHS = 64;

/** Extensions the file dialog offers: the formats the viewer can open (lower case, with the dot). */
const OPEN_EXTENSIONS: ReadonlySet<string> = new Set(extensionsFor(DOCUMENT_KINDS).map((e) => `.${e}`));
/** Every extension core knows, including the ones it refuses (.ppt, .odp…): a launch or drop of those gets the clear message. */
const KNOWN_EXTENSIONS: ReadonlySet<string> = new Set(SUPPORTED_FORMATS.map((f) => `.${f.ext}`));

/** Keeps only absolute paths with a known document extension, bounded in number (hostile input: argv and drops). */
export function filterOpenablePaths(paths: readonly unknown[]): readonly string[] {
  // Relative paths are refused: argv and drops can carry anything
  const out: string[] = [];
  for (const p of paths) {
    // Only strings, absolute, with a known document extension; the engine still checks the content
    if (typeof p !== "string" || !isAbsolute(p)) continue;
    if (!KNOWN_EXTENSIONS.has(extname(p).toLowerCase())) continue;
    out.push(p);
    if (out.length >= MAX_PATHS) break;
  }
  return out;
}

/** Shows the native open dialog over `window`; `undefined` when the user cancelled. */
export async function pickFiles(window: BrowserWindow | undefined, multiple: boolean): Promise<readonly string[] | undefined> {
  // The dialog is a sheet on the window when there is one
  // One filter for all supported types plus one per kind; "All files" is deliberately absent (only documents)
  const extensions = [...OPEN_EXTENSIONS].map((e) => e.slice(1));
  const options = {
    properties: multiple ? (["openFile", "multiSelections"] as const) : (["openFile"] as const),
    filters: [{ name: "Documents", extensions }],
  };
  const result = window ? await dialog.showOpenDialog(window, { ...options, properties: [...options.properties] }) : await dialog.showOpenDialog({ ...options, properties: [...options.properties] });
  if (result.canceled || result.filePaths.length === 0) return undefined;
  return result.filePaths;
}
