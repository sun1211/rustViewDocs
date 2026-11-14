# Agent quick reference (ViewDocs)

Read `docs/convention.md` (rules) and `docs/architect.md` (design) before changing code. Short version:

- All non-UI, non-engine logic lives in `@viewdocs/core` (layers: domain → formats → features → services → stores).
- Office parsing happens only in the engine `@viewdocs/engine-ts` (ADR 0018: TypeScript is the engine; the Rust
  sources in `docs/research/` are the read-only reference). Engine coding rules: convention §11.6.
- View-only: no write/save API anywhere. Documents are hostile input: limits, typed errors, no fetching.
- No `null`, no `any`, no `console.*`, no TS `enum`, named exports, `.js` relative imports, JSDoc on exports.
- Inline step comments in every function (§7.1): `pnpm check:comments`.
- Before finishing: `pnpm check` (typecheck, lint, boundaries, comments, trace) and `pnpm test`.
- Mobile (`apps/mobile`, `packages/ui-native`): bare React Native, **no Expo**; read `docs/mobile/convention.md`. Metro consumes built `dist/`, so run
  `pnpm typecheck` after editing a package. iOS end-to-end: `pnpm --filter @viewdocs/mobile start:e2e`, then `e2e:ios:debug` (Detox, ADR 0028).
- VS Code (`apps/vscode`, the "Doc Viewer" extension, id `DocViewer`): read `docs/vscode/convention.md`. The engine runs only in the worker, never on the
  extension host thread. Suites run the built `dist/`, so run `pnpm vscode:build` first; then `pnpm vscode:test:integration` and `pnpm vscode:e2e` (ADR 0029).
- Commits: Conventional Commits, **no co-author or AI trailers** (§17.1).
