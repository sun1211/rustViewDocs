// Package and layer boundaries (convention §5.1 and §6), checked in CI by `pnpm check:boundaries`.
/** @type {import('dependency-cruiser').IConfiguration} */
module.exports = {
  forbidden: [
    // §6: core depends on no other workspace package
    { name: "core-is-standalone", severity: "error", from: { path: "^packages/core/src" }, to: { path: "^packages/(?!core/)" } },
    // §5.1: core never imports Node built-ins (the platform is passed in as data)
    { name: "core-no-node", severity: "error", from: { path: "^packages/core/src" }, to: { dependencyTypes: ["core"] } },
    // §5.1 layer order: domain imports nothing above it
    { name: "domain-is-bottom", severity: "error", from: { path: "^packages/core/src/domain" }, to: { path: "^packages/core/src/(formats|features|services|stores|wiring)" } },
    { name: "formats-below-features", severity: "error", from: { path: "^packages/core/src/formats" }, to: { path: "^packages/core/src/(features|services|stores|wiring)" } },
    { name: "features-are-pure", severity: "error", from: { path: "^packages/core/src/features" }, to: { path: "^packages/core/src/(services|stores|wiring)" } },
    { name: "services-below-stores", severity: "error", from: { path: "^packages/core/src/services" }, to: { path: "^packages/core/src/(stores|wiring)" } },
    // §5.1: testing helpers are imported only from tests
    { name: "testing-only-in-tests", severity: "error", from: { path: "^packages/[^/]+/src", pathNot: "^packages/core/src/testing" }, to: { path: "^packages/core/src/testing" } },
    // §6: the engine and the node adapters depend on core only
    { name: "adapters-only-core", severity: "error", from: { path: "^packages/(engine-[^/]+|node)/src" }, to: { path: "^packages/(?!core/|engine-ts/|node/)" } },
    { name: "node-not-engine", severity: "error", from: { path: "^packages/node/src" }, to: { path: "^packages/engine-" } },
    // §6: data packages are standalone
    { name: "data-packages-standalone", severity: "error", from: { path: "^packages/(fonts|tokens|i18n)/" }, to: { path: "^packages/(?!fonts/|tokens/|i18n/)" } },
    // ADR 0018: only the engine reads Office packages (fflate is its ZIP/deflate library)
    { name: "fflate-only-in-engine", severity: "error", from: { path: "^packages/(?!engine-ts/)[^/]+/src" }, to: { path: "node_modules/fflate" } },
    // ADR 0024: fzstd (zstd chunks of a Figma file) is likewise the engine's alone
    { name: "fzstd-only-in-engine", severity: "error", from: { path: "^packages/(?!engine-ts/)[^/]+/src" }, to: { path: "node_modules/fzstd" } },
    // ADR 0018: engine foundation folders never import the document-kind folders
    { name: "engine-foundation-below-kinds", severity: "error", from: { path: "^packages/engine-ts/src/(package|crypto|image|raster|fonts|scene)/" }, to: { path: "^packages/engine-ts/src/(word|slides|sheet|pdf|vector|design|chart|formats)/" } },
    // ADR 0018: the engine is imported only by tools, tests and app composition roots, never by another package
    { name: "engine-not-imported-by-packages", severity: "error", from: { path: "^packages/(?!engine-ts/)[^/]+/src" }, to: { path: "^packages/engine-ts/" } },
    // §6: protocol depends on core only; react on core and protocol; ui-dom on react, protocol, core, tokens, i18n
    { name: "protocol-only-core", severity: "error", from: { path: "^packages/protocol/src" }, to: { path: "^packages/(?!core/|protocol/)" } },
    { name: "react-below-ui", severity: "error", from: { path: "^packages/react/src" }, to: { path: "^packages/(?!core/|protocol/|react/)" } },
    { name: "ui-dom-allowed-deps", severity: "error", from: { path: "^packages/ui-dom/src" }, to: { path: "^packages/(?!core/|protocol/|react/|ui-dom/|tokens/|i18n/)" } },
    // §6: ui-native depends on react, core, tokens, i18n (no protocol, no engine); ui-dom and ui-native never import each other
    { name: "ui-native-allowed-deps", severity: "error", from: { path: "^packages/ui-native/src" }, to: { path: "^packages/(?!core/|react/|ui-native/|tokens/|i18n/)" } },
    { name: "ui-dom-not-native", severity: "error", from: { path: "^packages/ui-dom/src" }, to: { path: "^packages/ui-native/" } },
    // §5.4 / §18: UI and hooks never touch Node, Electron or the engine
    { name: "ui-no-node-or-electron", severity: "error", from: { path: "^packages/(ui-dom|ui-native|react|protocol)/src" }, to: { dependencyTypes: ["core"] } },
    { name: "ui-no-electron-package", severity: "error", from: { path: "^packages/(ui-dom|react|protocol)/src" }, to: { path: "node_modules/electron" } },
    // §6 desktop: the renderer never imports Node, Electron, the engine or the Node adapters (it has only the bridge)
    { name: "renderer-no-node", severity: "error", from: { path: "^apps/desktop/src/renderer" }, to: { dependencyTypes: ["core"] } },
    { name: "renderer-no-electron", severity: "error", from: { path: "^apps/desktop/src/renderer" }, to: { path: "(node_modules/electron|^packages/(engine-ts|node)/)" } },
    // §0.2: the engine is imported only by the engine host (the app's composition root for the engine process)
    { name: "desktop-engine-only-in-host", severity: "error", from: { path: "^apps/desktop/src/(main|preload|renderer|shared)" }, to: { path: "^packages/(engine-ts|node)/" } },
    // MOB-08: only the mobile engine host (and tests) import the engine or the Node-free adapters; the UI runtime never does
    { name: "mobile-ui-not-engine", severity: "error", from: { path: "^apps/mobile/src", pathNot: "^apps/mobile/src/engine/" }, to: { path: "^packages/(engine-ts|node)/" } },
    { name: "mobile-no-desktop-ui", severity: "error", from: { path: "^apps/mobile/src" }, to: { path: "^packages/ui-dom/" } },
    // VS Code extension (docs/vscode/convention.md, plan §5.3): the `vscode` module only in the host, and the host never parses
    { name: "vscode-api-only-in-host", severity: "error", from: { path: "^apps/vscode/src/(?!host/|extension\\.ts)" }, to: { path: "(^|/)@types/vscode/|^vscode$" } },
    { name: "vscode-host-never-parses", severity: "error", from: { path: "^apps/vscode/src/(host|shared|webview)|^apps/vscode/src/extension\\.ts" }, to: { path: "^packages/(engine-ts|node)/" } },
    { name: "vscode-webview-no-node", severity: "error", from: { path: "^apps/vscode/src/webview" }, to: { path: "^apps/vscode/src/(host|engine)/|^apps/vscode/src/extension\\.ts" } },
    { name: "vscode-webview-no-node-builtins", severity: "error", from: { path: "^apps/vscode/src/webview" }, to: { dependencyTypes: ["core"] } },
    { name: "vscode-shared-is-plain", severity: "error", from: { path: "^apps/vscode/src/shared" }, to: { path: "^apps/vscode/src/(host|engine|webview)/|^apps/vscode/src/extension\\.ts|(^|/)node_modules/react/" } },
    { name: "vscode-shared-no-node-builtins", severity: "error", from: { path: "^apps/vscode/src/shared" }, to: { dependencyTypes: ["core"] } },
    { name: "vscode-engine-no-ui", severity: "error", from: { path: "^apps/vscode/src/engine" }, to: { path: "^packages/(ui-dom|react)/|(^|/)node_modules/react(-dom)?/|^apps/vscode/src/(host|webview)/|^apps/vscode/src/extension\\.ts" } },
    // ADR 0020: no app imports another app
    { name: "apps-are-independent", severity: "error", from: { path: "^apps/([^/]+)/" }, to: { path: "^apps/([^/]+)/", pathNot: "^apps/$1/" } },
    // No circular imports anywhere
    { name: "no-circular", severity: "error", from: {}, to: { circular: true } },
  ],
  options: {
    doNotFollow: { path: "node_modules|/dist/" },
    // Packaged apps (scripts/package.mjs output) are build products, not sources
    exclude: { path: "^apps/[^/]+/release/" },
    tsPreCompilationDeps: true,
    tsConfig: { fileName: "tsconfig.base.json" },
    // Resolve workspace packages to their source folders so cross-package edges are checked
    enhancedResolveOptions: { exportsFields: ["exports"], conditionNames: ["import", "types", "default"] },
  },
};
