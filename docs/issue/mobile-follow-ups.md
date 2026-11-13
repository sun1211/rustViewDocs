# Mobile: open work and known gaps

Written 2026-11-13 when the iOS app first ran end to end. Status per card: `plan/mobile-app-plan.md` §8. Everything below is something
that is **not** done or **not** verified; nothing here is hidden behind a flag.

## Not verified on real hardware or other platforms

- **Spike T1 and T2 on devices (MOB-01, MOB-02).** All timings (boot 119 ms, open 106 ms, first page 234 ms for an 8-page Word file) are
  from the iOS simulator on an Apple-silicon Mac with a development bundle. No phone, no older iPhone, no 3 GB Android. The mobile limits
  (`limitsFor("mobile")`, 16 MiB render budget, search limits) are the architect §11 values and were not tuned. The engine shares the UI's
  JavaScript thread (ADR 0011): a very large layout blocks React updates while it runs.
- **Android** (MOB-06, 31, 32): the project is the React Native template. Not built, not run: no `INTERNET` removal from the release
  manifest, no `network_security_config.xml`, no font-resource Gradle task (`scripts/copy-resources.mjs` is only wired into the Xcode
  project), no Detox Android setup (`DetoxTest.java`, Maven folder), no VIEW/SEND intent filters.
- **iPad and landscape:** the iPad configuration exists (`ios.tablet.release`) but was not run; rotation on the iPhone is covered
  (F-MOB-60). The two-page spread layout is offered only at tablet width and untested.
- **Release builds:** the 48-test suite ran against the **Debug** build with Metro. A **Release** build (embedded Hermes bytecode, no seam)
  was built and `real/00-boot` passed on it (cold starts, background), and the built app was checked for the absence of `e2e-fixtures/`
  and seam strings; the full suite has not been run against a Release E2E build (`pnpm e2e:ios`).
- **Physical-device behaviour that Detox cannot drive:** the system picker, "Open in", the share sheet (convention, manual checklist).

## Features in the plan that are not built

- **Open in / VIEW intents** (MOB-30, 31): no document types in `Info.plist`, no incoming-URL handler.
- **Command palette and search across open documents** (MOB-26): only the find bar, did-you-mean and the outline filter exist.
- **Settings screen and about with font licences** (MOB-27); the theme is chosen in the More sheet.
- **Text selection and copy by long press** in paged documents; **drag-handle range selection** in sheets (MOB-22, 23).
- **Native low-memory signal:** the app trims its caches and calls `releaseMemory("suspend")` on the `AppState` `memoryWarning` event
  (MOB-14), but no test raises the real iOS signal; F-MOB-65 drives the same release through the E2E command.
- **Navigation stack and Android back button** (MOB-29): one shell, screens by document kind.
- **Page text for screen readers** and a Dynamic Type check (MOB-28). Labels, roles and reduced motion are in.
- **Frame codec** (MOB-11) and a **worker runtime** (ADR 0011, candidate B): needed together if the engine leaves the UI thread.
- **Hermes contract-suite job and in-app `selftest`** (MOB-16); **`engine fake`** seam command (MOB-33).
- Specs `10-open-in`, `11-performance`, `12-visual` (per-device visual baselines), `real/00-boot` (MOB-35); performance budgets and
  `issue/mobile-performance.md` (MOB-37); packaging (icon, launch screen, signing, privacy manifest review, 16 KB page check; MOB-38).

## Known weaknesses in what is built

- **Sheet charts and pictures** are drawn by `viewers/object-images.ts` (SVG and encoded bytes through Skia) but no test opens a workbook
  with them; the cell grid, selection, formulas and far rows are covered (F-MOB-33…40).
- **Fonts in sheets:** the painter asks Skia for the document's font by name and falls back to the system font; the bundled Carlito pack
  is loaded for the engine's layout but not registered with Skia, so cell text may differ from desktop.
- **Duplicated drawing code:** `viewers/sheet-painter.ts` is a copy of `ui-dom`'s painter retargeted at a Canvas2D-shaped context. Changes
  to one must be mirrored until the painter moves to a shared place (the instructions are the same; only the context differs).
- **Desktop duplicates:** `apps/desktop/src/main/restart-policy.ts` and `engine/yield-policy.ts` (the user's uncommitted work) still hold
  their own copies of what now lives in `@viewdocs/core/features`; desktop can switch to the core versions.
- **Slide show media** and **presenter view** are declared unsupported (`slides.media`, `slides.presenter`: none).
- **Metro uses built `dist/`:** forgetting `pnpm typecheck` after a package edit runs old code (this caused the first crash of the app).
