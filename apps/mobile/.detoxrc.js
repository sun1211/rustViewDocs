/**
 * Detox end-to-end configuration for @viewdocs/mobile (plan MOB-32).
 *
 * Two kinds of build, both made from the same native projects:
 *
 *  - E2E build (`*.debug` / `*.release`): Metro runs with VIEWDOCS_E2E=1, which swaps the production no-op seam (src/e2e/hooks.ts)
 *    for the one with the command overlay, the picker and clipboard doubles and the fixtures in the bundle (src/e2e/hooks.e2e.tsx).
 *    Every screen, the engine and core are the real ones. This is what the suite in e2e/specs drives.
 *  - Real build (`*.real`): the shipping code path, no seam. Used only by the smoke tests in e2e/real.
 *
 * Devices: iOS *simulators*, Android *emulators* and Android *attached physical devices*. Detox cannot drive a physical iPhone or iPad
 * (it injects into the simulator's process); the system picker and "Open in" chooser are other processes and cannot be tapped, so
 * the app is entered through the seam and the real system UI is a manual checklist (docs/mobile/convention.md).
 *
 * Prefer the `release` configurations: the JS bundle is embedded, so no Metro server is needed and timing is closer to what users get.
 * The `debug` ones need `pnpm --filter @viewdocs/mobile start:e2e` running.
 */
const iosDevice = process.env.DETOX_IOS_DEVICE ?? 'iPhone 17';
// Two runtimes may carry a device of the same name: pin the OS (set DETOX_IOS_OS="iOS 27.0" to use the other runtime)
const iosOs = process.env.DETOX_IOS_OS ?? 'iOS 26.5';
const avdName = process.env.DETOX_AVD ?? 'Pixel_8_API_35';
// Only build the ABIs you will run on: x86_64 for CI and Intel emulators, arm64-v8a for Apple-silicon emulators and nearly every phone
const iosArchs = process.env.DETOX_IOS_ARCHS ?? (process.arch === 'arm64' ? 'arm64' : 'x86_64');
const androidAbis = process.env.DETOX_ANDROID_ABIS ?? 'arm64-v8a,x86_64';

const iosBuild = (configuration, derivedData, env = '') =>
  `${env}xcodebuild -workspace ios/ViewDocs.xcworkspace -scheme ViewDocs -configuration ${configuration} -sdk iphonesimulator ` +
  `-destination 'generic/platform=iOS Simulator' -derivedDataPath ${derivedData} ARCHS="${iosArchs}" ONLY_ACTIVE_ARCH=NO -quiet`;

// Gradle task names are the build type with a capital: assembleDebug, assembleE2eRelease
const androidBuild = (buildType, env = '') => {
  const task = buildType[0].toUpperCase() + buildType.slice(1);
  return `cd android && ${env}./gradlew :app:assemble${task} :app:assembleAndroidTest -DtestBuildType=${buildType} -PreactNativeArchitectures=${androidAbis}`;
};

// The shipping release build has no INTERNET permission (convention rule 3), and Detox reaches the app over the network, so the Android
// "release" configurations build the `e2eRelease` type instead: release code and optimisations, the debug key, and the debug manifest's
// INTERNET and localhost cleartext rule (android/app/build.gradle).
const androidApp = (variant, kind) => {
  const buildType = variant === 'release' ? 'e2eRelease' : 'debug';
  return {
    type: 'android.apk',
    binaryPath: `android/app/build/outputs/apk/${buildType}/app-${buildType}.apk`,
    testBinaryPath: `android/app/build/outputs/apk/androidTest/${buildType}/app-${buildType}-androidTest.apk`,
    build: androidBuild(buildType, kind === 'e2e' ? 'VIEWDOCS_E2E=1 ' : ''),
    reversePorts: variant === 'debug' ? [8081] : [],
  };
};

const E2E_SPECS = 'e2e/jest.config.js';
const REAL_SPECS = 'e2e/jest.real.config.js';

/** @type {Detox.DetoxConfig} */
module.exports = {
  testRunner: {
    args: { $0: 'jest', config: E2E_SPECS },
    jest: { setupTimeout: 240000 },
  },
  behavior: {
    init: { exposeGlobals: false },
    launchApp: 'auto',
    cleanup: { shutdownDevice: false },
  },
  artifacts: {
    rootDir: 'e2e/.artifacts',
    plugins: {
      log: { enabled: true },
      screenshot: { shouldTakeAutomaticSnapshots: true, keepOnlyFailedTestsArtifacts: true, takeWhen: { testStart: false, testDone: true } },
      video: process.env.CI ? { enabled: true, keepOnlyFailedTestsArtifacts: true } : { enabled: false },
      instruments: { enabled: false },
    },
  },
  apps: {
    // ── E2E build (seam, overlay, fixtures) ────────────────────────────────
    'ios.e2e.debug': {
      type: 'ios.app',
      binaryPath: 'ios/build-e2e/Build/Products/Debug-iphonesimulator/ViewDocs.app',
      build: iosBuild('Debug', 'ios/build-e2e', 'VIEWDOCS_E2E=1 '),
    },
    'ios.e2e.release': {
      type: 'ios.app',
      binaryPath: 'ios/build-e2e/Build/Products/Release-iphonesimulator/ViewDocs.app',
      build: iosBuild('Release', 'ios/build-e2e', 'VIEWDOCS_E2E=1 '),
    },
    'android.e2e.debug': androidApp('debug', 'e2e'),
    'android.e2e.release': androidApp('release', 'e2e'),
    // ── Real build (shipping code path) ────────────────────────────────────
    'ios.real.release': {
      type: 'ios.app',
      binaryPath: 'ios/build-real/Build/Products/Release-iphonesimulator/ViewDocs.app',
      build: iosBuild('Release', 'ios/build-real'),
    },
    'android.real.release': androidApp('release', 'real'),
  },
  devices: {
    simulator: { type: 'ios.simulator', device: { type: iosDevice, os: iosOs } },
    tablet: { type: 'ios.simulator', device: { type: process.env.DETOX_IOS_TABLET ?? 'iPad Air 11-inch (M4)', os: iosOs } },
    emulator: { type: 'android.emulator', device: { avdName } },
    // Any one attached device (set ANDROID_SERIAL or DETOX_ADB_NAME to pick when several are plugged in)
    attached: { type: 'android.attached', device: { adbName: process.env.DETOX_ADB_NAME ?? '.*' } },
  },
  configurations: {
    'ios.sim.debug': { device: 'simulator', app: 'ios.e2e.debug' },
    'ios.sim.release': { device: 'simulator', app: 'ios.e2e.release' },
    'ios.tablet.release': { device: 'tablet', app: 'ios.e2e.release' },
    'android.emu.debug': { device: 'emulator', app: 'android.e2e.debug' },
    'android.emu.release': { device: 'emulator', app: 'android.e2e.release' },
    'android.att.debug': { device: 'attached', app: 'android.e2e.debug' },
    'android.att.release': { device: 'attached', app: 'android.e2e.release' },
    // Shipping-build smoke tests (own spec folder)
    'ios.sim.real': { device: 'simulator', app: 'ios.real.release', testRunner: { args: { $0: 'jest', config: REAL_SPECS } } },
    'android.emu.real': { device: 'emulator', app: 'android.real.release', testRunner: { args: { $0: 'jest', config: REAL_SPECS } } },
    'android.att.real': { device: 'attached', app: 'android.real.release', testRunner: { args: { $0: 'jest', config: REAL_SPECS } } },
  },
};
