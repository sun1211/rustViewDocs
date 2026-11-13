// Metro for the monorepo (MOB-07). pnpm uses `node-linker=hoisted`, so packages live in the repo root's node_modules.
const { getDefaultConfig, mergeConfig } = require("@react-native/metro-config");
const path = require("path");

/** The repository root: workspace packages (@viewdocs/*) are symlinked from here. */
const repoRoot = path.resolve(__dirname, "../..");

// End-to-end builds (VIEWDOCS_E2E=1) swap the no-op seam for the one with the command overlay (MOB-33).
// Unset, no test code is reachable from the entry point, so a shipped bundle contains none of it.
const isE2EBuild = process.env.VIEWDOCS_E2E === "1";
const e2eHooks = path.resolve(__dirname, "src/e2e/hooks.e2e.tsx");

/** Resolves imports that Metro's default resolver does not handle in this repository. */
function resolveRequest(context, moduleName, platform) {
  // 1. The E2E seam: `./e2e/hooks` resolves to the E2E implementation only in an E2E build
  if (isE2EBuild && /(^|\/)e2e\/hooks(\.js)?$/.test(moduleName)) {
    return { filePath: e2eHooks, type: "sourceFile" };
  }
  // 2. Our sources import relative modules with an explicit `.js` extension (convention §7) although the files are
  //    `.ts` / `.tsx`; strip it so Metro's `sourceExts` lookup finds the real file
  if (moduleName.startsWith(".") && moduleName.endsWith(".js")) {
    return context.resolveRequest(context, moduleName.slice(0, -".js".length), platform);
  }
  return context.resolveRequest(context, moduleName, platform);
}

/** @type {import('@react-native/metro-config').MetroConfig} */
const config = {
  // Bump this string whenever the resolver changes: it changes the cache key and forces a full re-bundle
  cacheVersion: isE2EBuild ? "viewdocs-v1-e2e" : "viewdocs-v1",
  watchFolders: [repoRoot],
  resolver: {
    nodeModulesPaths: [path.resolve(__dirname, "node_modules"), path.resolve(repoRoot, "node_modules")],
    resolveRequest,
    // Workspace packages declare `exports` maps and are symlinks
    unstable_enablePackageExports: true,
    unstable_enableSymlinks: true,
  },
};

module.exports = mergeConfig(getDefaultConfig(__dirname), config);
