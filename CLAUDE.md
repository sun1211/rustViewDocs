# Agent quick reference (ViewDocs)

Read `docs/convention.md` (rules) and `docs/architect.md` (design) before changing code. Short version:

- All non-UI, non-engine logic lives in `@viewdocs/core` (layers: domain → formats → features → services → stores).
- Office parsing happens only in the engine `@viewdocs/engine-ts` (ADR 0018: TypeScript is the engine; the Rust
  sources in `docs/research/` are the read-only reference). Engine coding rules: convention §11.6.
- View-only: no write/save API anywhere. Documents are hostile input: limits, typed errors, no fetching.
- No `null`, no `any`, no `console.*`, no TS `enum`, named exports, `.js` relative imports, JSDoc on exports.
- Inline step comments in every function (§7.1): `pnpm check:comments`.
- Before finishing: `pnpm check` (typecheck, lint, boundaries, comments, trace) and `pnpm test`.
- Commits: Conventional Commits, **no co-author or AI trailers** (§17.1).
