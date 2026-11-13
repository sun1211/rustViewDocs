// Jest setup: the native modules the components touch are replaced by inert stand-ins (no native code runs under Jest). Each factory
// requires `react-native` lazily because Jest hoists `jest.mock` above imports.

jest.mock("react-native-safe-area-context", () => {
  // Insets are zero and the safe-area view is a plain view
  const { View } = jest.requireActual("react-native");
  return {
    SafeAreaProvider: ({ children }: { children: unknown }) => children,
    SafeAreaView: View,
    useSafeAreaInsets: () => ({ top: 0, bottom: 0, left: 0, right: 0 }),
  };
});

jest.mock("react-native-svg", () => {
  // Svg and its shapes render as plain views, so icons are present in the tree without drawing
  const { View } = jest.requireActual("react-native");
  return { __esModule: true, Svg: View, Circle: View, Path: View, default: View };
});

jest.mock("@shopify/react-native-skia", () => {
  // Skia's canvas and images are views; the drawing API is never reached by these tests
  const { View } = jest.requireActual("react-native");
  return { Canvas: View, Image: View, Picture: View, Skia: {}, AlphaType: {}, ColorType: {}, ClipOp: {}, PaintStyle: {}, matchFont: () => ({}) };
});
