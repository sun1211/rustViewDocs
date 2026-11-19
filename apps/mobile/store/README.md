# Store release kit (Google Play and App Store)

Everything the repository can hold for publishing the app: Android `com.docsview.app`, iOS `app.viewdocs.mobile`. The per-store details are in
[`android/README.md`](android/README.md) and [`ios/README.md`](ios/README.md); this page is the overview, the permission audit and the list
of what only the owner can do.

## Status

| Item | Android (Google Play) | iOS (App Store) |
|---|---|---|
| App icon | done: adaptive, themed and legacy icons, 512 px store icon | done: 1024 px opaque icon (single-size asset), from the same artwork |
| Launch screen | done: Android 12+ splash on the design canvas, light and dark | done: logo on the design canvas, light and dark; no template text |
| Listing text | done: `android/metadata/en-US` | done: `ios/metadata/en-US` |
| Screenshots | 8 phone screenshots and the feature graphic (drawn from the design frames) | **not produced**: see `ios/README.md` |
| Permissions | none in the release manifest (see the audit below) | none; no usage descriptions |
| Privacy declaration | answers in `android/README.md` (Data safety) | answers in `ios/README.md` (App Privacy), `PrivacyInfo.xcprivacy` |
| Version | 1.0 (code 1), `pnpm version:set` keeps both platforms and the in-app constant equal | 1.0 (build 1) |
| Signing | **owner**: upload key outside the repository (config is ready) | **owner**: Apple team and certificates (automatic signing) |
| Shipping build run | release build launched and 16 KB checked, see below | Release build run with the shipping smoke tests, 2026-11-17 |
| First upload | **owner**: Play Console, internal testing track | **owner**: App Store Connect, TestFlight |

## Permission audit

Rule: a shipping build asks for nothing (`docs/convention.md` §21.2 rule 3). Files arrive through the system picker, are copied into the
app's own cache and are read from there; a link in a document is handed to the browser after the user confirms.

| Permission | Android release | Android debug | iOS |
|---|---|---|---|
| Network (`INTERNET`, ATS exceptions) | **none** | `INTERNET`, cleartext to `localhost`, `127.0.0.1`, `10.0.2.2` only (Metro, Detox) | none requested; the template's `NSAllowsLocalNetworking` (a development-server exception, not a permission) is still in `Info.plist` |
| Storage (`READ/WRITE_EXTERNAL_STORAGE`) | **none**: `react-native-fs` adds it, `AndroidManifest.xml` removes it (`tools:node="remove"`) | none | not applicable |
| Camera, microphone, location, photos, contacts | none | none | none: the empty `NSLocationWhenInUseUsageDescription` left by the template was removed |
| Other | `…DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`: AndroidX's own signature permission, usable by this app only | `SYSTEM_ALERT_WINDOW`, `ACCESS_LOCAL_NETWORK`: added by React Native's developer tools | none |
| Tracking | none | none | `NSPrivacyTracking` false, no collected data types |

How it was checked, and how to repeat it:

```bash
# Android: merge the manifests and read the permissions of each build type
cd apps/mobile/android && ./gradlew :app:processReleaseMainManifest :app:processDebugMainManifest
grep uses-permission app/build/intermediates/merged_manifest/release/processReleaseMainManifest/AndroidManifest.xml
# iOS: the compiled Info.plist of the Release build has no *UsageDescription key
plutil -p ios/build-real/Build/Products/Release-iphonesimulator/ViewDocs.app/Info.plist | grep -i usage
```

`INTERNET` lives in `android/app/src/debug/AndroidManifest.xml`. The Android build type `e2eRelease` (release code, debug key) reads the same
folder so that Detox can reach a release-style build; **it is never uploaded**.

## What only the owner can do

None of these can be decided or created from the repository. Each is a hard stop before the first upload.

1. **Developer accounts**: Google Play Console and Apple Developer Program (both paid or verified accounts).
2. **The name and the identifiers.** "ViewDocs" is a working name: check it is free on both stores and as a trademark. The Android application id is
   `com.docsview.app` (decided: it is the package name registered in the Play Console). The iOS bundle id is still the placeholder
   `app.viewdocs.mobile`. **Neither can be changed after the first release:** confirm the iOS bundle id, or change it, before the first App Store upload.
3. **Contact details**: a public contact email, a support URL and a privacy policy URL. `android/PRIVACY-POLICY.md` has two blanks
   (publication date, contact email) and must be hosted as a web page; both stores require the URL.
4. **Android upload key**: create it once, keep a backup outside the repository, enrol in Play App Signing.
   ```bash
   keytool -genkeypair -v -storetype PKCS12 -keystore ~/keys/viewdocs-upload.jks -alias viewdocs-upload \
     -keyalg RSA -keysize 2048 -validity 10000
   ```
   Then add to `~/.gradle/gradle.properties` (not to the project): `VIEWDOCS_UPLOAD_STORE_FILE`, `VIEWDOCS_UPLOAD_STORE_PASSWORD`,
   `VIEWDOCS_UPLOAD_KEY_ALIAS`, `VIEWDOCS_UPLOAD_KEY_PASSWORD`. Without them `bundleRelease` stops with that instruction.
5. **Apple team**: select the team in Xcode (Signing & Capabilities, automatic signing) or pass `DEVELOPMENT_TEAM`.
6. **Export compliance (iOS)**: the app opens password-protected files, which decrypts data with standard algorithms. Whether that counts as
   "non-exempt encryption" is a legal declaration, so `ITSAppUsesNonExemptEncryption` is deliberately **not** set in `Info.plist`;
   App Store Connect asks at upload. Decide with your legal advice, then set the key to avoid the question on every build.
7. **Questionnaires**: content rating (IARC on Play, age rating on the App Store), Play's Data safety and the App Store's App Privacy. The
   expected answers are in each store's README; confirm they are true when you submit.
8. **Review attachments**: App Review is told that sample documents are attached (`ios/metadata/review_information/notes.txt`); attach one
   DOCX, XLSX, PPTX and PDF file when submitting.
9. **Tablet and iPad screenshots**, if you want the tablet listings (iPad needs them: the app supports iPad).
10. **Play's testing rule**: a new personal developer account must run a closed test with at least 12 testers for 14 days before production.

## Versions

```bash
pnpm --filter @viewdocs/mobile version:set 1.0.1        # name 1.0.1, build number one higher, both platforms and src/app-version.ts (shown in Settings)
pnpm --filter @viewdocs/mobile version:set 1.1.0 20     # or give the build number
pnpm --filter @viewdocs/mobile version:check            # run by `pnpm check:mobile`
```

Play needs a higher `versionCode` for every upload; App Store Connect a higher build number for every build of the same version.

## Build the files that are uploaded

```bash
# Android App Bundle (needs the upload key, step 4 above); the file is android/app/build/outputs/bundle/release/app-release.aab
pnpm --filter @viewdocs/mobile build:android:aab          # the bundle
pnpm android:release                                      # same as the line above, from the repo root
pnpm --filter @viewdocs/mobile build:android:aab:check    # the bundle, then the 16 KB alignment check Play requires
pnpm --filter @viewdocs/mobile build:android:aab:local    # signed with the DEBUG key, for local checks only: never upload it

# iOS archive and upload (needs the Apple team, step 5 above; fill TEAMID in ios/ExportOptions.template.plist first)
cd apps/mobile && xcodebuild -workspace ios/ViewDocs.xcworkspace -scheme ViewDocs -configuration Release \
  -destination 'generic/platform=iOS' -archivePath build/ViewDocs.xcarchive -allowProvisioningUpdates archive
```

Without the upload key the first two stop at once ("bundleRelease needs the upload key…") and write no file. Extra Gradle flags can be
appended, for example `-PreactNativeArchitectures=arm64-v8a,x86_64` for a quicker local bundle (the upload bundle keeps all four ABIs).

### Test the bundle before uploading

An `.aab` cannot be installed directly: turn it into the APKs Play would send to one device, install those and look at the app. This catches
what the Detox suite cannot (it does not use the shipping bundle or the system picker). With `bundletool` (`brew install bundletool`):

```bash
cd apps/mobile && AAB=android/app/build/outputs/bundle/release/app-release.aab
bundletool get-device-spec --output=/tmp/spec.json                      # the connected emulator or phone
bundletool build-apks --bundle=$AAB --output=/tmp/app.apks --device-spec=/tmp/spec.json \
  --ks=android/app/debug.keystore --ks-pass=pass:android --ks-key-alias=androiddebugkey --key-pass=pass:android   # local test signing
bundletool install-apks --apks=/tmp/app.apks
adb push "e2e/.fixtures/Quarterly report.docx" "e2e/.fixtures/Budget 2026.xlsx" "e2e/.fixtures/Pitch deck.pptx" "e2e/.fixtures/Field manual.pdf" /sdcard/Download/
```

Then open each file through **Open file** and the system picker (Downloads) and look at the screen: Word (pages and the "Shown with some changes"
notice), Excel (**the grid must show text**: letters, numbers and cell contents), PowerPoint (slide 1 of 3) and PDF (5 pages). Close the app
and open it again: the files must be under Recent. On 2026-11-17 this found a spreadsheet grid with no text on Android that the Detox
suite had reported as passing (its test only checks that a bitmap exists); see `apps/mobile/e2e/E2E-REPORT.md`.

Hermes bytecode is on in release (`hermesEnabled=true`). R8 is on too (`enableProguardInReleaseBuilds = true`, with `shrinkResources`): Play warned
that the DEX obfuscation was 1%, under its 25% threshold; the bundle now renames 79% of its classes. The rules are in
`android/app/proguard-rules.pro`; the mapping file travels inside the `.aab`, so crash stack traces in Play Console are de-obfuscated without an
extra upload. Keep each release's `.aab` (or its `proguard.map`) for a local `retrace`.

## Artwork

The app icon, the launch logo, the store icon and the feature graphic are the project's own (`docs/design/icon.svg`); no third-party asset
is included. `store/android/metadata/en-US/images/icon.png` is the reference icon. Regenerate:

```bash
node apps/mobile/scripts/gen-ios-assets.mjs        # iOS icon and launch logo (macOS: QuickLook and sips)
NODE_PATH=$(npm root -g) node apps/mobile/scripts/gen-store-assets.mjs   # Android icons and the Play graphics (needs Playwright)
node apps/mobile/scripts/check-store-text.mjs      # listing limits and no promised feature that is missing
```

## Not done in the app, and so not in the listings

- **"Open with" / "Open in" from Mail, Files or another app.** The app has no intent filter or document type registration yet (plan MOB-30,
  MOB-31); files are opened with the in-app Open file button. The listings do not mention it; `check-store-text.mjs` fails if they do.
- Pinch zoom on Android is not covered by the Detox suite (Detox has no pinch on Android).
- Physical devices and low-memory phones: the manual checklist in `docs/convention.md` §21.
