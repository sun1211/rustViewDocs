# App Store release kit (`app.viewdocs.mobile`)

Layout follows fastlane `deliver` (`metadata/en-US/…`, `metadata/review_information/…`), so the files can be uploaded by tool; in App Store
Connect they map one to one. The overview, the permission audit and the owner-only steps are in [`../README.md`](../README.md).

## What is in the app

| Part | State |
|---|---|
| App icon | `ios/ViewDocs/Images.xcassets/AppIcon.appiconset`: one 1024 × 1024 PNG, opaque, no alpha channel (App Store Connect rejects an icon with one); Xcode makes every other size. Made by `scripts/gen-ios-assets.mjs` from the same artwork as `store/android/metadata/en-US/images/icon.png` |
| Launch screen | `LaunchScreen.storyboard`: the logo on the `LaunchBackground` colour (light `#F1F3F4`, dark `#2B2B2B`, the design canvas). No text, so nothing can be stale or untranslated. Apple forbids run-time attributes in a launch screen, so the rounded corners are in the image |
| `Info.plist` | display name, version from the build settings, category Productivity, **no usage description of any kind** |
| Privacy manifest | `ios/ViewDocs/PrivacyInfo.xcprivacy`: no tracking, no collected data, and the required-reason API entries (file timestamps `C617.1` / `0A2A.1`, boot time `35F9.1`, disk space `85F4.1` / `E174.1`, user defaults `CA92.1`) that React Native and `react-native-fs` use. The libraries' own manifests are bundled by the build (`RNFS_PrivacyInfo.bundle`, `React-cxxreact_privacy.bundle`, `React-timing_privacy.bundle` were present in the Release build) |
| Devices | iPhone and iPad (`TARGETED_DEVICE_FAMILY = 1,2`), iOS 15.1 and later |
| Version | `1.0`, build `1`: change both with `pnpm --filter @viewdocs/mobile version:set` |

## App Store Connect fields

| Field | Value |
|---|---|
| Name | `metadata/en-US/name.txt` (25 of 30) |
| Subtitle | `subtitle.txt` (26 of 30) |
| Promotional text | `promotional_text.txt` (104 of 170) |
| Description | `description.txt` (1,760 of 4,000). Names Word, Excel and PowerPoint only as file formats and carries the non-affiliation line: keep it (App Review 5.2 on other people's trademarks) |
| Keywords | `keywords.txt` (97 of 100); trademarked product names are left out on purpose |
| What's new | `release_notes.txt` |
| Category | Productivity (`primary_category.txt`), Utilities (`secondary_category.txt`) |
| Price and availability | Free, all territories |
| Privacy policy URL, support URL, marketing URL, copyright | **owner**: see `../README.md`. `../android/PRIVACY-POLICY.md` is the policy text |
| App Review notes | `metadata/review_information/notes.txt`; contact name, phone and email are **owner** fields. No sign-in, so no demo account |

## App Privacy ("nutrition label")

**Data Not Collected.** The app has no account, no analytics, no crash reporting and no network request other than opening a link the user
confirms in the browser; documents are read on the device and never uploaded. Tracking: none. This is true only while convention rule 3
holds: re-answer it whenever a dependency is added.

## Age rating

Answer **None** to every content question (no violence, sexual content, profanity, gambling, user-generated content, unrestricted web
access, or medical content). Expected result: 4+.

## Export compliance

`ITSAppUsesNonExemptEncryption` is **not set** on purpose; see item 6 in `../README.md`.

## Screenshots: not produced yet

App Store Connect needs, with exact pixel sizes:

| Set | Size (portrait) | Needed |
|---|---|---|
| iPhone 6.9" | 1320 × 2868 | yes (or 6.5": 1284 × 2778) |
| iPad 13" | 2064 × 2752 (or 2048 × 2732) | yes, because the app supports iPad |

The Android screenshots cannot be reused: they show an Android status and gesture bar, and App Store review rejects screenshots that show
another platform. Capture them from the simulator with real documents (iPhone 17 Pro Max and iPad Pro 13-inch are installed):

```bash
xcrun simctl status_bar booted override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3
xcrun simctl io booted screenshot --type=png shot.png     # then check the size matches the table
```

The shipping build has no way to open a file without the system picker, so a person has to pick the sample documents in the Files app
(drag them onto the simulator first). Do not use the end-to-end build: its command overlay is visible in the corner.

## Sign, archive and upload

1. Open `ios/ViewDocs.xcworkspace`, select the target ViewDocs, Signing & Capabilities: tick Automatically manage signing and choose the team.
2. Product, Archive; then Distribute App, App Store Connect, Upload. Or on the command line, with the team filled into a copy of
   `ios/ExportOptions.template.plist`:
   ```bash
   xcodebuild -workspace ios/ViewDocs.xcworkspace -scheme ViewDocs -configuration Release -destination 'generic/platform=iOS' \
     -archivePath build/ViewDocs.xcarchive -allowProvisioningUpdates archive
   xcodebuild -exportArchive -archivePath build/ViewDocs.xcarchive -exportOptionsPlist ios/ExportOptions.plist -allowProvisioningUpdates
   ```
3. In App Store Connect: wait for processing, add the build to a TestFlight internal group, run the manual checklist in
   `docs/mobile/convention.md` on a physical iPhone and iPad, then submit for review.

## Building the Release configuration here (a trap)

React Native swaps its prebuilt dependencies between Debug and Release builds (`ios/Pods/ReactNativeDependencies`). The swap deletes a
folder, and **if Finder has that folder open it recreates `.DS_Store` files in it and the delete fails** (`ENOTEMPTY`), stopping the Release
build with "Command PhaseScriptExecution failed". Close the Finder window, or run the swap by hand once:

```bash
cd apps/mobile/ios/Pods && find ReactNativeDependencies -name .DS_Store -delete && \
  node ../../../../node_modules/react-native/third-party-podspecs/replace_dependencies_version.js -c Release -r 0.88.1 -p "$PWD"
```

## Not done

- The screenshots above, translated listings, an iPad-specific layout review, and Open in / document types (the listing does not mention it).
