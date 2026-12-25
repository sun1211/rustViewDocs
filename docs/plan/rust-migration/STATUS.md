# Status board

Edit only with `python3 docs/plan/rust-migration/tools/plan.py start|set`. `plan.py next` prints what can start. How a
step is done: [`WORKFLOW.md`](WORKFLOW.md).

- **Status:** `TODO` · `IN-PROGRESS` · `CLOSED <commit>` · `GAP <first failing row>` (stopped; waiting for the owner).
- **Runs on:** `any` = no display needed · `desktop` = Windows, macOS or Linux, whichever is there, with a display ·
  `mac` / `win` / `linux` = only that OS, with a display · `owner` = a person. `plan.py next` lists first what this OS can do.
- **Risk:** S / M / L. Sets the Evaluate red-check scope (WORKFLOW E5): S and M ≥ 5 new tests; L every new test plus
  `cargo mutants`.
- **Reads:** what `plan.py brief` prints. `A7.4` = ARCHITECTURE §7.4 · `B:view` = its Appendix B row · `R:ui` =
  `stages/RECIPES.md`.

| Step | Title | Runs on | Risk | Depends on | Reads | Status |
|---|---|---|---|---|---|---|
| P0-01 | Branch, plan committed, workspace, crate skeletons, `xtask`, CI on 3 OSes | any | M | — | A5 AA | CLOSED 67a4349 |
| P0-02 | Spike A: engine process, bitmap channel (pipe or shared memory), kill, restart | mac | M | P0-01 | A10 | CLOSED f54df03 |
| P0-03 | Spike B: pixel-exact textures at 1×, 2×, 1.5×; smooth scrolling; tiles | mac | M | P0-01 | A9.3 | CLOSED 2a4a6e7 |
| P0-04 | Spike C: fonts + raster + scene draw like `$SRC` (oracle bar, maths crate, speed) | any | M | P0-01, P0-07 | A17.3 R:engine | CLOSED 94b5e30 |
| P0-05 | Spike D: control channel drives egui by `$SRC` test ids, reads pixels, drops files | mac | M | P0-01 | A17.4 | CLOSED 4942b5e |
| P0-06 | `$SRC` baselines: perf numbers, real v1.0 settings, data folder, E2E run | mac | M | P0-01 | A13 A16 | CLOSED 767a1b4 |
| P0-07 | Corpus and oracle export | mac | M | P0-01 | A17.3 | CLOSED 21406a1 |
| P0-08 | Spike E: look and footprint of an `egui` shell against the design | mac | M | P0-01, P0-06 | A16 A21 | CLOSED 25e42fe |
| P1-01 | Contracts, `engine-base` scene types + JS number helpers, test-support | any | M | P0-04 | A5 A7.1 A17.3 R:engine | CLOSED 8ad4db2 |
| P1-02 | Package: bounded XML, OPC/ZIP with limits, CFB | any | M | P1-01, P4-01 | A5.4 R:engine | CLOSED 2575d99 |
| P1-03 | Crypto: hashes, AES, ECMA-376 Agile/Standard, legacy RC4/XOR | any | S | P1-02 | A5.4 R:engine | CLOSED 503664f |
| P1-04 | Images: PNG, JPEG (baseline, progressive, reduced), GIF, BMP, metafiles | any | M | P1-01 | A5.4 A17.3 R:engine | CLOSED ead12e0 |
| P1-05 | Fonts: TrueType, font db, substitution, measurement, bidi; the font pack | any | M | P1-01 | A5.4 R:engine | CLOSED ff9cf20 |
| P1-06 | Raster, scene, paper themes, picture cache | any | M | P1-04, P1-05, P4-01 | A5.4 A17.3 R:engine | CLOSED 2f1411d |
| P1-07 | Foundation hostile suite + proptest no-panic | any | S | P1-03, P1-06 | A12 R:engine | CLOSED 22984fc |
| P2-01 | `RustEngine` shell; Word model, layout, `WordHandle`; `.txt` files | any | M | P1-06 | A5.4 A7.1 A17.3 R:engine | CLOSED 743557b |
| P2-02 | Drawing core: themes, preset shapes, shape rendering, charts | any | M | P1-02, P1-06 | A5.4 A17.3 R:engine | CLOSED e329710 |
| P2-03 | `.docx` reader: styles, numbering, sections, tables, notes, fields, pictures | any | M | P2-01, P2-02 | A5.4 A17.3 R:engine | CLOSED 799111b |
| P2-04 | Word drawing: text boxes, shapes, VML, math, charts, watermarks | any | M | P2-03 | A5.4 A17.3 R:engine | CLOSED e0271f1 |
| P2-05 | Other Word inputs: doc, rtf, odt, html, md | any | M | P2-01, P1-03 | A5.4 A12 A17.3 R:engine | CLOSED 747bd2f |
| P2-06 | Slides: pptx reader, renderer, effects, animations, show, media items | any | M | P2-01, P2-02, P1-03 | A5.4 A7.1 A17.3 R:engine | CLOSED 59a7bfb |
| P2-07 | Sheet readers: xlsx, xlsb, xls, ods, csv; number formats; lazy windows | any | M | P2-01, P2-02, P1-03 | A5.4 A7.1 A17.3 R:engine | CLOSED 4b4e180 |
| P2-08 | Formula engine, conditional formats, sheet objects (charts, images, shapes, notes) | any | M | P2-07 | A5.4 A17.3 R:engine | CLOSED 9357234 |
| P3-01 | PDF syntax, repair, filters, CCITT, security | any | M | P2-01, P1-03 | A5.4 A7.1 R:engine | CLOSED a0b56da |
| P3-02 | PDF font programs: CFF, Type 1, CMaps, encodings | any | S | P1-05, P3-01 | A5.4 R:engine | CLOSED ec38bc2 |
| P3-03 | PDF render: interpreter, colour, images, shadings, display list, rasteriser | any | M | P3-02 | A5.4 A12 A17.3 R:engine | CLOSED 643bb4c |
| P3-04 | PDF text, find, outline, links, hostile files | any | M | P3-03 | A5.4 A12 A17.3 R:engine | CLOSED 41a3c9f |
| P3-05 | Vector (VectorCraft) | any | M | P3-03 | A5.4 A17.3 R:engine | CLOSED acb1247 |
| P3-06 | Design (FigCraft) | any | M | P3-05 | A5.4 A17.3 R:engine | CLOSED 30ebd1e |
| P3-07 | Figma `.fig`: container, kiwi, scene | any | M | P3-06 | A5.4 A12 A17.3 R:engine | CLOSED 613fb95 |
| P3-08 | Whole engine: every kind, contract suite (in process and engine process), full oracle, `vd-dev` | any | M | P1-07, P2-04, P2-05, P2-06, P2-08, P3-04, P3-07, P4-08 | A5.4 A7.1 A17.3 | CLOSED b9d0645 |
| P3-09 | Engine performance vs `$SRC` | desktop | M | P3-08, P0-06 | A16 | GAP row 1: every phase is at least as fast as v1.0 on Windows, a Mac was not measured (owner) |
| P4-01 | `doc-rules`, `formats`, `redact` | any | S | P1-01 | A5.3 A13 | CLOSED f5c0c09 |
| P4-02 | `paged-view` + `grid-view` | any | S | P4-01 | A5.3 A9.3 A9.4 | CLOSED b430ed0 |
| P4-03 | `search` library | any | S | P4-01 | A5.3 | CLOSED c647791 |
| P4-04 | `viewer-model`: outline, show rules, tabs, notifications, keymap, palette, menus | any | S | P4-02, P4-03 | A5.3 A14 | CLOSED 1d23479 |
| P4-05 | Kernel + test kernel harness | any | L | P4-06 | A6 A7.1 A7.2 A8 A10 A20 | CLOSED 845a4de |
| P4-06 | Platform: traits + fakes; files, settings store, fonts, paths, log, child process | any | M | P4-01, P0-06 | A7.4 A13 R:platform | CLOSED a21981d |
| P4-07 | Platform: macOS watcher, power, theme, clipboard, dialogs, menu, links, single instance | mac | M | P4-06 | A7.4 R:platform | TODO |
| P4-08 | `ipc`, engine-host mode, `engine` feature (supervision, fonts, memory release) | any | L | P2-01, P4-04, P4-05, P0-02 | A7.1 A7.4 A10 A11 A12 B:engine R:service | CLOSED 450154a |
| P4-09 | Core features: settings, recents, interaction, notifications | any | M | P4-04, P4-05 | A13 A14 B:settings,recents,interaction,notifications R:service | CLOSED 8b536ba |
| P4-10 | `documents`: open pipeline, password, limits, warnings, reload, tabs | any | L | P4-08, P4-09 | A6 A9.2 A11 A12 B:documents R:service | CLOSED dc054a8 |
| P4-11 | `render` + `view`: queue, cache, tiles, thumbnails, zoom, memory release | any | M | P4-10, P4-02 | A9.3 A9.5 A16 B:render,view R:service | CLOSED 651c2cc |
| P4-12 | `sheet`, `selection`, `find` | any | M | P4-11, P2-07 | A9.4 A9.5 B:sheet,selection,find R:service | CLOSED fee4ab3 |
| P4-13 | `outline`, `links`, `slide-show` | any | M | P4-11, P2-06 | A9.5 A12 B:outline,links,slide-show R:service | CLOSED 3b0b74c |
| P4-14 | `search` feature: indexing, hybrid search, suggestions | any | M | P4-12, P4-13 | A10 B:search R:service | CLOSED 22858e3 |
| P5-01 | Tokens, component styles, i18n catalogs, fonts, icons, light/dark | any | M | P0-08 | A14 A21 | CLOSED 81f3dc7 |
| P5-02 | ui-kit part 1: controls, popovers, fields, menus, notifications, confirmations | win | M | P5-01 | A7.3 R:widget | CLOSED 4292ced |
| P5-03 | ui-kit part 2: bars, sidebar, tab strip, cell bar, dialogs, states, palette panel | win | M | P5-02, P4-04 | A7.3 R:widget | CLOSED 01293c2 |
| P5-04 | Texture painter, virtual page list, thumbnail list | win | M | P5-01, P0-03, P4-02 | A9.3 A16 R:widget | CLOSED ef1ae6f |
| P5-05 | Minimal shell + composition root: one window, home, one page | win | L | P4-11, P5-04, P5-02 | A7.3 A9.1 A9.6 A13 A18 | CLOSED f5bdc4e |
| P5-06 | Control channel, `e2e-client`, `xtask e2e`, fixtures, E2E report | win | M | P5-05, P0-05, P0-06 | A17.4 | CLOSED 3ea8e74 |
| P5-07 | Walking skeleton: home → open → exact page → restart → recent | win | M | P5-06 | A7.3 A9.2 A9.3 | CLOSED ca59887 |
| P5-09 | Resource harness and early visual check | win | M | P5-07, P0-08 | A16 A17.1 | CLOSED 3dc93af |
| P5-08 | Full shell: menu bar, shortcuts, modals, drops, full screen, breakpoints | win | L | P5-09, P5-03, P9-01, P4-12 | A7.3 A14 A9.6 B:shell R:widget | CLOSED 2d8ceab |
| P6-01 | Paged screen (Word): pager, thumbnails, zoom, tiles, layouts, paper, properties | win | M | P5-08, P2-04 | A7.3 A9.3 B:view,render R:ui | CLOSED a67bbe3 |
| P6-02 | Outline, links, text selection + copy, markup and field codes | win | M | P6-01, P4-13 | A7.3 A9.5 B:outline,links,selection R:ui | CLOSED bc4b3ff |
| P6-03 | Find bar | win | M | P6-01 | A7.3 B:find R:ui | CLOSED 96bc840 |
| P6-04 | PDF, vector and design screens | win | M | P6-02, P6-03, P3-04, P3-07 | A7.3 B:view R:ui | CLOSED 5db4c52 |
| P6-05 | Sheet screen + grid painter | win | M | P6-03, P2-08 | A7.3 A9.4 B:sheet R:ui | CLOSED 93d0016 |
| P6-06 | Slides screen, slide grid, notes, slide show, media | win | M | P6-03, P4-13 | A7.3 A9.5 B:slide-show R:ui | CLOSED 7a82ed1 |
| P6-07 | Document tabs | win | M | P6-04, P6-05, P6-06 | A7.3 B:documents R:ui | CLOSED 9524d60 |
| P6-08 | Search palette, outline filter, home filter | win | M | P6-07, P4-14 | A7.3 B:search R:ui | CLOSED cd308ce |
| P7-01 | Home, open, drops, routing, title, recents, menu, launch arguments, single instance | win | M | P6-08, P2-05 | A9.1 A9.2 B:documents,recents R:ui | CLOSED 893fa05 |
| P7-02 | Errors, limits, file changed, full screen, engine crash recovery | win | L | P7-01 | A9.5 A10 A11 B:engine,documents R:ui | CLOSED 92695e5 |
| P7-03 | Dialogs and notifications | win | M | P7-01 | A7.3 B:interaction,notifications R:ui | CLOSED 7b75070 |
| P7-04 | Responsive layouts, design tokens, themes, reduced motion | win | M | P7-01 | A7.3 A14 R:ui | CLOSED a8556ee |
| P7-05 | Keyboard and accessibility | win | M | P7-03, P7-04 | A7.3 A14 R:ui | CLOSED bd972eb |
| P7-06 | Pixel-exact display at 1×, 2× and fractional scales | win | M | P7-04 | A9.3 R:ui | CLOSED 3c7cfb4 |
| P7-07 | Memory release and time budgets in the app | desktop | M | P7-02, P3-09 | A9.5 A16 B:render,engine R:ui | GAP row 2: start, memory at home and idle CPU are over limits measured on a Mac; no Mac here (owner), the start on Windows goes to P10-01 |
| P8-01 | `$SRC` screenshots of every state (light, dark) | desktop | S | P0-06 | A17.1 | GAP BLOCKED: needs a Mac, none is connected; its baselines come from P5-09, which is not done |
| P8-02 | Visual parity: `08-visual` + every state | desktop | M | P8-01, P7-05, P7-06, P7-07 | A14 A17.1 | GAP the owner approved the 38 states (README L10); P8-01 and P7-07 come first and need a Mac |
| P8-03 | macOS integration: app menu, Finder open, document types, signing-ready bundle | mac | M | P7-07, P4-07 | A7.4 A13 | TODO |
| P8-04 | VoiceOver and keyboard-only pass | mac | M | P8-02 | A14 | GAP names and keyboard pass; VoiceOver has to be tried by a person on a Mac |
| P8-05 | Owner visual sign-off | owner | S | P8-03, P8-04 | — | TODO |
| P9-01 | Windows platform backends | win | L | P3-08, P4-08 | A7.4 A10 R:platform | CLOSED 65a8d54 |
| P9-02 | Linux platform backends | linux | L | P3-08, P4-08 | A7.4 A10 R:platform | CLOSED 1a259ba6 |
| P9-03 | Every E2E spec on Windows | win | M | P9-01, P8-02 | A17.4 | GAP every check passes; it depends on P8-02, which waits for P8-01 and P7-07 (Mac) |
| P9-04 | Every E2E spec on Linux | linux | M | P9-02, P8-02 | A17.4 | GAP all green on X11; on Wayland the app is not told that it is minimised (F-DESK-192); it depends on P8-02 (Mac) |
| P9-05 | Visual check on Windows and Linux | win, linux | M | P9-03, P9-04 | A17.1 | GAP Windows approved (README L10); 32 states over 3 % on Linux wait for the owner; it depends on P9-03 and P9-04 |
| P10-01 | Performance budgets vs `$SRC` benches | mac, win, linux | M | P9-05 | A16 | GAP jump to a far row 2.8 ms slower than v1.0 (OpenGL, for the quick start); idle CPU over the limit of a Mac; Mac and Linux |
| P10-02 | Soak and long soak | desktop | M | P8-05 | A16 | GAP after 2 h the app keeps 15.8 MB and the engine 7.7 MB, over the tenth allowed; Mac |
| P10-03 | Fuzz every reader | any | M | P3-08 | A12 | CLOSED 4b0398e |
| P10-04 | Security and privacy review | any | L | P9-05 | A12 | GAP every check passes; it depends on P9-05, which waits for a Mac and Linux |
| P10-05 | Installers, signing, notarization, file associations | mac, win, linux | M | P9-05, P8-05 | A13 A18 A19 | GAP the company's virus protection blocks the tool that makes the installer; signing keys and other systems: the owner |
| P10-06 | Data continuity with a real v1.0 on 3 OSes | mac, win, linux | L | P10-05 | A13 | GAP passes with v1.0 from source on Windows; with installed programs, macOS and Linux: the owner |
| P10-07 | Release candidate, merge, tag v2.0.0 | owner | L | P10-01, P10-02, P10-03, P10-04, P10-06 | — | TODO |
