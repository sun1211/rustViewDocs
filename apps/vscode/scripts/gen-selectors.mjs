// Generates the parts of package.json that must equal core's format table (plan VS2-05): the custom editors' file selectors and the
// `when` clauses that list file extensions (explorer and editor menus). Core's `SUPPORTED_FORMATS` is the one source, so the manifest
// cannot drift from what the viewer opens. Idempotent: run it after the format table changes, and `pnpm test` fails if it was not.
// Usage: node scripts/gen-selectors.mjs [--check]   (--check only reports, and exits 1 when package.json is out of date)
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { DOCUMENT_KINDS } from "@viewdocs/core/domain";
import { SUPPORTED_FORMATS, extensionsFor } from "@viewdocs/core/formats";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const manifestPath = join(root, "package.json");

/** Text-like formats: VS Code's text editor stays their default, so ViewDocs is an option for them (plan D8). */
export const TEXT_EXTENSIONS = ["txt", "md", "html", "htm", "csv", "tsv", "rtf", "vectorcraft", "drawcraft", "figcraft"];

/** Every extension the viewer opens, lower case, in the order of core's table. */
export function openableExtensions() {
  return extensionsFor(DOCUMENT_KINDS);
}

/** The binary formats: openable and not text-like. */
export function binaryExtensions() {
  return openableExtensions().filter((e) => !TEXT_EXTENSIONS.includes(e));
}

/** A `when` clause that matches a file by extension (the explorer passes the extension with its dot: `.docx`). */
export function extensionClause(extensions) {
  // The regex is anchored and case-insensitive; `resourceExtname` includes the dot
  return `resourceExtname =~ /^\\.(${extensions.join("|")})$/i`;
}

/** Applies the generated parts to a parsed manifest and returns it. */
export function applyGenerated(manifest) {
  // 1. Both custom editors: the same webview, binary formats by default and text formats as an option
  const editors = manifest.contributes.customEditors;
  const byType = (viewType) => editors.find((e) => e.viewType === viewType);
  byType("docViewer.document").selector = binaryExtensions().map((e) => ({ filenamePattern: `*.${e}` }));
  byType("docViewer.preview").selector = TEXT_EXTENSIONS.filter((e) => openableExtensions().includes(e)).map((e) => ({ filenamePattern: `*.${e}` }));
  // 2. Menu clauses that list extensions: the explorer entry for every openable file, the preview entry for the text-like ones
  const all = extensionClause(openableExtensions());
  const text = extensionClause(TEXT_EXTENSIONS);
  const bind = (menu, command, clause) => {
    for (const item of manifest.contributes.menus[menu] ?? []) if (item.command === command) item.when = clause;
  };
  bind("explorer/context", "docViewer.openInViewer", all);
  bind("explorer/context", "docViewer.openPreviewToSide", text);
  bind("commandPalette", "docViewer.openPreviewToSide", text);
  return manifest;
}

/** Runs the generator on the file; returns whether it changed. */
function main() {
  // 1. Read, apply, and compare the serialised result with what is on disk
  const before = readFileSync(manifestPath, "utf8");
  const after = `${JSON.stringify(applyGenerated(JSON.parse(before)), undefined, 2)}\n`;
  if (before === after) { console.log("package.json is up to date"); return; }
  // 2. --check reports; otherwise the file is rewritten
  if (process.argv.includes("--check")) { console.log("package.json is out of date: run node scripts/gen-selectors.mjs"); process.exit(1); }
  writeFileSync(manifestPath, after);
  console.log(`package.json updated (${SUPPORTED_FORMATS.filter((f) => f.openable).length} openable formats)`);
}

// Run only when started from the command line (tests import the functions)
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
