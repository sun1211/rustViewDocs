// Packages the desktop app with electron-builder (architect §12 "Delivery": DMG, NSIS, AppImage/deb) from the output of build.mjs.
// Each platform and architecture gets its own staging folder holding only what runs: dist/ without source maps and a package.json
// without dependencies (everything is bundled), so no node_modules reach the installer.
// Usage: node scripts/package.mjs [--mac] [--win] [--linux] [--all] [--arch=x64,arm64] [--dir] [--skip-build]
//   no platform flag = this machine's platform; --all = macOS (arm64 and x64), Windows (x64) and Linux (x64);
//   --dir = unpacked app folders only (quick check, no installer); --skip-build = package the dist/ that is already there.
// Signing: macOS and Windows sign when electron-builder finds a certificate (CSC_LINK / the keychain); otherwise the app is unsigned.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";
import { Arch, Platform, build } from "electron-builder";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(import.meta.url);
const desktop = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const electronVersion = require("electron/package.json").version;

/** Installer kinds per platform (architect §12). */
const TARGETS = { mac: ["dmg", "zip"], win: ["nsis"], linux: ["AppImage", "deb"] };
/** Architectures built by --all, per platform. */
const ALL_ARCHS = { mac: ["arm64", "x64"], win: ["x64"], linux: ["x64"] };
/** electron-builder's names for this machine's platform. */
const HOST = { darwin: "mac", win32: "win", linux: "linux" }[process.platform];
/**
 * Extensions the OS may hand to the viewer. Plain text, web pages and CSV keep their own default apps: registering for them would
 * put a viewer in front of editors. They still open through the dialog, a drop or "Open with".
 */
const NOT_ASSOCIATED = new Set(["txt", "md", "html", "htm", "csv", "tsv"]);
/** Project page, required by the deb metadata and shown by package managers. */
const HOMEPAGE = "https://github.com/sun1211/viewdocs";
/** MIME types per extension, for the Linux `.desktop` entry (macOS and Windows register extensions). */
const MIME = {
  docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document", docm: "application/vnd.ms-word.document.macroEnabled.12",
  dotx: "application/vnd.openxmlformats-officedocument.wordprocessingml.template", dotm: "application/vnd.ms-word.template.macroEnabled.12",
  doc: "application/msword", dot: "application/msword", rtf: "application/rtf", odt: "application/vnd.oasis.opendocument.text",
  xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", xlsm: "application/vnd.ms-excel.sheet.macroEnabled.12",
  xltx: "application/vnd.openxmlformats-officedocument.spreadsheetml.template", xlsb: "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
  xls: "application/vnd.ms-excel", ods: "application/vnd.oasis.opendocument.spreadsheet",
  pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  ppsx: "application/vnd.openxmlformats-officedocument.presentationml.slideshow", potx: "application/vnd.openxmlformats-officedocument.presentationml.template",
};
/** File-type names shown by the OS, per document kind. */
const KIND_NAMES = { word: "Document", sheet: "Spreadsheet", slides: "Presentation" };

/** Reads the command line: which platforms, which architectures, installer or folder, build first or not. */
function parseArgs(argv) {
  // Platforms named on the command line, or all of them, or this machine's
  const all = argv.includes("--all");
  const named = Object.keys(TARGETS).filter((p) => all || argv.includes(`--${p}`));
  const platforms = named.length > 0 ? named : [HOST];
  // An explicit --arch applies to every platform; otherwise --all's list or this machine's architecture
  const archArg = argv.find((a) => a.startsWith("--arch="))?.slice("--arch=".length).split(",").filter((a) => a !== "");
  const archsFor = (p) => archArg ?? (all ? ALL_ARCHS[p] : [p === HOST ? process.arch : "x64"]);
  for (const a of archArg ?? []) if (Arch[a] === undefined) throw new Error(`unknown architecture: ${a}`);
  return { jobs: platforms.flatMap((p) => archsFor(p).map((arch) => ({ platform: p, arch }))), dir: argv.includes("--dir"), skipBuild: argv.includes("--skip-build") };
}

/** OS file associations from core's format table (one entry per document kind; refused formats such as .ppt are left out). */
async function fileAssociations() {
  // Core is compiled by build.mjs; its table is the single source of the supported extensions
  const { SUPPORTED_FORMATS } = await import("@viewdocs/core/formats");
  const byKind = new Map();
  for (const f of SUPPORTED_FORMATS) {
    // Formats the viewer refuses, and generic types other apps own, are not registered
    if (!f.openable || NOT_ASSOCIATED.has(f.ext)) continue;
    byKind.set(f.kind, [...(byKind.get(f.kind) ?? []), f.ext]);
  }
  // An extension added to core without a MIME type here is still associated on macOS and Windows
  return [...byKind].map(([kind, ext]) => {
    const mimeType = [...new Set(ext.map((e) => MIME[e]).filter((m) => m !== undefined))].join(";");
    return { ext, name: `${KIND_NAMES[kind]} (${ext.join(", ")})`, role: "Viewer", ...(mimeType ? { mimeType } : {}) };
  });
}

/** Copies what runs into a staging folder for one platform and architecture; returns the folder. */
function stage(platform, arch) {
  // 1. A fresh folder per job: nothing from another target can leak in
  const dir = join(root, "release", ".stage", `${platform}-${arch}`);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  // 2. The V8 code cache was made by this machine's Electron; another platform or architecture would refuse it, so it stays out
  const cacheFits = platform === HOST && arch === process.arch;
  cpSync(join(root, "dist"), join(dir, "dist"), {
    recursive: true,
    filter: (src) => !src.endsWith(".map") && (cacheFits || !src.endsWith(".cjs.cache")),
  });
  // 3. The app's own package.json: no dependencies, so electron-builder installs nothing
  const manifest = { name: "viewdocs", productName: "ViewDocs", version: desktop.version, description: desktop.description, main: desktop.main, author: { name: "ViewDocs" }, homepage: HOMEPAGE };
  writeFileSync(join(dir, "package.json"), `${JSON.stringify(manifest, undefined, 2)}\n`);
  return dir;
}

/** electron-builder configuration for one staged app. */
function configFor(app, associations) {
  // Shared by every platform; the per-platform blocks only pick installers and OS metadata
  return {
    appId: "app.viewdocs.desktop",
    productName: "ViewDocs",
    electronVersion,
    directories: { app, output: join(root, "release", desktop.version), buildResources: join(root, "build") },
    files: ["**/*"],
    asar: true,
    compression: "maximum",
    // The UI is English only (packages/i18n); Chromium's other locale files are dropped
    electronLanguages: ["en", "en-US", "en-GB"],
    npmRebuild: false,
    nodeGypRebuild: false,
    fileAssociations: associations,
    // Hardening (architect §10): the app's code is the asar only, and the binary cannot be driven as a plain Node runtime
    electronFuses: { runAsNode: false, enableNodeOptionsEnvironmentVariable: false, enableNodeCliInspectArguments: false, onlyLoadAppFromAsar: true },
    mac: { category: "public.app-category.productivity", hardenedRuntime: true },
    dmg: { writeUpdateInfo: false },
    win: { signAndEditExecutable: process.platform === "win32" },
    nsis: { oneClick: false, perMachine: false, allowToChangeInstallationDirectory: true, differentialPackage: false },
    linux: { category: "Office", executableName: "viewdocs", maintainer: "ViewDocs", synopsis: "Read-only viewer for Word, Excel and PowerPoint documents" },
    // Apple silicon without Rosetta cannot run the x86_64 makensis and AppImage tools of the default (legacy) toolsets; these
    // newer toolsets ship native ones
    ...(process.platform === "darwin" && process.arch === "arm64" ? { toolsets: { nsis: "1.2.1", appimage: "1.0.3" } } : {}),
    publish: null,
  };
}

/** Builds (unless asked not to), then packages every requested platform and architecture in turn. */
async function main() {
  // 1. One build for every target: the bundles are the same everywhere, only the Electron binary around them differs
  const { jobs, dir, skipBuild } = parseArgs(process.argv.slice(2));
  if (!skipBuild) execFileSync(process.execPath, [join(root, "scripts/build.mjs")], { stdio: "inherit" });
  const associations = await fileAssociations();
  // 2. One electron-builder run per platform and architecture, each from its own staging folder
  const outputs = [];
  for (const { platform, arch } of jobs) {
    process.stdout.write(`\n== ${platform} ${arch}${dir ? " (folder)" : ""}\n`);
    const app = stage(platform, arch);
    const targets = { mac: Platform.MAC, win: Platform.WINDOWS, linux: Platform.LINUX }[platform].createTarget(dir ? ["dir"] : TARGETS[platform], Arch[arch]);
    // The staging folder is the project: electron-builder then looks for node_modules there (none) and not in the workspace
    outputs.push(...await build({ projectDir: app, targets, config: configFor(app, associations), publish: "never" }));
  }
  // 3. Staging folders are scratch; the installers are listed for the caller
  rmSync(join(root, "release", ".stage"), { recursive: true, force: true });
  process.stdout.write(`\nPackaged:\n${outputs.map((o) => `  ${o}`).join("\n")}\n`);
}

await main();
