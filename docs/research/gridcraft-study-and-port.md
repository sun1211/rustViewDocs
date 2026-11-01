# GridCraft → view-only spreadsheet engine for a TypeScript stack

Source studied: `docs/research/gridcraft` (GridCraft v0.14.2, Rust 2024, MIT OR Apache-2.0, "alpha").
Target: a **view-only** workbook viewer. Core in Node/TypeScript, Electron desktop, React (TS) web, React Native mobile.

Sibling docs: [`wordcraft-study-and-port.md`](wordcraft-study-and-port.md), [`deckcraft-study-and-port.md`](deckcraft-study-and-port.md). Same team, same conventions (strict layering, wasm-safe byte-slice APIs, never-panic rules). The cross-platform strategy there (Path A: Rust engine behind a TS API; the React Native risk) applies here. **The main difference:** GridCraft has no page rasteriser. Its grid is painted by the egui UI. So in this stack the Rust core provides *data* (formatted cell text, styles, geometry, chart primitives) and the **TypeScript side draws the grid**. That is a better fit for React and React Native than bitmaps.

**How reliable this is:** GridCraft facts (crates, signatures, coupling) were read from the source. Nothing was compiled or run. Statements about Hermes, napi-rs, npm libraries and all estimates are my judgement; verify in a spike.

---

## 1. What GridCraft is

An open-source Excel-style spreadsheet in pure Rust, about 200k lines in 12 crates, 3 apps and `xtask` (`docs/architecture.md`). It reads and writes `.xlsx` (transitional and strict read), CSV/TSV, imports `.xlsb`, `.ods` and legacy `.xls` (BIFF8), opens password-encrypted workbooks (Agile and Standard encryption), has about 513 worksheet functions, a dependency-graph recalculation engine with dynamic arrays and spills, conditional formatting, charts, sparklines, pivot tables, tables, validation, comments, images and shapes. It has a 313-command editor engine, an egui UI (also on the web via WASM), a CLI and an MCP server. Stage: alpha (about 75% feature breadth by its own estimate).

The viewer pipeline:

```
bytes ─► engine::io::open_bytes ─► Workbook ─► (no recalc: cached values) ─► display data for a window of cells
 .xlsx    (sniff content, then      sheets,      Cell { value, formula, style }   numfmt::format_value → text
 .xls     xlsx::read_*)             styles       cf::look → conditional look      model::Style → font/fill/borders
 .csv                                            chart::resolve + render → Prim[]  (drawing primitives)
```

| Stage | Crate | Entry point (verified) |
|---|---|---|
| Open | `xlsx` (dispatch in `engine/src/io.rs`) | `gridcraft_xlsx::sniff(bytes) -> Format` (Xlsx, Xlsb, Ods, Xls, Csv, Encrypted, LegacyBinary…), `read_xlsx`, `read_xlsb`, `read_ods`, `read_xls`, `read_csv`, `decrypt(bytes, password)`, `check_encryption`; each reader returns `(Workbook, ReadReport { warnings, … })` |
| Model | `model`, `core` | `Workbook { sheets: Vec<Arc<Sheet>>, styles: StyleTable, theme, date_system, names, … }`; `Sheet { cells: CellStore, cols/rows: BTreeMap<u32, LineInfo>, merges, freeze, cond_formats, validations, tables, sparklines, images, charts, comments, hyperlinks … }`; `Cell { value, formula, style }` where `value` is "the constant value, or the cached result of the formula" |
| Text | `numfmt` | `NumberFormat::parse(code)`, `numfmt::format_value(&Value, &NumberFormat, date_system) -> Formatted { text, color, fill, numeric }` |
| Display glue | `engine/src/display.rs` (228 lines) | `cell_text(wb, sheet, cell)`, `format(v, code, wb)`; parses and caches formats |
| Conditional formats | `engine/src/cf.rs` (600 lines) | `CfCache`, `look(&mut self, wb, sheet, cell) -> Option<CfLook { style, scale_fill, bar, icon, hide_value }>` |
| Charts | `chart` | `resolve(wb, sheet, &Chart) -> ChartData`, `render(&Chart, &ChartData, w, h, &dyn Measure) -> Vec<Prim>` (toolkit-free: `Rect`, `Line`, `Polygon`, `Wedge`, text…, serialisable with serde), `render_sparkline`, `rasterize(prims, w, h, bg) -> RGBA` |
| Recalc (optional) | `calc` | `Calc::new()`, `recalc_all(&mut Workbook)` |

## 2. Crate map: keep, trim, drop

Lines include tests (from the architecture table and `wc -l`).

| Crate | Lines | Verdict | Notes |
|---|---|---|---|
| `core` | 2.0k | keep | cell/range addresses (A1, R1C1; 1,048,576 × 16,384), `Value`, `CellError`, 1900/1904 dates, typed-input parsing |
| `numfmt` | 3.2k | keep | Excel number-format codes (sections, conditions, colours, dates, fractions, scientific, `TEXT()`); en-US only |
| `formula` | 3.0k | keep | tokenizer, parser, AST. `xlsx` and `model` depend on it |
| `model` | 4.3k | keep | workbook/sheet data model; copy-on-write 64-row bands behind `Arc` |
| `xlsx` | 25.9k | keep (read side) | OOXML + CSV + XLSB/ODS/XLS import + encryption + charts/drawings/pivot caches; its writers (`write.rs`, `sheet_write/`) removable. Byte-slice APIs only (wasm-safe) |
| `chart` | 4.5k | keep | chart layout to primitives; has `calc` as a dependency |
| `calc` | 6.3k | keep (needed by `chart`) | evaluator and recalculation; viewer can skip calling it |
| `functions` | 17.0k | keep (needed by `calc`) | 513-function library. A viewer that never recalculates still links it because `calc` depends on it |
| `pdf` | 1.4k | optional | small in-house PDF writer (no external git dependency, unlike the Word/Deck siblings) |
| `engine` | 54.6k | **drop**, extract 5 small modules | editor session, undo, commands, pivots. Extract: `display.rs`, `cf.rs`, `outline.rs`, `links.rs`, `io.rs` (open path only) |
| `ui-egui` | 68.0k | **drop** | grid, ribbon, formula bar, dialogs. Read its grid code for layout rules (frozen panes, headers, overflow of text into neighbouring cells), do not copy |
| `mcp`, `apps/*`, `xtask` | – | drop | |

Viewer source: about 70k lines including tests, out of about 200k. No fonts or other assets are embedded in the crates (the only asset folder is the app icon; I found no `include_bytes!` in the crates I would keep).

Internal dependency graph (manifests): `core` → `numfmt`, `formula`, `functions` → `model` (core, formula) → `calc` (core, formula, functions, model, numfmt), `xlsx` (core, formula, model) → `chart` (calc, core, model, numfmt). `engine` depends on all of them plus `pdf`.

## 3. The data-versus-pixels decision

Because GridCraft never renders a sheet to pixels, you have three options:

| Option | What Rust returns | Who draws | Verdict |
|---|---|---|---|
| **A. Data API (recommended)** | formatted text, style records, geometry for a window of cells | TypeScript: `<canvas>` on web/Electron, `react-native-skia` on mobile | Natural for a virtualised grid; sharp text at any zoom; the same drawing code in all shells (via a small renderer abstraction) |
| B. Rust rasterises windows | RGBA tiles | shells show bitmaps | You would have to write a grid renderer in Rust (text rendering, wrapping, borders). Not in the source |
| C. Port the egui grid | – | – | Pulls in `ui-egui` (68k lines). Not recommended |

Charts fit option A well: `chart::render` already emits toolkit-free primitives (`Prim`), and the repo itself converts them to SVG in `engine/src/chart_svg.rs` (201 lines). In TS, draw the same primitives on canvas or convert them to SVG.

Rust vs TS split for the rest of the stack is the same as in the WordCraft doc (§4 there): **Path A** (Rust engine behind a TS API, via WASM / napi-rs / native library) recommended; **Path B** (rewrite in TS) in §11.

## 4. Monorepo layout

```
repo/
  engine/                         # Rust workspace: subset of GridCraft
    Cargo.toml
    crates/{core,numfmt,formula,functions,model,calc,xlsx,chart}/
    crates/viewer-core/           # NEW: open, display data, CF, outline, links, chart prims
    bindings/{wasm,node,mobile}/
  packages/{core,grid-renderer,ui-react}/    # @app/core (TS contract), canvas/skia grid painter, React UI
  apps/{desktop (Electron), web (React+Vite), mobile (React Native)}/
```

## 5. What `viewer-core` must contain (extracted from `engine`)

| Extract | From | Why / notes |
|---|---|---|
| `open_bytes*` (trimmed) | `engine/src/io.rs` lines ~51–232 | content sniffing before trusting the extension; encrypted-workbook flow; xls/xlsb/ods/csv routing; warnings. Drop `macros::load`, JSON branch and save paths |
| `display.rs` | engine | `cell_text`, `format`, `value_text`, `number_format` (cached parse) |
| `cf.rs` | engine | conditional formatting evaluation; it uses only `core` and `model` types |
| `outline.rs`, `links.rs` | engine | grouped rows/columns; hyperlinks and cell links |
| `to_html`-style text helpers | engine/io.rs `to_html`, `csv_values_bytes` (optional) | useful for copy-as-HTML/CSV |
| **Replacement for `fit_imported_rows`** | engine/io.rs | the engine auto-fits row heights after import using `cmd::auto_row_height(wb, si, row)` (it measures text with fonts). In a viewer, either skip it (rows the file didn't size use the default height) or compute heights in TS with the real font metrics |

Everything else in `engine` (Session, history, clipboard, fill, sort, filter, pivots, what-if, macros) is editor logic. Dependencies of the extracted pieces: `core`, `model`, `numfmt`, `xlsx`, `gridcraft-chart` only (verified from the `use` lines of `cf.rs`, `display.rs`, `outline.rs`, `links.rs`).

## 6. The TypeScript contract

Keep the workbook in Rust; the grid can have 17 billion addresses, so never ship whole sheets to JS. Ship metadata once and windows on demand.

```ts
export interface Engine { open(f: {name: string; bytes: Uint8Array}, o?: {password?: string; csvAsText?: boolean}): Promise<Book>; }

export interface Book {
  readonly sheets: { name: string; visible: 'visible'|'hidden'|'veryHidden'; tabColor?: string }[];
  warnings: string[];
  styles(): StyleRecord[];                         // deduplicated; cells reference ids
  sheet(i: number): Sheet;
  info(): { title?: string; author?: string; dateSystem: 1900|1904; encrypted: boolean };
  dispose(): void;
}

export interface Sheet {
  readonly used: { rows: number; cols: number };                 // bounding box of content
  geometry(): { colWidths: Float32Array; rowHeights: Float32Array; defaultColW: number; defaultRowH: number;
                hiddenCols: number[]; hiddenRows: number[]; freeze?: { rows: number; cols: number };
                merges: Range[]; showGridlines: boolean; showHeadings: boolean; rtl: boolean; zoom: number };
  window(r0: number, r1: number, c0: number, c1: number): CellView[];   // only non-empty cells
  hyperlinks(): Link[]; comments(): Comment[]; images(): ImageObj[];
  charts(): ChartObj[];                                          // anchor + primitives (Prim[]) at its size
  sparklines(window: Range): SparkObj[];
  tables(): TableInfo[]; autoFilters(): FilterInfo[];
  outline(): { rows: OutlineLevel[]; cols: OutlineLevel[] };
  find(q: string, o?: FindOpts): Hit[];
  cellInfo(row: number, col: number): { formula?: string; raw: string; text: string; note?: string };
  recalc?(): void;                                               // optional, see §8
}

export interface CellView {                                      // what the painter needs
  r: number; c: number;
  text: string;                    // after number format (display text)
  numeric: boolean;                // right-align General numbers
  color?: string;                  // number-format colour, e.g. [Red]
  fill?: [string, number];         // repeat-fill char (*x) and byte position
  style: number;                   // index into styles()
  cf?: { styleOverride?: StyleRecord; scaleFill?: string; bar?: {frac:number; color:string; gradient:boolean}; icon?: {set:string; index:number}; hideValue?: boolean };
  error?: string;
}
export type StyleRecord = { font: {name:string; size:number; bold:boolean; italic:boolean; underline:string; strike:boolean; color:string};
  fill: unknown; borders: unknown; align: {h:string; v:string; wrap:boolean; shrink:boolean; indent:number; rotation:number}; numFmt: string };
```

Mapping to verified Rust:

| Contract | Rust |
|---|---|
| `open` | trimmed `engine::io::open_bytes_with` (password flow: error text `PASSWORD_REQUIRED` → `NeedsPassword`, `WRONG_PASSWORD` → `WrongPassword`) |
| `sheets`, `styles` | `Workbook.sheets`, `Workbook.styles: StyleTable` (interned), `Workbook.theme` for theme colours |
| `geometry` | `Sheet.cols/rows` (`BTreeMap<u32, LineInfo>`), `default_col_width`/`default_row_height` (pixels at 96 dpi), `merges`, `freeze`, `show_gridlines`, `show_headings`, `right_to_left`, `zoom` |
| `window` | `sheet.cells.iter_range(RangeRef)` → `display::cell_text`/`format` + `cf::CfCache::look` |
| `charts` | `chart::resolve` + `chart::render` with a `Measure` implementation |
| `sparklines` | `Sheet.sparklines` + `chart::render_sparkline` |
| `outline` | `outline.rs` |
| `cellInfo` | `Cell::input_text`, `display::edit_text` |
| `find` | iterate cells; match on `display::cell_text` |

Return `window` results as compact binary or typed arrays when you can (strings are the cost); JSON is fine to start. Cache per sheet and per window.

## 7. Painting the grid (TypeScript)

What `ui-egui` does that you must reproduce (read the sources for the exact rules):

- Virtualised rows and columns from prefix sums of `colWidths`/`rowHeights`; frozen panes (`freeze`); headings; gridlines; merged cells (one painted rectangle, content from the top-left cell).
- Cell fill, borders (with precedence between neighbours), font (family, size, bold/italic, underline, strike, colour), alignment (horizontal incl. numeric default right-align, vertical, indent, rotation, wrap, shrink-to-fit), number-format colour, and repeat-fill characters.
- Text overflow into empty neighbours; clipping at non-empty cells; `#####` for numbers that don't fit the column width.
- Conditional-format looks (colour scales, data bars, icon sets), sparklines, images, charts, comment markers, filter buttons, outline symbols.
- Right-to-left sheets.

Use a `GridRenderer` interface with two implementations: `CanvasRenderer` (web/Electron) and `SkiaRenderer` (React Native), plus shared layout math in plain TS. Measure text with the real font; spreadsheets use Calibri/Arial/etc. As in the other two projects, load metric-compatible open fonts (Carlito, Liberation) or use system fonts, and expect minor width differences from Excel.

Note GridCraft's own display uses *pixels at 96 dpi* for column widths and row heights (`default_col_width`, `default_row_height`), while row sizes in files are stored in points. Test with a real file against Excel.

## 8. Recalculation: do you need it?

- `Cell.value` holds "the constant value, or the cached result of the formula", and `xlsx` imports cached values (it even keeps cached values inside spill ranges: `sheet_read.rs` comments). `engine::DocState::with_calc` is documented as "a workbook as its file saved it: the dependency graph is built but nothing is evaluated, so every value is the one the file holds". `DocState::new` instead calls `calc.recalc_all(&mut wb)`.
- For a **viewer, trust the file's cached values** (fast open, matches what Excel showed). That is the default recommendation.
- Reasons to recalc: volatile functions (TODAY, NOW, RAND), files written by tools that don't store results (some generators), CSV never has formulas, and "refresh" expectations. If needed, call `Calc::new().recalc_all(&mut wb)` on demand (`Sheet.recalc?`). The evaluator is single-threaded (architecture doc), so measure on large workbooks and run it in the worker.
- `Sheet.spill` / `spill_ranges` are `#[serde(skip)]` and maintained by `calc`; they are runtime state. Files store spilled values as cached cells, which the reader imports, so skipping recalc still shows them (verify on a dynamic-array file).

## 9. Step-by-step: build the Rust engine subset

**Step 0: tools.** Rust 1.95+ (`rust-version`), `wasm32-unknown-unknown`, `wasm-bindgen-cli`, Node LTS. Keep `LICENSE-*`, `NOTICE`, `ATTRIBUTION.md`.

**Step 1: copy the crates.**

```sh
SRC=/Users/tam/data/ai/viewDocs/docs/research/gridcraft
DST=~/projects/app/engine
mkdir -p $DST/crates
for c in core numfmt formula functions model calc xlsx chart; do /bin/cp -R $SRC/crates/$c $DST/crates/$c; done
/bin/cp $SRC/LICENSE-MIT $SRC/LICENSE-APACHE $SRC/NOTICE $SRC/ATTRIBUTION.md $SRC/rustfmt.toml $SRC/clippy.toml $DST/ 2>/dev/null
```

Do not copy `engine`, `ui-egui`, `mcp`, `pdf`, `apps/`, `xtask/`, `packaging/`.

**Step 2: root `Cargo.toml`.** Keep `[workspace]` (`resolver = "3"`, `members = ["crates/*", "bindings/*"]`), `[workspace.package]`, `[workspace.lints.*]`, profiles, the eight internal path dependencies, and only the third-party dependencies those crates use (`thiserror`, `serde`, `serde_json`, `log`, `quick-xml`, `zip`, `aes`, `sha1`, `sha2`, `chrono` if used…). Omit `egui*`, `eframe`, `rfd`, `arboard`, and any `[patch]` for egui/winit. Let `cargo check` tell you what else is missing. `core` has a wasm-specific dependency block (`core/Cargo.toml` line 16): keep it.

**Step 3: compile bottom-up, then record a baseline.**

```sh
cargo check -p gridcraft-core
cargo check -p gridcraft-numfmt -p gridcraft-formula -p gridcraft-functions
cargo check -p gridcraft-model
cargo check -p gridcraft-calc -p gridcraft-xlsx
cargo check -p gridcraft-chart
cargo test  -p gridcraft-core -p gridcraft-numfmt -p gridcraft-formula -p gridcraft-functions -p gridcraft-model -p gridcraft-calc -p gridcraft-xlsx -p gridcraft-chart
```

Record which tests fail on the untouched copy. `xlsx` has a `test-support` feature and a `functions` dev-dependency (for the formula file-spelling test); that is fine.

**Step 4: `viewer-core` crate (extraction).** Create it with dependencies on the eight crates. Copy `display.rs`, `cf.rs`, `outline.rs`, `links.rs` from `engine/src` and fix their `use crate::…` imports (they only use `gridcraft_core`, `gridcraft_model`, `gridcraft_numfmt`, plus one internal `crate::` path each; the compiler will list them). Add `open.rs` from `engine/io.rs` (§5). Replace `EngineError` with a simple error enum. Keep `#![deny(clippy::unwrap_used, …)]` and `[lints] workspace = true`.

```rust
pub fn open(name: &str, bytes: &[u8], password: Option<&str>) -> Result<(Workbook, Vec<String>), OpenError> { /* trimmed io.rs */ }
```

Milestone: a Rust test that opens an `.xlsx`, an `.xls`, an `.ods`, a CSV, and an encrypted `.xlsx`, and checks a formatted cell (`display::cell_text`).

**Step 5: window and metadata API.** Implement the §6 operations over `Workbook`: styles table, geometry arrays, `iter_range` windows with `display` + `cf`, charts via `chart::resolve`/`render` with a `Measure` (start with `chart::ApproxMeasure`: fixed width 0.55 × size per character; later pass a measure that calls back to TS with a real font).

**Step 6: bindings.** One Rust façade (`viewer-core`) with the §6 operations; wrappers: WASM (`wasm-bindgen`, in a Web Worker), napi-rs (Electron main/utility process), native library + JSI/UniFFI (React Native). Never expose Rust types; return typed arrays or JSON. Check `cargo check --target wasm32-unknown-unknown` for every crate.

**Step 7: guards.** The reader is lenient and bounded (decompressed parts capped at 512 MB each and 1 GB per package; cells outside the grid dropped; XML depth limited), and returns `ReadReport.warnings`. `engine::io` also turns oversize parts into a helpful message (`part_too_large_message`): port it. Add your own `catch_unwind` / Worker boundary and a limit on file size and on window size (`window()` must cap cells per call). On a phone, 512 MB parts will not fit: pick lower caps for mobile.

## 10. Step-by-step: TypeScript side

1. **`@app/core`** implements §6; one backend per platform; engine calls off the UI thread.
2. **`grid-renderer`**: layout math (prefix sums, visible range from scroll offset, frozen panes) + `CanvasRenderer` and `SkiaRenderer`. Start with canvas.
3. **Sheet view**: sheet tabs (visible/hidden), headings, selection (single cell and ranges) and copy (use `cellInfo`/`window`), zoom, frozen panes, formula bar showing `cellInfo` (read-only).
4. **Objects layer**: charts (draw `Prim[]` on canvas, or convert to SVG like `chart_svg.rs`), images (from `Sheet.images`, MIME in `Image.mime`), comments, hyperlinks, sparklines.
5. **Find**, filters shown but not applied, outline expand/collapse, table styles.
6. **Shells**: web (React + Vite; Worker for the engine), Electron (renderer shows the React app; engine in a utility process or the WASM Worker), React Native (`react-native-skia` grid, gesture-handler for scroll/zoom, windowed data fetch).
7. **Tests**: golden-image tests for the grid painter on sample workbooks; engine contract tests in Node against WASM; hostile-file tests (the `xlsx` crate has bounded-input tests).

## 11. Path B map: rewriting in TypeScript

| Rust piece | Rust dependency | TS candidate (evaluate) |
|---|---|---|
| ZIP, XML, encodings | `zip`, `quick-xml`, (`encoding_rs`) | `fflate`, `sax`/`fast-xml-parser` (watch memory on large sheets), `TextDecoder` |
| Crypto (encrypted files) | `aes`, `sha1`, `sha2` | Node `crypto` / WebCrypto |
| Legacy `.xls`, `.xlsb`, `.ods` | in-house readers | SheetJS (`xlsx` package) handles many of these; check its licence terms and fidelity |
| Number formats | `numfmt` | SSF (SheetJS) or a port of `numfmt` (3.2k lines) |
| Formulas | `formula`, `functions`, `calc` | `hyperformula` or `formulajs`, only if you must recalc |
| Charts | `chart` | port the primitive generator (4.5k lines) or use a chart library for a different look |

Reduced-scope order: XLSX reader (values, shared strings, styles, merges, widths) → number formatting → grid painter → conditional formatting → charts/images → legacy formats → formulas. Keep the Rust crates as the test oracle (compare formatted text per cell on a corpus). The spreadsheet case is the **most tractable rewrite of the three**, since there is no page layout or text-shaping engine, but the 513 functions and exact number formatting are long tails. Because a viewer shows cached values, you can skip the function library entirely.

## 12. Risks and checks

1. **Size and memory**: sheets can have millions of cells. The model uses 64-row copy-on-write bands; the viewer must only copy windows to JS. Test with a 1M-row CSV on mobile.
2. **Row heights and column widths** (§7) and **text measurement**: spreadsheets display text in the cell's font; without Excel's fonts, widths differ (`####`, wrapping, auto-fit rows).
3. **Number formats are en-US only** (`numfmt` doc). Locale-specific formats (decimal comma, local month names) will not match Excel's locale rendering.
4. **Features read-only but not drawn**: pivot tables (caches are read; check rendering), slicers, shapes, form controls, ink. See `docs/file-format-parity.md`, `docs/chart-parity.md`, `docs/function-parity.md`, `docs/gaps.md`.
5. **Alpha fidelity**: ~75% feature breadth per ROADMAP (the project's own estimate).
6. **Cached values**: files without them (some generators) show blanks unless you recalc (§8).
7. **Macros and external links** are not executed (the viewer should ignore `engine/macros`). Do not follow hyperlinks without a policy.
8. **Mobile feasibility** (same as the WordCraft doc §9) and binding crates needing `unsafe` (workspace sets `unsafe_code = "forbid"`).
9. **Licensing**: code MIT OR Apache-2.0; check asset licences (`assets/app-icon/LICENSE.txt` and `ATTRIBUTION.md`); don't reuse ArtCraft/GridCraft branding. Excel-compatible function names and format codes come from public specs per the repo's clean-room rules.

## 13. Suggested order and estimates

My estimates, one developer familiar with Rust and TS. Not measured.

| Phase | Outcome | Estimate |
|---|---|---|
| Spike A: Steps 1–4 | engine subset compiles; five formats open; formatted cell text matches Excel on 3 workbooks | 2–3 days |
| Spike B: RN feasibility + large-file memory | engine on iOS/Android; 1M-row CSV opened; windows fetched | 3–5 days |
| Go/no-go | | – |
| Steps 5–7 | window API, bindings, guards | 1 week |
| §10 core + canvas grid | sheets, selection, zoom, frozen panes, formats, cf | 2–3 weeks |
| Charts, images, sparklines, find, outline | | 1–2 weeks |
| Electron + RN shells | | 2–3 weeks |
| Hardening and tests | | 1 week |

## 14. Where to look in the source

`docs/architecture.md` · `AGENTS.md` · `crates/xlsx/src/{lib,read,sheet_read,styles,package,crypto}.rs` · `crates/model/src/{workbook,sheet,cell,store,style,features}.rs` · `crates/core/src/value.rs` · `crates/numfmt/src/lib.rs` · `crates/chart/src/{lib,render,resolve,sparkline,raster}.rs` · `crates/calc/src/recalc.rs` · `crates/engine/src/{io,display,cf,outline,links,chart_svg}.rs` (the pieces to extract) · `crates/engine/src/lib.rs` (`DocState::new` vs `with_calc`) · `crates/ui-egui/src` (grid painting rules, reference only) · `docs/{file-format-parity,chart-parity,function-parity,xlsb-import,ods-import,gaps}.md`.
