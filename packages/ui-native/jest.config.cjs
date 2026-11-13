// Jest for ui-native components (ADR 0011): the React Native preset, Testing Library, and the workspace packages resolved to their sources.
module.exports = {
  preset: '@react-native/jest-preset',
  testMatch: ['<rootDir>/test/**/*.test.{ts,tsx}'],
  // Workspace packages are ESM with `.js` relative imports; Babel transforms them like the app's own sources
  transformIgnorePatterns: ['node_modules/(?!((jest-)?react-native|@react-native(-community)?|@shopify/react-native-skia|react-native-svg|react-native-safe-area-context|react-native-gesture-handler|react-native-reanimated|react-native-worklets|@viewdocs)/)'],
  moduleNameMapper: { '^(\\.{1,2}/.*)\\.js$': '$1' },
  setupFiles: ['<rootDir>/test/setup.ts'],
  testTimeout: 20000,
};
