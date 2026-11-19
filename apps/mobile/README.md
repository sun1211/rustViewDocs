# `@viewdocs/mobile`

The ViewDocs mobile app (iOS, Android): bare React Native, view-only. It opens Word, Sheet, Slides, PDF, vector and design files, shows
them, searches them and lets the user read them. See [`docs/convention.md` §21](../../docs/convention.md) for the folders,
rules, build and end-to-end suite, and [`docs/plan/mobile-app-plan.md`](../../docs/plan/mobile-app-plan.md) for the plan and status.

```text
index.js            entry (registers the root component)
src/App.tsx         safe areas + gestures + supervised engine runtime -> ui-native's ViewerRoot
src/engine/         the engine host: core + engine-ts over HostIo (runs on whichever runtime hosts it)
src/runtime/        start the host, the transport, the supervisor
src/adapters/       device capabilities: sandbox files, picker, clipboard, browser, log, AppState
src/e2e/            the Detox seam (no-op hooks.ts; hooks.e2e.tsx only when VIEWDOCS_E2E=1)
scripts/            copy-resources (fonts, fixtures), gen-fixtures, check-no-expo, verify-no-e2e
e2e/                Detox: .detoxrc.js, jest configs, support/driver.ts, specs/, real/, bin/applesimutils
test/               unit tests (Vitest): host, adapters, supervisor, the E2E seam's pure parts
ios/  android/      native projects (committed)
```

Quick start (iOS simulator), from the repo root: `pnpm mobile:ios:setup` (install, CocoaPods, build the packages' `dist/`), then `pnpm mobile:ios`.
