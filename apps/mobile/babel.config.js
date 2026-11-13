// Babel for the app: the React Native preset; zod uses `export * as ns`, which Hermes' preset does not transform; the
// worklets plugin (Reanimated 4 uses it) must come last.
module.exports = {
  presets: ["module:@react-native/babel-preset"],
  plugins: ["@babel/plugin-transform-export-namespace-from", "react-native-worklets/plugin"],
};
