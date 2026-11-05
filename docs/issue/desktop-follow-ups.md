# Desktop follow-ups

What the desktop round (plan `desktop-app-plan.md`) did not do, or did with a named gap. Status values as in
`porting-follow-ups.md`: **open**, **partial**, **verify**.

| § | Area | Status | Gap | Suggested next step |
|---|---|---|---|---|
| 1 | Packaging and file associations | open | `electron-builder.yml` is not present and no installer was built; "open with" works through launch arguments and macOS `open-file` but no OS registration exists | add electron-builder with document types (Info.plist, NSIS file types, `.desktop` MIME), sign on release tags |
| 2 | Print and PDF of the view | open | capability `print` is "none"; no `Printer` adapter | Phase 7: `PrintService` over `RenderService`, `webContents.print` |
| 3 | Presenter view | open | capability `slides.presenter` is "none"; core already returns notes, next slide and elapsed time (`showPresenter`) | second window with notes and next slide |
| 4 | System fonts | open | only the bundled OFL pack is registered (`fonts.system` is "none"); documents using other fonts show "n fonts replaced" | register `NodeFontProvider` families the document asks for (spike S4) |
| 5 | Multiple windows | open | one window; several documents can be open and are switched from the file properties dialog | window per document or a tab strip (design has none, so an ADR) |
| 6 | Touch gestures | partial | Ctrl+wheel and trackpad pinch zoom; touch pinch and swipe are not wired | pointer-event pinch in `PagedViewer` for the phone layout |
| 7 | Engine crash UX | partial | the window reloads after the engine process restarts, losing open documents silently | show a toast ("The viewer restarted") and reopen the documents from recents |
| 8 | Update check | open | no update feed (architect §3.2); `VIEWDOCS_NO_UPDATE_CHECK` is not needed yet | electron-updater when packaging lands |
| 9 | Visual baselines | partial | pixel baselines (`apps/desktop/e2e/visual/baselines/darwin/`, 42 scenes, most in light and dark, compared by pixelmatch with a 0.4 % tolerance) exist for macOS only; UI text depends on the system font, so each platform needs its own set | run `node e2e/run.mjs --spec=08 --update-baselines` on Windows and Linux, review the images, commit them, and run the suite on those systems in CI |
| 10 | Accessibility | partial | pages have a text layer, controls have names and roles, dialogs are `role="dialog"`; the sheet canvas exposes only a labelled grid role (cells are not mirrored into the DOM) | mirror the visible cell window into a hidden `role="grid"` |
| 11 | Hostile corpus through the UI | verify | the engine's hostile corpus runs against the engine; the UI suite opens a damaged, an empty, a renamed, a legacy binary and an encrypted file, and enforces size limits | add crafted zip bombs and deeply nested files to the end-to-end suite |
| 12 | Text layer fidelity | partial | span widths are stretched to the engine's run widths; vertical text and rotated runs are positioned unrotated | use the run's rotation when the engine reports it |
| 13 | Sheet painter | partial | no rich text runs inside a cell, no cell icons from conditional formats, charts are drawn from the SVG of the engine's drawing | port `CfLook.icon` sets as small vector glyphs |
| 14 | Wording for a damaged file | open | a `.docx` that is not a ZIP shows "This file type can't be opened (.docx)" because detection fails before any reader runs; "damaged" would describe it better | map "detection failed on a file with a known extension" to the `damaged` message |
| 15 | OS full screen in tests | verify | on the macOS test machine the real full-screen transition injected Escape key presses, which ended a slide show by itself; the end-to-end suite replaces the window's full-screen switch with a recorder and checks what the app asks for | try real full screen with a person at the keyboard on macOS, Windows and Linux; if Escape really arrives, ignore keys for the length of the transition |
| 16 | Auto theme in tests | verify | in the Electron test environment changing `nativeTheme.themeSource` did not flip the page's `prefers-color-scheme`; the suite emulates the system scheme with `page.emulateMedia` | confirm on real systems that Auto follows a live OS switch |
| 17 | Visual review gate | open | `--update-baselines` accepts whatever is on screen; a reviewer must look at the images | add a CI job that fails when baselines change without a reviewer-approved label |
| 18 | Performance | partial | open, load and display were tuned (page render −70 %, long-document open −85 %, thumbnails no longer hold up the page); what is left (sheet streaming and lazy sheets, retina bitmap cost, parallel drawing, code cache, cancellation, engine restart back-off) is listed with its data | see `desktop-performance.md` §5 |
