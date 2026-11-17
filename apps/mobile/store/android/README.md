# Google Play release kit (`com.docsview.app`)

Everything the Play Console asks for, generated from the design sources or written for them. Layout follows fastlane `supply`
(`metadata/en-US/…`), so the files can also be uploaded by tool; in the console they map one to one.

## Graphics (`metadata/en-US/images/`)

| Console field | File | Spec | Status |
|---|---|---|---|
| App icon | `icon.png` | 512 × 512 PNG, full bleed (Play applies the mask), under 1 MB | 512 × 512 |
| Feature graphic | `featureGraphic.jpg` | 1024 × 500 JPEG, no alpha | 1024 × 500 |
| Phone screenshots (2–8) | `phoneScreenshots/1…8.jpg` | 1080 × 2160 (2:1, the most Play allows), JPEG, no alpha | 8 images |
| 7" / 10" tablet screenshots | not produced | optional; see "Not done" | |

Screenshots are full-screen phone captures with no caption, background or device frame: Word, spreadsheet, slides, search and
outline, in light and dark. They are the "Mobile" frames of `docs/design/viewdocs-design-system.html`, drawn at 360 × 720 dp
(3x), with the sheet's placeholder text replaced by sample documents and an Android status and gesture bar added by
`gen-store-assets.mjs`.
The sheet's **More menu frame is deliberately not used**: it still lists "Download original", "Print" and "Keyboard shortcuts",
which the app does not offer (`docs/design/README.md`); Play treats screenshots of features the app lacks as misleading.

Launcher icon resources are in `apps/mobile/android/app/src/main/res/`: adaptive icon (`mipmap-anydpi-v26/`), foreground and
monochrome layers per density, legacy and round PNGs, and `values/colors.xml`. Editable SVG sources: `icon-sources/`.

Regenerate everything after a design change (needs Playwright, e.g. `npm i -g playwright`):

```bash
cd apps/mobile && NODE_PATH=$(npm root -g) node scripts/gen-store-assets.mjs
```

The script also fails when a listing text is over its Play limit (title 30, short 80, full 4000 characters).

## Listing text (`metadata/en-US/`)

`title.txt` (25/30), `short_description.txt` (76/80), `full_description.txt` (1697/4000), `changelogs/1.txt` (release notes for
version code 1). The full description names Word, Excel and PowerPoint only as file formats and carries a non-affiliation line;
keep that if you edit it (Play's impersonation and metadata policies).

Console fields to fill by hand:

| Field | Value |
|---|---|
| Category | Productivity (alternative: Tools) |
| Tags | Document viewer, PDF reader, Office |
| Contact email | yours (required, public) |
| Website | optional |
| Privacy policy URL | host `PRIVACY-POLICY.md` as a web page and enter its URL (required) |
| Default language | English (United States) |
| Price | Free |

## Content rating (IARC questionnaire)

Category: Utility, Productivity, Communication or other. Answer **No** to violence, sexual content, profanity, controlled
substances, gambling, user-generated content, user-to-user communication, location sharing and digital purchases. The app
opens files the user already has and shows them. Expected result: Everyone / PEGI 3.

## Data safety form

| Question | Answer |
|---|---|
| Does the app collect or share any of the required user data types? | **No** |
| Is all data encrypted in transit? | not applicable (nothing is collected) |
| Can users request data deletion? | not applicable |
| Ads | No ads |
| Accounts | No account creation |

Basis: no telemetry and no network calls except opening a link the user confirms (convention §13). **This answer is only true
once the release build has no `INTERNET` permission** (see blocker 2). Keep the answers in step with
`docs/mobile/convention.md` rule 3 whenever a dependency is added.

## App content declarations

Target audience: 13 and older (not designed for children). Ads: none. News app: no. Government app: no. Financial or health
features: none. App access: everything works without a login or special access. Permissions: none (files arrive
through the system picker, so no storage permission is needed; the release manifest declares no permission at all).

## Before the first upload

The overview of what only the owner can do is in [`../README.md`](../README.md). State of the items this kit used to list as blockers:

1. **Signing: configured, key needed.** The release build no longer falls back to the debug keystore. It signs with an upload key read from
   `~/.gradle/gradle.properties` (`VIEWDOCS_UPLOAD_STORE_FILE`, `…_STORE_PASSWORD`, `…_KEY_ALIAS`, `…_KEY_PASSWORD`), and `bundleRelease`
   stops with that instruction when they are missing. Create the key (command in `../README.md`) and enrol in Play App Signing. **Owner.**
2. **`INTERNET` is gone from the release manifest: done.** It moved to `src/debug/AndroidManifest.xml`, and the two storage permissions that
   `react-native-fs` adds are removed too. The merged release manifest declares no permission, so the Data safety answers above are backed
   by the app. Verified by merging the manifests of each build type (`../README.md`, permission audit).
3. **Android has run: done.** The app was built and run on an Android 15 emulator and the Detox suite passes there (48 of 49 cases, the
   pinch case is skipped; `apps/mobile/e2e/E2E-REPORT.md`). The screenshots are still the design's frames, not device captures: replace them
   if they differ visibly.
4. **Version and bundle: ready.** `versionCode 1` / `versionName "1.0"`; bump both platforms with `pnpm --filter @viewdocs/mobile version:set`.
   Upload an Android App Bundle (`pnpm --filter @viewdocs/mobile build:android:aab:check`), not an APK. `scripts/check-16kb.mjs` checks the 16 KB alignment Play requires
   for apps that target Android 15 or later (run it on the bundle before every upload).
5. **The name "ViewDocs" is a working name** (convention, "Placeholder names"). Check that it is free on Play and as a trademark
   before publishing. The application id is `com.docsview.app` (the package name registered in the Play Console, set in
   `android/app/build.gradle`); it cannot be changed after release. **Owner.**
6. **Manual release checklist** from `docs/mobile/convention.md` (pick each kind from Files, open from Mail and Files, low-memory
   devices) and a run on the Play internal testing track first. New personal developer accounts must run a closed test with at least 12
   testers for 14 days before production access. **Owner.**

Also done for this release: the splash screen on Android 12+ (the icon on the design canvas, light and dark, `values-v31` and
`values-night-v31`), and the listing no longer mentions "Open with", which the app does not support yet.

## Not done

- Tablet screenshots (7" and 10"): the design sheet has no tablet frames. Play asks for them to qualify for tablet features; add
  them after the app has run on a tablet emulator.
- Promo video, translated listings, and an icon/feature graphic attribution row: the artwork is the project's own
  (`docs/design/icon.svg`), no third-party asset is included.
