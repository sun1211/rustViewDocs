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
    // §6: engine adapters and node adapters depend on core only
    { name: "adapters-only-core", severity: "error", from: { path: "^packages/(engine-[^/]+|node)/src" }, to: { path: "^packages/(?!core/|engine-ts/|node/)" } },
    { name: "node-not-engine", severity: "error", from: { path: "^packages/node/src" }, to: { path: "^packages/engine-" } },
    // §6: data packages are standalone
    { name: "data-packages-standalone", severity: "error", from: { path: "^packages/(fonts|tokens|i18n)/" }, to: { path: "^packages/(?!fonts/|tokens/|i18n/)" } },
    // No circular imports anywhere
    { name: "no-circular", severity: "error", from: {}, to: { circular: true } },
  ],
  options: {
    doNotFollow: { path: "node_modules|/dist/" },
    tsPreCompilationDeps: true,
    tsConfig: { fileName: "tsconfig.base.json" },
    // Resolve workspace packages to their source folders so cross-package edges are checked
    enhancedResolveOptions: { exportsFields: ["exports"], conditionNames: ["import", "types", "default"] },
  },
};
