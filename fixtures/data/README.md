# Real v1.0 data

`v1.0/dev/settings.json` was written by v1.0.0 itself: `VIEWDOCS_SRC=<v1.0 worktree> node fixtures/data/settings.mjs`
(run with `--e2e` and an empty `VIEWDOCS_DATA_DIR`; the owner's own data folder is never opened).

- Changed: layout, paper, markup, field codes, gridlines, status bar, theme, sidebar. Six files opened (recents).
- Not changed: `zoom` (v1.0 keeps it per open document and never saves it), `showFormulas` (no control in the UI).
- `recents` paths are temporary folders under `/private/tmp`.
- `v1.0/packaged/` is empty: no installed v1.0 app on this machine (`/Applications/ViewDocs.app` absent).

Data folder paths (macOS): packaged app `~/Library/Application Support/ViewDocs`; dev run
`~/Library/Application Support/@viewdocs/desktop` (Electron `userData` = the app name).
