/** Jest config for the Detox suite that drives the E2E build (seam, overlay, fixtures). */
module.exports = {
  rootDir: '..',
  testMatch: ['<rootDir>/e2e/specs/**/*.e2e.ts'],
  // One device, one app: specs must not run in parallel
  maxWorkers: 1,
  testTimeout: 180000,
  globalSetup: 'detox/runners/jest/globalSetup',
  globalTeardown: 'detox/runners/jest/globalTeardown',
  testEnvironment: 'detox/runners/jest/testEnvironment',
  reporters: ['detox/runners/jest/reporter', 'default'],
  // Type-checking is `pnpm typecheck`'s job; the runner only transpiles
  transform: { '^.+\\.ts$': ['ts-jest', { tsconfig: 'e2e/tsconfig.json', isolatedModules: true, diagnostics: false }] },
  verbose: true,
};
