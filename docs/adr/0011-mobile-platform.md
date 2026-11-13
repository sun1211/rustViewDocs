# 0011: Mobile platform and engine host

- Status: accepted (the runtime choice is provisional until measured on devices, see "Open")
- Date: 2026-11-13
- Deciders: owner

## Context

`apps/mobile` shows the same six document kinds as desktop, view-only (architect §6.3, plan `mobile-app-plan.md`). The constraints:
bare React Native with no Expo (convention §5.4, §18); the engine must not block the UI (convention §11.3); documents are hostile
input (convention §11.2); the UI never sees a file path (protocol §5.2).

The plan asked for spike T1 (MOB-01): run `engine-ts` on a background JavaScript runtime, comparing candidate A (`react-native-bare-kit`
worklet), B (a second Hermes runtime through `react-native-worklets`) and C (the UI's JavaScript thread, time-sliced). What was
established in this round:

- **Candidate A is not viable as the plan describes it.** `react-native-bare-kit` 0.17 does not include the Bare runtime. The app has to
  link Bare Kit and the worklet's addons with `bare-stow`, which writes a Swift package and a Gradle module. That is a second JavaScript
  engine, a second build toolchain and a new native dependency set, none of which has been proven with Xcode 27 and React Native 0.88.
- **Candidate C works today.** The real engine runs on Hermes inside the iOS simulator (measured below), with one request served per turn of
  the event loop by the protocol server (ADR 0027), so queued cancels are read between renders.
- **Candidate B is available.** `react-native-worklets` 0.13 ships a supported Bundle Mode (a second Hermes runtime that loads a module
  graph). It was not measured in this round.

Measured on the **iOS simulator** (Apple silicon, Metro development build, iPhone 17, iOS 26.5), the real engine on Hermes, one
8-page Word file (`Quarterly report.docx` of the desktop fixtures): runtime boot 119 ms; open to a laid-out document 106 ms; first page
(612 × 792 px) 234 ms. **Simulator numbers do not count for the T1 exit criterion** (plan MOB-01): they run on a desktop CPU and a
development bundle. They show only that the engine runs on Hermes without a polyfill beyond `TextDecoder` (Hermes' class is checked at
boot and replaced when it lacks UTF-16, latin1 or `fatal`).

## Decision

1. **React Native 0.88.1, new architecture, Hermes for the UI.** Pinned in `apps/mobile/package.json`. Its peer is `react ^19.3.0`, which
   the workspace already has (19.3.1); the Fabric renderer only reports its own version (19.3.0) to devtools and has no
   "incompatible versions" check, so **no `pnpm.overrides` is needed** and desktop's React is unchanged. Upgrading React Native needs an ADR.
2. **The engine host is a composition root parameterised by the device** (`apps/mobile/src/engine/host.ts`, `HostIo`). It mirrors desktop's
   `engine/host.ts`: `createViewer` with `profile: "mobile"`, limits and render budget from core, `MOBILE_PLATFORM` capability data,
   `maskViewer` so the UI only sees tokens. The host reaches the device only through `HostIo` (settings file, read-only sandbox reads,
   picker, clipboard, browser, font pack), so it runs on **whichever runtime hosts it**.
3. **The runtime is behind a `Transport`.** The UI talks to the host through `@viewdocs/protocol` (`createRemoteViewer` over a transport,
   `serveViewer` on the host side). Today the transport is a direct pair on the JavaScript thread (`runtime/direct-transport.ts`): frames are
   not cloned (Hermes has no `structuredClone`, and a 4 MiB bitmap should not be copied for nothing). Moving the host to a worker runtime
   (candidate B) changes `runtime/start-runtime.ts` and adds a frame codec to the protocol (MOB-11); nothing above it changes.
4. **A supervisor owns the runtime's life** (`runtime/supervisor.ts`): a bounded liveness probe after resume and after errors, restart with
   back-off, and giving up after three deaths in a minute, using `nextRestart` which moved from desktop's main process to
   `@viewdocs/core/features` (with `createYield`, the search-indexing yield policy) so both apps use one implementation.
5. **Files come in, nothing goes out.** The system picker (`@react-native-documents/picker`) copies a chosen file into the cache; the host
   reads that copy. `@dr.pogodin/react-native-fs` provides sandbox reads (`readFile(path, "ArrayBuffer")`, no base64) and the atomic
   settings replace. No write API for documents exists in the app. External links go through core's policy, then `Linking.openURL`.
6. **The font pack is copied into the app bundle at build time** (`scripts/copy-resources.mjs`, an Xcode run-script phase) after every file's
   SHA-256 is checked against `manifest.json`; the host reads it at boot. The app does not hash 9 MB at every start.
7. **Drawing:** engine bitmaps are drawn with `@shopify/react-native-skia` from the RGBA pixels (no PNG round trip), requested at on-screen
   device pixels and drawn 1:1 (desktop F-DESK-180). The sheet painter is desktop's painter running through a small Canvas2D-shaped
   context over Skia (`viewers/skia-context.ts`), so both UIs draw the same instructions.
8. **Test runners:** Vitest for plain TypeScript, including the host over an in-memory device and the real engine (`apps/mobile/test`);
   Jest with the React Native preset and Testing Library for `ui-native` components; Detox for end-to-end (ADR 0028).
9. **Logging** goes to the platform log through one adapter (`native-log-sink.ts`) that is the only place allowed to call `console`; it
   receives entries already redacted by core's log facade (no document text, no paths). This is a boundary exception to convention §18 "no
   `console.*`", recorded here as §17 requires.

## Consequences

- The engine shares the UI's JavaScript thread for now. Layout of a long Word file or a large sheet window blocks React updates (not
  native scrolling or gestures) while it runs; the protocol server serves one request per turn and the mobile limits are small.
  Moving to a worker runtime is a contained change, but it adds buffer transfer and a codec to measure.
- `react-native-bare-kit` and Expo are not used (`scripts/check-no-expo.mjs`, and bare-kit is simply absent).
- The UI package imports no engine and no transport (`ui-native-allowed-deps`, `mobile-ui-not-engine`).

## Open

- **T1 on devices.** Measure candidates B and C on a mid-range Android phone and an older iPhone (boot, first page of a 10-page Word file,
  a 50-slide deck, a 200,000-row CSV window, one 4 MiB bitmap to the screen, peak memory, whether a runaway document can be stopped). Until
  then the limits for the mobile profile in `core/formats/limits.ts` are the architect §11 values, unmeasured on a phone.
- **Android** is scaffolded (template project, `INTERNET` permission removal and the font phase are not done) and has not been run.

## Compliance

`pnpm check` (boundaries: `ui-native-allowed-deps`, `ui-dom-not-native`, `mobile-ui-not-engine`, `mobile-no-desktop-ui`), the host
tests in `apps/mobile/test`, and the Detox suite on the iOS simulator.
