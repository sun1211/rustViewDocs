# Test corpus (frozen)

Every document the v1.0 engine tests and E2E fixture scripts build; `MANIFEST.md` lists each file, its builder and the
test that used it. Made once, then never regenerated (encrypted files use random salts):

1. `VIEWDOCS_SRC=<worktree> VD_CAPTURE=<dir> npx vitest run --config fixtures/oracle/capture/vitest.config.mjs` (in the worktree)
2. `npx vite-node apps/desktop/e2e/make-fixtures.mjs <e2e>`; `make-perf-fixtures`, `make-show-fixture`, `make-indexing-fixture` `<perf>`
3. `python3 fixtures/corpus/build.py <dir> <e2e> <perf>`

Not included: files a UI test builds only in memory, and the `--photos` performance set.
