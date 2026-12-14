# P2 · Engine: Word, Slides, Sheet (headless, any machine)

**Goal:** `vd-engine-office` reads, lays out and draws the Office kinds exactly like `$SRC`. P2-01 comes first and is
small on purpose: with it, P4-08 can run a real engine process and P5-07 can show a real page.

**Paths:** `$SRC` paths are under `packages/engine-ts/`. The TS folders import each other (Word and Sheet use the Slides
themes, shapes and charts), so the steps follow the imports, not the folders. Every step follows recipe `R:engine`.

```
P2-01 Word layout + .txt ─┬─► P2-05 doc rtf odt html md
P2-02 themes, shapes, ────┼─► P2-03 docx ─► P2-04 Word drawing
      charts              ├─► P2-06 Slides
                          └─► P2-07 Sheet readers ─► P2-08 Sheet objects + formulas
```

## Steps

### P2-01 · `RustEngine` shell; Word model, layout, `WordHandle`; `.txt` files

Port from: `src/engine.ts`, `src/word/{model,layout,numfmt,hyphenate,hyphen-patterns,symbol-fonts,handle}.ts`,
`src/formats/{text,decode-text,odf-units}.ts` · Target: `engine/engine/`, `engine/office/src/{word,formats}/`

**Implement**
1. `vd-engine`: `RustEngine` with `detect`, `open`, `register_fonts`, one dispatch arm per finished reader; every other
   format returns `UnsupportedFormat`. Each later reader step adds its arm.
2. Word model and layout: pagination, tables, columns, notes, floats, wrap, hyphenation; symbol fonts.
3. `WordHandle`: sizes, render, tiles, hit test, selection, runs, text, find, outline, links, views, paper; stubs for
   shapes and math.
4. `.txt` with `decode-text` (BOM, UTF-16, Windows-1252) and `odf-units`.

**Test** · `cargo nextest run -p vd-engine -p vd-engine-office`
1. No `$SRC` case is owned here (0); write instead:
2. `oracle_text`: every `.txt` corpus file.
3. One layout test per layout feature from a hand-built model (table over a page break, two columns, a footnote).
4. Edges: a page of 0 size; a table nested past the limit.

**Evaluate**
1. Test command → pass; `oracle_text` within the D5 bar.
2. An unsupported format returns `UnsupportedFormat`, not a panic.

### P2-02 · Drawing core: themes, preset shapes, shape rendering, charts

Port from: `src/slides/{theme,shapes}.ts`, the drawing part of `src/slides/render.ts`, `src/chart/chart.ts` · Target:
`engine/office/src/{drawing,chart}/`

**Implement**
1. Themes and colours; preset shapes.
2. The shape-tree renderer with SmartArt drawings.
3. Charts: chart XML → drawing primitives. (No Slides reader yet: P2-06.)

**Test** · `cargo nextest run -p vd-engine-office -E 'test(drawing) | test(chart)'`
1. Port `slides-extra` cases 1, 2 (**2**).
2. Write: every preset shape closes its path; a chart with 0 series, with NaN values, and over the point limit.

**Evaluate**
1. Test command → pass.

### P2-03 · `.docx` reader

Port from: `src/word/docx.ts`, `src/word/open.ts` · Target: `engine/office/src/word/docx.rs`

**Implement**
1. `.docx .docm .dotx .dotm`: styles, numbering, sections, headers/footers, notes, comments, tracked changes, fields.
2. Pictures, floating tables, embedded fonts, right-to-left text.
3. Add the dispatch arm.

**Test** · `cargo nextest run -p vd-engine-office -E 'test(word)'`
1. Port the 45 listed cases (`word` 12, `word-view` 13, `word-view2` 10, `word-decor` 4, `word-extra` 3, `bidi` 1,
   `fonts-embedded` 1, `hostile` 1).
2. Write: an unknown field code is shown as `$SRC` shows it; a missing styles part; a relationship that points outside
   the package.
3. Write `oracle_word` for the docx corpus files without drawings.

**Evaluate**
1. Test command → pass; `oracle_word` passes for the files of item 3 (listed in the Handoff).

### P2-04 · Word drawing

Port from: `src/word/{shapes,vml,vml-path,math}.ts`, the drawing parts of `docx.ts` and `layout.ts` · Target:
`engine/office/src/word/`

**Implement**
1. Text boxes, DrawingML and VML shapes, groups, wrap around floats.
2. Charts and SmartArt in documents, watermarks.
3. OMML math; EMF/WMF pictures.

**Test** · `cargo nextest run -p vd-engine-office -E 'test(word)'`
1. Port the 45 listed cases (`word-shapes` 17, `word-view` 6, `word-vector` 5, `word-math` 4, `word-view2` 4,
   `jpeg-reduced` 3, `metafile` 2, `picture-cache` 2, `word-decor` 1, `perf-equivalence` 1).
2. Write: nested text boxes past the limit; a group with 10,000 children.
3. Extend `oracle_word` to **every** docx corpus file.

**Evaluate**
1. Test command → pass; `oracle_word` passes for every docx file, the 12-megapixel photo report included.

### P2-05 · Other Word inputs: doc, rtf, odt, html, md

Port from: `src/formats/{doc,doc-pictures,rtf,odt,html,markdown,inline-builder}.ts` · Target:
`engine/office/src/formats/`

**Implement**
1. Legacy `.doc/.dot`: text, styles, pictures, encryption.
2. `.rtf`, `.odt`, `.html` (drawn by the engine, never a browser), `.md`; each produces the Word model.
3. Add the dispatch arms.

**Test** · `cargo nextest run -p vd-engine-office -E 'test(formats)'`
1. Port `legacy` cases 2–5, `formats` cases 1–5, 7–9 (**12**).
2. Write: `.html` with `<script>` and `<img src="http…">`: nothing runs, nothing is fetched; `.rtf` nested past the limit.
3. Extend `oracle_word` to every `.doc .dot .rtf .odt .html .md` corpus file.

**Evaluate**
1. Test command → pass; `oracle_word` passes for those files.

### P2-06 · Slides

Port from: `src/slides/{deck,handle,anim,morph,motion,transition3d}.ts`, the rest of `render.ts` · Target:
`engine/office/src/slides/`

**Implement**
1. `.pptx .ppsx .potx` reader.
2. `SlidesHandle`: info, render, links, hit test, runs, find, outline, media items, show controller with `frame(t)`.
3. Shadows, glow, reflections; animations, transitions incl. 3-D, morph, motion paths.

**Test** · `cargo nextest run -p vd-engine-office -E 'test(slides)'`
1. Port the 33 listed cases (`slides-effects` 19, `slides` 7, `perf-equivalence` 2, and 1 each of `fonts-embedded`,
   `jpeg-reduced`, `metafile`, `picture-cache`, `slides-extra`).
2. Write: an encrypted `.pptx` opens with its password and gives `NeedsPassword` without one (`$SRC` behaviour; its
   `architect.md` says otherwise); a deck with 0 slides; a cyclic animation trigger.
3. Write `oracle_slides` for every deck, `show.json` included.

**Evaluate**
1. Test command → pass; `oracle_slides` passes.

### P2-07 · Sheet readers

Port from: `src/sheet/{open,xlsx,xlsb,xls,ods,csv,model,geometry,numfmt,handle}.ts` · Target: `engine/office/src/sheet/`

**Implement**
1. `.xlsx .xlsm .xlsb .xls .ods .csv .tsv` readers (streaming, lazy sheets, encryption).
2. Model, geometry, number formats.
3. `SheetHandle`: sheets, styles, geometry, windows, cell info, find. (Conditional formats are P2-08's: `cf.ts` runs the
   formula engine.)

**Test** · `cargo nextest run -p vd-engine-office -E 'test(sheet) | test(numfmt)'`
1. Port the 61 listed cases (`numfmt` 45, `sheet-lazy` 5, `sheet-streaming` 5, `sheet` 4, `legacy` 2).
2. Write: a window over the cell limit; a reference past XFD1048576; a shared-string index out of range; a
   200,000-row CSV under the memory limit.
3. Write `oracle_sheet` for geometry and cells of every file without conditional formats.

**Evaluate**
1. Test command → pass; `oracle_sheet` passes for those files (the rest listed in the Handoff).

### P2-08 · Formula engine, conditional formats, sheet objects

Port from: `src/sheet/{cf,shapes,metafile-draw}.ts`, `src/sheet/formula/*` · Target: `engine/office/src/sheet/`

**Implement**
1. The formula engine for optional recalculation: nesting, range and spill limits, the fixed "today".
2. Conditional formats.
3. Sheet charts, pictures, shapes, notes, links, sparklines, metafiles.

**Test** · `cargo nextest run -p vd-engine-office`
1. Port the 63 listed cases (`formula` 44, `sheet-shapes` 12, `sheet-legacy` 3, `sheet` 3, `sheet-lazy` 1).
2. Write: nesting limit and limit + 1; a circular reference (same result as `$SRC`); recalculation stopped by its
   deadline.
3. Extend `oracle_sheet` to every sheet corpus file, `objects` and recalculated cells included.

**Evaluate**
1. Test command → all pass; `oracle_sheet` passes for every sheet file.
2. The worst 10 Office files with their pixel % are in the record.

## Phase gate

- [ ] `plan.py cases` of P2-01…P2-08 all ported and passing (261).
- [ ] `oracle_text`, `oracle_word`, `oracle_slides`, `oracle_sheet` pass for every Office corpus file.
- [ ] CI on 3 OSes (README Q2).
