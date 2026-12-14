# P10 · Hardening and release v2.0.0

**Goal:** v2 is at least as fast and as safe with hostile files as v1.0, installs over it on 3 OSes, and keeps the
settings and recents.

**Paths:** `$SRC` paths are from the repo root.

## Steps

### P10-01 · Performance budgets vs `$SRC` benches

Port from: `apps/desktop/e2e/{startup,calls,perf,interact,show-fps}.mjs` · Target: `xtask/src/perf.rs`

**Implement**
1. `cargo xtask perf` (release build, same fixtures and steps as `$SRC`): `startup`, `calls` (1× and retina), `perf`
   (177 pages, 200,000 rows), `interact`, `show`.
2. Record `$SRC` numbers on `win-ref` and `linux-ref` with the `$SRC` worktree.

**Test** · `cargo xtask perf --repeat 5` on each OS
1. The perf run.

**Evaluate**
1. Each median ≤ `$SRC` on the same machine and within its §16 budget; a table with both numbers in the record.

### P10-02 · Soak and long soak

Port from: `apps/desktop/e2e/{soak,long-soak}.mjs` · Target: `xtask/src/soak.rs`

**Implement**
1. `cargo xtask soak`: open the photo documents, scroll, close, hide; record memory of both processes, textures, engine
   handles, threads, open files.

**Test** · `cargo xtask soak --minutes 120`
1. The soak run.

**Evaluate**
1. After recovery each process is within +10 % of its first idle phase; handles back to 0; idle phases draw 0 frames.

### P10-03 · Fuzz every reader

Port from: convention §11.2 · Target: `engine/fuzz/`, `xtask/src/fuzz.rs`

**Implement**
1. `cargo fuzz` targets seeded from `fixtures/corpus`: zip, CFB, XML, images, fonts, docx, doc, rtf, odt, html, md, txt,
   pptx, xlsx, xlsb, xls, ods, csv, pdf (syntax, content, fonts), vector, design, kiwi.

**Test** · `cargo xtask fuzz --time 1800` per target
1. Each finding gets a corpus file and a regression test in its engine crate.

**Evaluate**
1. No panic, no hang, no allocation over its limit over the full time.

### P10-04 · Security and privacy review

Port from: `docs/convention.md` §11, §13; RULES §2; ARCHITECTURE §12 · Target: tests where a gap is found

**Implement**
1. Check each item: no write path; no path in the engine; link policy; nothing fetched or run; passwords; logs (grep a
   full E2E log for corpus text, file names and passwords); no `vd-control` in release; `cargo deny`; `ATTRIBUTION.md`;
   licence notices of code copied from `$REF`.
2. Each gap: a failing test first, then the fix.

**Test** · `cargo deny check` + the new tests
1. One test per gap found.

**Evaluate**
1. Each check has its command and output in the record; 0 open high findings.

### P10-05 · Installers, signing, notarization, file associations

Port from: `apps/desktop/scripts/package.mjs` · Target: `xtask/src/dist.rs`, packaging config

**Implement**
1. `cargo xtask dist`: macOS `.dmg` + `.zip` (arm64, x64, signed, notarized); Windows NSIS (per user, choose the folder,
   signed); Linux AppImage + `.deb`.
2. App id, product name and executable as v1; file associations from the format table: **all 6 kinds** except txt, md,
   html, htm, csv, tsv; version from one place (`$SRC` ships `0.0.0`).
3. Builds are local, as `pnpm dist` is today; a release workflow is the owner's choice.

**Test** · `cargo xtask e2e --spec packaged_app` on each installer
1. Write spec `packaged_app`: the name; a double-clicked `.docx` and `.pdf` open.

**Evaluate**
1. `packaged_app` passes on 3 OSes.
2. Installing over v1.0 replaces it (one entry in the list of installed apps).
3. `spctl -a -vv` accepts the app. The owner holds the keys: without the owner this row is a gap.

### P10-06 · Data continuity with a real v1.0 on 3 OSes

Port from: `fixtures/data/v1.0/` · Target: `apps/viewdocs/tests/e2e/data_continuity.rs`

**Implement**
1. A scripted run per OS, with a throwaway user account: install the real v1.0 → set every preference, open files →
   quit → install v2.

**Test** · `cargo xtask e2e --spec data_continuity` on each OS
1. Write: everything is there in v2; change one of each; start v1.0 again → it still reads them.

**Evaluate**
1. 3/3 OSes pass, with the `settings.json` before and after in the record.

### P10-07 · Release candidate, merge, tag v2.0.0

Port from: — · Target: `rust_migrate` → `main`

**Implement**
1. On one commit: `cargo xtask ci`, `oracle`, full E2E on 3 OSes, `perf`, `soak`, data continuity.
2. Delete `spikes/`; merge to `main`; tag `v2.0.0` (owner approval first). `apps/desktop`, `apps/mobile`, `apps/vscode`
   and `packages/` stay (README D10).

**Test** · everything above, on the tagged commit
1. `pnpm check && pnpm test` on the merged `main`.

**Evaluate**
1. `STATUS.md` all `CLOSED`; every README §5 row ported; every §4 difference approved.
2. The owner approves; release files published.

## Phase gate

- [ ] Faster than or equal to v1.0 in every metric on 3 OSes; the soak is flat; fuzzing is clean; the review is closed.
- [ ] v1.0 → v2.0.0 keeps settings and recents on 3 OSes. Tag `v2.0.0` exists.
