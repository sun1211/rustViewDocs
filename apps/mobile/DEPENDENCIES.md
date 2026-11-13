# Native dependencies of `@viewdocs/mobile`

Convention §5.4: every native dependency is listed with its iOS and Android setup and its licence. Versions are pinned. No Expo.
"New arch" means the library works with React Native's new architecture (Fabric and TurboModules), which this app has on.

| Package | Purpose | iOS (Pod) | Android (Gradle) | New arch | 16 KB pages | Licence |
|---|---|---|---|---|---|---|
| `react-native` 0.88.1 | the framework | prebuilt React Native core and dependencies | `com.facebook.react:react-android` | yes | yes (0.88) | MIT |
| `@shopify/react-native-skia` 2.14.0 | draws engine bitmaps and the sheet grid | `react-native-skia-apple-ios` (prebuilt) | `react-native-skia-android` (prebuilt) | yes | to verify (MOB-38) | MIT |
| `react-native-reanimated` 4.7.1, `react-native-worklets` 0.13.1 | Skia's peer; worklet runtime for gestures | `RNReanimated`, `RNWorklets` | `react-native-reanimated`, `react-native-worklets` | yes (required) | to verify | MIT |
| `react-native-gesture-handler` 3.5.0 | pinch zoom (`usePinchGesture`) | `RNGestureHandler` | `react-native-gesture-handler` | yes | to verify | MIT |
| `react-native-safe-area-context` 5.11.1 | notch and home-indicator insets | `react-native-safe-area-context` | same | yes | to verify | MIT |
| `react-native-screens` 4.30.1, `@react-navigation/*` | native-stack navigation (MOB-29) | `RNScreens` | `react-native-screens` | yes | to verify | MIT |
| `react-native-svg` 15.16.1 | icons from `@viewdocs/tokens` | `RNSVG` | `react-native-svg` | yes | to verify | MIT |
| `@react-native-documents/picker` 12.0.3 | system picker; `keepLocalCopy` copies into the cache | `react-native-document-picker` | same | yes | to verify | MIT |
| `@react-native-clipboard/clipboard` 1.16.3 | copy text | `RNCClipboard` | same | yes | to verify | MIT |
| `@dr.pogodin/react-native-fs` 2.41.0 | sandbox file reads as `ArrayBuffer`, atomic settings replace | `ReactNativeFs` | same | yes | to verify | MIT |
| `detox` 20.51.4 (dev) | end-to-end tests (ADR 0028) | Detox framework built into `~/Library/Detox` | `com.wix:detox` (androidTest) | n/a | n/a | MIT |

**Not used on purpose:** `expo*` (convention §18), `react-native-bare-kit` (ADR 0011), MMKV and SQLite (settings are one JSON file),
audio, camera, location and notification libraries (the viewer needs none, so no usage descriptions are added).
