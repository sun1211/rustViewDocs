# Plan: view PDF files (fourth document kind)

Inputs: [`research/pdfcraft-study-and-port.md`](../research/pdfcraft-study-and-port.md) (what to port and from where),
[ADR 0021](../adr/0021-pdf-document-kind.md) (the contract change), `convention.md` (§11.6 engine rules, §15 coverage contract).

Scope: **view only**. Open, render, zoom, scroll, thumbnails, search, select and copy text, bookmarks, links, password-protected
files, dark/sepia paper. No editing, forms interaction, scripts, signatures validation or saving.

Status values: **done**, **partial** (what is missing is named), **todo**, **out** (with the reason in the study §12).

## 1. Feature inventory (ids are referenced by tests: `[F-PDF-nn]` in the test name)

| id | Feature | Reference | Status |
|---|---|---|---|
| F-PDF-01 | Open `.pdf`: content sniff (`%PDF-` in the first 1,024 bytes), format matrix row, file dialog filter | `hayro-syntax pdf::find_version`, `formats/detect` | done |
| F-PDF-02 | Syntax: classic xref tables, xref streams, hybrid `/XRefStm`, object streams, incremental `/Prev` chains | `cos document/xref`, `hayro-syntax xref::root_xref` | done |
| F-PDF-03 | Repair: a wrong or missing xref/trailer is rebuilt by scanning object headers; a `repaired` warning, never a failure | `hayro-syntax xref::fallback`, `cos repair_log` | done |
| F-PDF-04 | Filters: Flate (tolerant), LZW, ASCII85, ASCIIHex, RunLength, PNG and TIFF predictors, CCITT fax | `filters`, `hayro-syntax filter/*` | done |
| F-PDF-05 | Encryption: RC4 40/128, AES-128, AES-256 (R2–R6), empty or given password, `NeedsPasswordError`/`WrongPasswordError` | `crypt`, `cos security` | done |
| F-PDF-06 | Pages: tree with inherited attributes, MediaBox, CropBox, `/Rotate`, `/UserUnit`, page sizes in points | `model::pages`, `hayro-syntax page` | done |
| F-PDF-07 | Paths and painting: fill (non-zero, even-odd), stroke (width, caps, joins, dashes), clipping | `hayro-interpret interpret/path` | done |
| F-PDF-08 | Colour: DeviceGray/RGB/CMYK, CalGray, CalRGB, Lab, ICCBased, Indexed, Separation, DeviceN, functions types 0, 2, 3, 4 | `hayro-interpret color`, `function/*` | partial: ICCBased is read by its component count, so there is no colour-managed profile conversion (CalGray/CalRGB map to device) |
| F-PDF-09 | Text: text state, positioning operators, encodings and `/Differences`, render modes, spacing, vertical writing | `hayro-interpret interpret/text` | done |
| F-PDF-10 | Embedded fonts: TrueType, OpenType/CFF, Type 1 (`eexec`) outlines | `hayro-interpret font/{true_type,type1,blob}` | done |
| F-PDF-11 | Type 0 / CID fonts (Identity and embedded CMaps, `/W`, `/DW`, `CIDToGIDMap`), `/ToUnicode`, Type 3 fonts | `font/{cid,type3}`, `hayro-cmap` | partial: the predefined CJK CMaps (UniJIS-UCS2-H and the like) are not shipped; Identity and embedded CMaps work |
| F-PDF-12 | Standard 14 and non-embedded fonts through the font pack; missing-font report | `font/standard_font`, `fonts-substituted` | done |
| F-PDF-13 | Images: DCT, raw and Flate samples, 1–16 bits, `/Decode`, stencil and colour-key masks, `/SMask`, inline images | `x_object` | partial: JPEG 2000 (JPX) and JBIG2 images are skipped with an `image-skipped` warning |
| F-PDF-14 | Shadings (axial, radial, function-based, meshes) and patterns (tiling, shading) | `shading`, `pattern`, `gradient` | done |
| F-PDF-15 | Transparency: constant alpha, blend modes, soft masks; optional content default state | `soft_mask`, `ocg` | done |
| F-PDF-16 | Annotations drawn from their appearance streams (flags, `/AS`, rectangle fit) | `interpret/mod render_annotations` | done |
| F-PDF-17 | Text runs, hit test, selection rectangles, copy, find (case and whole-word options) | `render/text/*` | done |
| F-PDF-18 | Outline (bookmarks), explicit and named destinations, link annotations (`http`/`https`/`mailto`, page jumps) | `inspect/{navigation,model}` | done |
| F-PDF-19 | View: paper themes (light, dark, sepia), zoom, tiles, thumbnails through the paged viewer | `render` paper, `RenderSettings` | done |
| F-PDF-20 | Hostile input: named limits, typed errors, no execution, no external fetch | `cos budget`, hayro `MAX_*` | done |
| F-PDF-21 | UI: PDF screen (sidebar with thumbnails and bookmarks, search, go-to, status bar, More menu), file chip, recents, open flow, password dialog | `ui-dom` | done |

## 2. Order of work

1. Docs and plumbing: this plan, ADR 0021, `UPSTREAM.md`, kind in core (models, interface, detect, support, fake, contract).
2. Engine foundation: objects, lexer, parser, document (xref, repair), filters, crypt.
3. Engine rendering: pages, fonts, colour, images, interpreter, shadings, rasteriser.
4. Engine surface: text runs, links, outline, handle, open dispatch.
5. Core services and UI: services branches, protocol and React hooks, `PdfScreen`, More menu, desktop open dialog.
6. Tests: unit per feature id, contract suite, hostile corpus, UI tests, desktop E2E.

## 3. Status

First round complete: all 21 ids have unit tests; the user-visible ones (01, 03, 05, 06, 07, 17–21) also have desktop scenarios in
`apps/desktop/e2e/specs/10-pdf.spec.mjs` (16 scenarios, all passing). 18 ids are **done**, 3 are **partial** (08, 11, 13: the gap is
named in the table). `pnpm check` and `pnpm test` (52 files, 618 tests) pass.

Open, in the order they matter:

1. Real-world files from other producers; the tests use only the in-repo writer.
2. Independent encryption vectors (the writer uses the engine's own primitives) and real CCITT images.
3. JPEG 2000 and JBIG2 decoding (F-PDF-13), predefined CJK CMaps (F-PDF-11), ICC profiles (F-PDF-08).
4. Fidelity and speed measurements against another renderer and on large documents.
5. Unrelated to PDF: five visual baselines of the Word report are stale (details in the study, §15).
