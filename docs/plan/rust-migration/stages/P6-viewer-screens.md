# P6 · Viewer screens (macOS)

**Goal:** every document screen of `$SRC` works in the Rust app and passes the `$SRC` E2E cases of its area.

**Paths:** `$SRC` UI paths are under `packages/ui-dom/src/`; E2E specs are `apps/desktop/e2e/specs/<spec>.spec.mjs`.
Every step follows recipe `R:ui`. A `--grep` below must select exactly the cases `plan.py cases <step>` lists: Evaluate
checks the count.

## Steps

### P6-01 · Paged screen (Word)

Port from: `screens/{word-screen,paged-chrome,chrome}.tsx`, `screens/use-paged.ts`, `viewers/{paged-viewer,page-frame}.tsx`
· Target: `features/domain/{view,render}/src/ui/`

**Implement**
1. Real page pixels; pager and page box; status bar; arrow keys scroll.
2. Thumbnails (the current one follows the scroll; a click jumps); Go to (Cmd/Ctrl+G).
3. Zoom: buttons, presets, fit modes, shortcuts, Ctrl+wheel, 10 %–800 %; sharp tiles at high zoom.
4. Mixed page sizes, paper colours, layouts, properties dialog, sidebar (F4) and status bar toggles.

**Test** · `cargo xtask e2e --spec 02-word --grep "F-DESK-(2[0-489]|3[15-9])"`
1. Port `02-word` cases 1–5, 9, 10, 12, 16–20 (**13**).

**Evaluate**
1. Test command with `--repeat 3` → 13/13 each run.

### P6-02 · Outline, links, text selection + copy, markup and field codes

Port from: `components/sidebar.tsx`, `screens/links.ts`, `viewers/text-layer.tsx` · Target:
`features/domain/{outline,links,selection}/src/ui/`

**Implement**
1. Outline panel: levels, collapse, follows the page, jumps.
2. Links: web and mail ask first; scripts and files are blocked with a message; internal links navigate.
3. Text selection with the pointer and copy; AccessKit text of the mounted pages.
4. Markup and field-code switches.

**Test** · `cargo xtask e2e --spec 02-word --grep "F-DESK-3[0234]"`
1. Port `02-word` cases 11, 13, 14, 15 (**4**).

**Evaluate**
1. Test command with `--repeat 3` → 4/4.
2. A `javascript:` link launches nothing (the fake launcher records 0 calls).

### P6-03 · Find bar

Port from: find bar in `components/bars.tsx`, `screens/use-search-handoff.ts` · Target: `features/domain/find/src/ui/`

**Implement**
1. Every match marked, the current one in orange; Enter and Shift+Enter step and wrap; scroll to the match.
2. Match case; "no results" in words; closing clears the marks.

**Test** · `cargo xtask e2e --spec 02-word --grep "F-DESK-2[567]"`
1. Port `02-word` cases 6, 7, 8 (**3**).

**Evaluate**
1. Test command with `--repeat 3` → 3/3.

### P6-04 · PDF, vector and design screens

Port from: `screens/{pdf,vector,design}-screen.tsx` · Target: `features/domain/view/src/ui/`

**Implement**
1. The three kinds on the paged screen; the More menu without markup and field codes; properties per kind.
2. Password PDF; repaired PDF notice; damaged and too-new files; routing by content; formats on the home screen.

**Test** · `cargo xtask e2e --spec 10-pdf --spec 11-vector --spec 12-design`
1. Port E2E `10-pdf` 16, `11-vector` 13, `12-design` 14 (**43**); unit `pdf` 6, `design` 5, `vector` 5 (**16**) as
   view-model tests.

**Evaluate**
1. Test command with `--repeat 3` → 43/43.
2. `cargo xtask e2e --spec 02-word --repeat 3` → 20/20 (P6-01…P6-03 together complete the spec).

### P6-05 · Sheet screen + grid painter

Port from: `screens/sheet-screen.tsx`, `viewers/{sheet-viewer.tsx,sheet-painter.ts,object-images.ts}` · Target:
`features/domain/sheet/src/ui/`

**Implement**
1. Grid painter: fills, borders, overflow, `#####`, conditional formats, sparklines, charts, pictures, merges, frozen
   panes, gridlines; headings.
2. Cell bar with the read-only formula field; selection with address and quick stats; keys; Go to.
3. Sheet tabs (hidden in italics); sheet list (F4); zoom; find with the selection following.
4. Cell links; notes on hover; copy as TSV; recalculation on request.

**Test** · `cargo xtask e2e --spec 03-sheet`
1. Port E2E `03-sheet` **17**; unit `painter` 6, `object-images` 2 (**8**).
2. Write: scrolling 200,000 rows makes no engine call on the paint path (`app.metrics` render-request count).

**Evaluate**
1. Test command with `--repeat 3` → 17/17.
2. The engine-call test passes.

### P6-06 · Slides screen, slide grid, notes, slide show, media

Port from: `screens/slides-screen.tsx`, `viewers/{slideshow-screen,slide-media}.tsx`, `components/slideshow-parts.tsx` ·
Target: `features/domain/slide-show/src/ui/`

**Implement**
1. Slides screen: fitted slide, thumbnails (hidden slide marked), pager and keys, speaker notes (N), slide grid (G),
   find, zoom, links.
2. Slide show: full screen, frames from the engine, click steps, every advance and retreat key, Escape, F5, fading
   controls, stored advance times.
3. Slide media per README D9: a poster and a play button that opens a temp copy in the system player; the copy is
   deleted when the slide changes or the document closes.

**Test** · `cargo xtask e2e --spec 04-slides`
1. Port E2E `04-slides` **13**; unit `slide-media` **1**.
2. Write: the temp media copy is gone after the slide changes and after close.

**Evaluate**
1. Test command with `--repeat 3` → 13/13.
2. The media test passes. D9 must be approved in README §4 before this step closes (else: gap).

### P6-07 · Document tabs

Port from: `components/document-tabs.tsx` · Target: `features/domain/documents/src/ui/tabs.rs`

**Implement**
1. One tab per open file in a 48 px strip; click, arrows and Cmd/Ctrl+Tab with wrap.
2. `+` and Cmd/Ctrl+T open the picker; closing rules; a spinner tab while opening; a dot when the file changed.
3. The strip scrolls inside itself at phone width.

**Test** · `cargo xtask e2e --spec 13-tabs`
1. Port E2E `13-tabs` **6**.

**Evaluate**
1. Test command with `--repeat 3` → 6/6.

### P6-08 · Search palette, outline filter, home filter

Port from: `components/command-palette.tsx`, `logic/palette.ts` · Target: `features/domain/search/src/ui/`

**Implement**
1. Palette (Cmd/Ctrl+K); search over open documents (Cmd/Ctrl+Shift+F) with excerpts.
2. A chosen hit opens at its place with the find bar on the word; did-you-mean.
3. Outline filter; home filter; the palette in both themes and at phone width.

**Test** · `cargo xtask e2e --spec 15-search`
1. Port E2E `15-search` **8**; unit `search-app` **8**.

**Evaluate**
1. Test command with `--repeat 3` → 8/8. (Its palette images are compared in P8.)

## Phase gate

- [ ] `plan.py cases` of P6-01…P6-08 all ported; 107 E2E cases green 3 times in a row on `mac-primary`.
- [ ] CI on 3 OSes (README Q2).
