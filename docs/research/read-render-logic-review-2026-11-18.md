# Read and render logic review: Word, Slides, Sheets and the other kinds

Date: 2026-11-18. Code at `a90ab2b` (`main`). Node 24.16.0, macOS 27.2. Every timing is one run on one developer machine: compare the
**ratios** between rows (how a cost grows), not the absolute milliseconds.

This review follows a file from the moment the user picks it to the moment a bitmap or a cell window is on screen, and asks one question at
each step: **what happens when the file is large, damaged or hostile, and does the code do what `convention.md` and `architect.md` say?**

It was done by reading the code and then **running crafted files against the built engine** (`@viewdocs/engine-ts` and `@viewdocs/core` `dist/`,
checked up to date with `tsc -b` before the probes). The probes are in [`read-render-probes/`](read-render-probes/) so every number below can
be repeated:

```bash
pnpm typecheck                                    # the probes load the built dist
node --expose-gc node_modules/.bin/vite-node docs/research/read-render-probes/01-read-path.ts   # then 02 … 06
```

**Evidence levels** used in the tables: **measured** (a probe ran and printed the number), **traced** (read in the code, not run),
**by design** (the code says so on purpose).

**The logic itself** (what the code decides for each element, with the `if`/`else`, the decoding, the unit conversions, the defaults, and what core
checks and plans) is in **[§9](#9-the-logic-branch-by-branch-from-xml-to-what-the-user-sees)**, with the output of a real run of a Word, a Slides
and a Sheet sample at every stage.

**Not covered:** the UI painters (only the sheet painter's cell rules are read, in §9.4) (`ui-dom`, `ui-native`), the mobile host, the PDF interpreter and font code, the vector and design readers
line by line, the binary `.doc`/`.xls`/`.xlsb` readers beyond their guards, charts and metafiles, search indexing, and fidelity against Office.
`pnpm test` was not run: no code under `packages/` was changed.

---

## 1. Summary: what can go wrong, and what to do

Ordered by how much damage a realistic file does. Effort: S = about a day with tests, M = a few days.

| # | What goes wrong | Kinds | Evidence | Fix | Effort |
|---|---|---|---|---|---|
| **RR-01** | **A PNG can inflate to far more memory than its header allows.** A 320 KiB PNG whose header says 1×1 makes the decoder inflate 320 MiB (peak RSS 1.1 GB). The ratio is about 1,000:1, so a 10 MB PNG asks for about 10 GB and the engine process dies. | any kind that draws an embedded PNG | measured | Bound the zlib output by the size the header implies (rows × (1 + stride), Adam7-aware) before it is allocated | S |
| **RR-02** | **On desktop nothing ends a stuck engine.** `maxOpenMillis` is a timer on the same thread as the parse, so it cannot fire while the parse runs. A 3.3 s open under a 1 s deadline simply succeeded. The main process only reacts to the process *exiting*. | all (desktop) | measured + traced | Port the VS Code watchdog (ping the utility process, kill and restart it when a request outlives `maxOpenMillis` plus a margin) | M |
| **RR-03** | **Relationship and part lookups are quadratic.** A `.docx` with 10,000 hyperlinks takes 22.9 s to open (2,000 take 1 s); an `.xlsx` with 40,000 takes 14.4 s; a 2,000-slide deck takes 3.2 s. All of it runs without a working deadline (RR-02). | Word, Sheets, Slides | measured | Index relationships by id once per part; index ZIP entries by name once (fflate re-reads the whole directory per part) | S |
| RR-04 | **One damaged metadata or optional part fails the whole open.** Broken `docProps/core.xml`, `styles.xml`, `numbering.xml`, `footnotes.xml`, `sharedStrings.xml`, a notes slide or a single slide: `CorruptDocumentError`, nothing shown. `convention.md` §11.6 rule 1 says skip and warn. Sheets already do this for a broken *sheet* part. | Word, Sheets, Slides | measured | Guard each optional part, count a warning, keep going; for a slide, draw a placeholder as sheets do | M |
| RR-05 | **CSV shows numbers the file does not contain.** `00123` → `123`, `0912345678` → `912345678`, a 19-digit id → `1.23457E+18`; the cell detail shows the same. | Sheets (csv, tsv) | measured | Treat a field as a number only if it prints back unchanged (no leading zero, at most 15 significant digits); otherwise keep the text | S |
| RR-06 | **Tile size is not bounded.** The protocol checks that numbers are finite, core checks only the scale, and `renderScene` allocates `ceil(w·scale) × ceil(h·scale) × 4` bytes. A 60,000 × 60,000 pt tile at scale 16 ended the probe process; 1e9 pt throws a bare `RangeError`. | Word, PDF (vector and design check the side in their page render) | measured + traced | Validate the area in `RenderService.renderTile` (inside the page, side ≤ `maxBitmapSide`), in the zod `rectPt`, and throw `LimitError` in `renderScene` as a last line | S |
| RR-07 | **The XML node limit is above what memory can hold.** An element costs about 314 B on the heap; the desktop limit of 20 M nodes is about 5.9 GiB, web 8 M about 2.3 GiB, mobile 4 M about 1.2 GiB. A hostile part of about 6 M tiny elements can run out of memory before `LimitError`. | Word, Slides, Sheets | measured | Count only nodes that stay in the tree against a memory-sized cap; keep the large cap for streamed sheet rows | S–M |
| RR-08 | **A `.pptx` can open empty or lose its sections.** With a relationship prefix other than `r` the deck finds 0 of 2 slides; with `r:id` written before `id` on `sldId` the plain `id` is lost and sections end up empty. Word and Sheets have a fallback, Slides does not. | Slides | measured | Keep prefix → namespace in the parser (or add the `?? attr(x, "id")` fallback) and never let a prefixed attribute shadow the plain one | S |
| RR-09 | **A ZIP entry flagged "encrypted" asks for a password that cannot help.** The password is never used, so the user is asked 4 times and then told it is wrong. | Word, Sheets, Slides | measured + traced | Throw `UnsupportedFormatError("zip-encrypted")` (Office never writes this) | S |
| RR-10 | **Deck font substitution is never reported at open** (`missingFonts` empty, no warning until slides are drawn). Sheets never report it. `convention.md` §11.4 and `architect.md` §4.7 say "n fonts substituted, once per document". | Slides, Sheets | measured | Owner decision: read the deck's fonts at open (theme + runs), or change the two documents | S–M |
| RR-11 | **Legacy `.doc`/`.xls` routing searches raw bytes.** A legacy `.doc` containing the UTF-16 text `EncryptedPackage` is routed as an encrypted package and fails as corrupt. The search also scans the whole file up to four times, in two places. | Word, Sheets | measured (synthetic) | Use the directory names `parseCfb` already reads | S |
| RR-12 | Sheet-scoped defined names attach to the wrong sheet after a skipped sheet (a chartsheet before the data). Recalculation only. | Sheets | measured | Index by workbook position, skipped sheets included | S |
| RR-13 | CSV with too many cells reports "corrupt (unexpected structure)" instead of a limit error (a bare `Error` is thrown). | Sheets | measured | Throw `LimitError("maxCells")` | S |
| RR-14 | Text files in GBK, Shift-JIS, Big5 or EUC-KR show as Windows-1252 garbage; HTML `<meta charset>` is not read. | Word (txt, md, html), Sheets (csv) | traced | Decode with `TextDecoder` where the runtime has the label; keep the fallback for Hermes | M |
| RR-15 | The documents and the code disagree in five places (§6). | docs | measured + traced | Correct the docs (or the code, for RR-10) | S |
| RR-16 | Small approximations: column ranges are materialised for 2,048 columns only; inline strings include phonetic text; Word `find` ignores `maxSearchResults`; slide scene cache is first-in-first-out. | Sheets, Word, Slides | traced | See §4.4 | S each |
| RR-17 | **A no-break space breaks the line.** The layout splits words with `/(\s+)/`; JavaScript's `\s` includes U+00A0 (and U+202F, U+3000), so "10 km" or a French "mot :" can end a line between the two parts, and the character is replaced by an ordinary space in the text layer. In the probe 3 of 7 Word lines and 5 of 10 slide lines ended at the first word of a no-break pair. | Word, Slides | measured | Split on whitespace except U+00A0, U+2007, U+202F, U+2060, and keep the character | S |
| RR-18 | Dark paper is pure black with pure white text, not the `#1e1e1e` page and `#e6e6e6` ink that `PAPER_COLORS` names: the scene background (`#ffffff`) is inverted too, so those two constants are never used for Word or Slides. Sepia does use its constants. | Word, Slides | measured | Decide which is intended; then either use the constants for dark (map white to the paper colour, black to the ink colour as sepia does) or delete them | S |

The order I would do them in: **RR-01** (a one-function fix that closes a crash), **RR-03** (large effect, tiny change), **RR-06** and
**RR-09** (small and local), then **RR-02** (needs a design: where the watchdog lives), then **RR-04**, **RR-05**, **RR-17** (both are "the screen shows
something other than the file"), **RR-07**, **RR-08**.
Each fix needs a crafted file in `packages/engine-ts/test/hostile.test.ts` (`convention.md` §11.6 rule 6); the probe files are the starting point.

---

## 2. What was tested and holds

These are the checks that came out clean. They matter as much as the defects: they say where not to spend time.

| Check | Result | Probe |
|---|---|---|
| A ZIP entry whose directory size says 1,000 bytes but inflates to 200 MiB | fflate stops at the declared size: 1,000 bytes returned, **no memory growth** (RSS +0), 459 ms. The "actual size" check after inflating in `OpcPackage.bytes` can therefore never fire; harmless, and the directory check already bounds it | 01 P3 |
| RTF with 2 M nested groups; HTML with 500 k nested `<div>`, 20 k nested tables, 50 k nested lists; Markdown with a 300 k-character quote line | all open in under 300 ms with no crash (iterative parsers); first layout at most 0.4 s | 05 |
| Every other decompression point | bounded by a cap checked per chunk: vector gzip (`gunzipBounded`), PDF `inflate`, Figma chunks, `.doc` pictures. (PNG is the exception: RR-01) | read |
| Encrypted `.pptx` | opens with the right password (3 slides), `NeedsPasswordError` without, `WrongPasswordError` with a wrong one. The *docs* say it is unsupported (RR-15) | 06 B |
| Word first layout | linear: 5,000 paragraphs 164 ms (295 pages), 20,000 paragraphs 1.0 s, 60,000 paragraphs 5.2 s (3,530 pages). `maxPages` (5,000, not reached in this run) caps the rest; the late `pages-truncated` warning is wired through `viewer-service.lateOf` (traced) | 02 Q3 |
| Text decoding | byte-order marks, then strict UTF-8, then Windows-1252 (`decodeText`); no `null` or untyped result | read |
| Sheet windows and indices | `window()` is capped by `maxCellWindow`; page, slide, sheet and cell indices are validated at the handle boundary | read |
| A lazily read sheet that fails | becomes a sheet saying "This sheet could not be read." and a late `sheet-skipped` warning; the open does not fail | read |
| Deep XML, entity bombs | the XML parser is iterative, skips DOCTYPE, never expands custom entities, caps depth and nodes (the node cap is too high: RR-07) | read |
| Layering and traces | `pnpm check:boundaries` (877 modules) and `pnpm check:trace` (503 ids) pass | run |

---

## 3. How a file is read and drawn

### 3.1 The open pipeline (all kinds)

```
UI ─▶ DocumentService.open                                   packages/core/src/services/document-service.ts
        1. file.size > maxFileBytes (512 MB desktop)          → LimitError, nothing read
        2. size > softFileBytes (100 MB)                       → confirmLargeFile
        3. files.read → bytes (read-only), size checked again
        4. route(): detectKind(bytes, name)                   formats/detect-kind.ts (first pass, content first)
             zip names → docx / xlsx / xlsb / pptx / odt / ods / odp / figcraft / fig
             OLE  → raw UTF-16 name search → encrypted package | doc | xls | ppt      (RR-11)
             %PDF within 1 KiB | JSON header | gzip | rtf | html | csv/md/txt by extension
           the engine must list the format, else UnsupportedFormatError(format, legacy)
        5. engine.open under withDeadline(maxOpenMillis 60 s), password loop (see §4, RR-02, RR-09)
        6. register, show warnings once, emit "opened"
     ─▶ TsDocumentEngine.open                                 packages/engine-ts/src/engine.ts
        size check → detectKind again → dispatch:
          OLE   → parseCfb → (encrypted ? decryptOoxml → dispatch plain : doc | xls | UnsupportedFormatError)
          pdf   → openPdf       json/gzip/fig → openVector | openDesign
          rtf/html/csv/tsv/md/txt → their reader on the bytes
          zip   → OpcPackage (limits below) → openWordFormat | openSheetFormat | createSlidesHandle(readPptx)
        any non-ViewDocsError becomes CorruptDocumentError("unexpected structure")
```

`OpcPackage` limits (desktop): 50,000 entries, 512 MB per part (declared), 1 GB total, ratio 1000:1 for parts over 1 MiB (deflate's
own ceiling is about 1032:1, so it only catches near-pure repetition), duplicate names refused (also by case), XML depth 256, XML nodes 20 M.
Web and mobile lower the byte limits and the node count (`core/src/formats/limits.ts`).

### 3.2 What each kind does at open and when it draws

| Kind and formats | Read at open (eager) | Read or computed later (lazy) | Draw |
|---|---|---|---|
| **Word**: `docx` `docm` `dotx` `dotm` | `readDocx`: main part from the `officeDocument` relationship (fallback `word/document.xml`), styles, numbering, notes, comments, headers, embedded fonts → a `WordModel` | **Whole-document layout on first use** of `pageCount`, `pageSize` or a render; capped by `maxPages` (5,000); synchronous and not cancellable | `renderScene` of one page's scene on the software rasteriser → straight-alpha RGBA; cancellation checked every 200 scene items |
| Word: `doc` (OLE) | `parseCfb`, `readDoc` (RC4 / XOR password inside the reader) | same layout | same |
| Word: `rtf` `html` `md` `txt` `odt` | the reader builds the same `WordModel` from bytes (text formats go through `decodeText`) | same layout | same |
| **Slides**: `pptx` (detection is by content, so a `.ppsx` or `.potx` is routed as `pptx`; traced) | `readPptx`: **every slide part is parsed at open** (kept in the package's XML cache for the life of the document), plus layout and master relationships, notes, comments, timing, sections, custom shows, embedded fonts | scene per slide when first needed (links, text runs, hit tests, media and find all build it); first-in-first-out cache of 64 scenes | `renderScene` at a click step; the slide show composites transitions from two bitmaps |
| **Sheets**: `xlsx` `xlsm` | workbook, theme, shared strings (streamed), styles; sheet list with tab colours; **the first sheet is parsed at open**, the others on first use (rows streamed into the model) | per-sheet model on first use | **The UI painter draws** from `geometry`, `window` (capped at 200,000 cells), `objects` (charts and shapes as primitives, pictures as bytes). The engine does not rasterise cells |
| Sheets: `xlsb` `ods` `xls` `csv` `tsv` | each reader builds a `WorkbookModel` (CSV: `decodeText`, delimiter sniffed from the first line, at most `maxCellWindow × 100` cells) | — | same |
| **PDF** | `PdfDocument.open` (xref, repair, password, limits derived from `OpenLimits`) | pages interpreted on first use | `PdfHandle.render` / `renderArea` |
| **Vector**, **Design** | JSON (or bounded gunzip), FigCraft zip, Figma `.fig` (kiwi, bounded zstd/deflate) | pages lowered on first use | `render` checks `maxBitmapSide` itself |

Rendering for the paged kinds goes through `RenderService` (`core/src/services/render-service.ts`): it validates the index, checks
`maxRenderScale` and, for whole pages, `maxBitmapSide` **before any engine work**, caches by (document, page, exact scale, view, tile), and
shares an identical in-flight request. Tiles are checked for scale only (RR-06). Nothing in the render path runs under a deadline;
`withDeadline` wraps only `open`, `find` and `recalc`.

---

## 4. Findings in detail

### 4.1 Hostile input and recovery

**RR-01: PNG inflate is bounded by nothing.** `packages/engine-ts/src/image/png.ts:38` calls `unzlibSync(all)` with no output size. The
decoder does check `w * h > maxPixels` first (line ~29), but that is the *declared* size; the IDAT stream can inflate to anything.
Probe 04 builds PNGs with a 1×1 header and an IDAT of N MiB of zeros:

| IDAT inflates to | File size | Ratio | Time | RSS change | Peak RSS |
|---|---|---|---|---|---|
| 4 MiB | 4 KiB | 1007:1 | 21 ms | +16 MiB | 122 MiB |
| 64 MiB | 64 KiB | 1024:1 | 125 ms | +151 MiB | 342 MiB |
| 320 MiB | 320 KiB | 1025:1 | 584 ms | +430 MiB | 1,112 MiB |

The decoder returns a valid 1×1 image after all that work. Memory is typed-array memory (outside the V8 heap), so `--max-old-space-size` does
not help; the operating system ends the process. It happens when the picture is first drawn (the picture cache decodes on first use), so the
document opens and the crash comes at page one. The host restarts the engine, and reopening the same file crashes it again. Every other
decompression point in the engine is capped (§2); this one was missed. **Fix:** compute the exact raw size from the header (for Adam7, the sum
over the seven passes of `ph × (1 + stride)`), give `Inflate` that cap, and treat output past it as damaged data.

**RR-02: deadlines cannot fire on the thread that is working.** `withDeadline` (`core/src/services/deadline.ts`) starts a timer and awaits
the task. `TsDocumentEngine.open` is `async` but runs its parse synchronously, and on desktop the services and the engine share one utility
process thread (`apps/desktop/src/engine/host.ts`, header comment). Probe 06 A: an `.xlsx` that takes 3.3 s to open (RR-03), deadline 1,000 ms:
the open **resolved**, no `TimeoutError`, because the microtask that resolves the task runs before the timer callback.

What recovers a real hang depends on the app:

| App | What ends a hung engine | Evidence |
|---|---|---|
| VS Code | a watchdog pings the worker and calls `worker.terminate()` | `apps/vscode/src/host/engine/watchdog.ts`, `engine-supervisor.ts` |
| Desktop | **nothing**: `startEngine` handles only the `exit` event; `stop()` is for quitting. I found no ping, heartbeat or liveness check in `apps/desktop/src/main` | `apps/desktop/src/main/engine-process.ts:38,59` |
| Mobile | not reviewed here (the engine runs on the UI JS thread, time-sliced; the mobile convention §21.2 rule 6 says "the supervisor proves it is alive") | `convention.md` §21.2 |

So `architect.md` §10.1 ("a stuck engine is killed by the host's deadline") and `convention.md` §11.2 ("a call that exceeds its deadline is
abandoned, the engine process/worker is recycled") hold on VS Code only. On desktop, RR-03 plus a crafted file is enough to freeze every open
document until the user quits the app. **Fix:** put the watchdog in `engine-process.ts` (main is a different thread): note when a request is
sent and when it is answered, and kill and restart the utility process when one is still open after `maxOpenMillis` plus a margin. The restart
policy already exists (`restart-policy.ts`).

**RR-06: tile area.** `rectPt` in `packages/protocol/src/methods.ts:18` is four finite numbers (not even non-negative); `renderTile`
(`render-service.ts:69-70`) says "Tiles are bounded by area, not by page size, so only the scale limit applies", but nothing bounds the area;
`renderScene` (`scene/render-scene.ts:79-85`) does `new Canvas(ceil(area.w·scale), ceil(area.h·scale))`. I found no limit check in
`render-scene.ts`, `raster/canvas.ts`, `pdf/handle.ts` or `pdf/raster.ts`. Probe 02 Q1: a Letter page at the maximum scale 16 is a legal
9,792 × 12,672 px bitmap (522 ms, +493 MiB), so the legal ceiling is already large; the missing check is for areas beyond the page.
A 60,000 × 60,000 pt tile at scale 16 (960,000 px a side) ended the probe process after about 30 s of memory pressure and was **not repeated**.
At 1e9 pt the typed-array length overflows and a bare `RangeError` leaves the engine, which `convention.md` §11.6 rule 1 forbids.
The caller is the app's own UI, so this needs a UI bug or a compromised renderer, but `convention.md` §11.2 says a size "from a document or caller" is validated against its limit before memory is allocated.

**RR-07: node limits.** Probe 01 P8 parses 1 M elements of `<w:p><w:r><w:t>x</w:t></w:r></w:p>` and measures +300 MiB, **314 B per
element**. Against `core/src/formats/limits.ts`: desktop `maxXmlNodes` 20,000,000 → about 5.9 GiB; web 8,000,000 → 2.3 GiB; mobile 4,000,000 →
1.2 GiB. A single `document.xml` of about 50 MB of `<w:p/>` reaches several million elements. Sheets are the reason the cap is high: rows are
streamed into the model and dropped, but they still count (`parseXml` increments `nodes` before the hook runs). **Fix:** count separately the
nodes that stay in the tree (cap by memory: about 4 M desktop, 2 M web, 1 M mobile) and keep the 20 M figure for streamed parts.

### 4.2 Time that grows faster than the file

**RR-03: where the quadratic cost is.**

| Probe | Input | Time | Growth |
|---|---|---|---|
| 02 Q2 | `.docx`, 2,000 / 5,000 / 10,000 hyperlinks, each its own relationship | 0.96 s / 5.5 s / **22.9 s** | ×5.8 for ×2.5, then ×4.1 for ×2 |
| 01 P9 | `.xlsx`, 5,000 / 20,000 / 40,000 hyperlinks | 0.31 s / 3.2 s / **14.4 s** | ×4.5 for the last doubling |
| 02 Q6 | `.pptx`, 250 / 1,000 / 2,000 distinct slides (40 shapes each) | 0.13 s / 0.93 s / **3.2 s**, heap +25 / +77 / +103 MiB | ×3.5 for the last doubling |
| 03 | one `OpcPackage.bytes()` call with 600 / 3,000 / 12,000 / 40,000 entries | 0.096 / 0.44 / 1.8 / 6.1 ms per call | linear in the entry count, per call |

Three causes, all traced to code:

- `OpcPackage.relById` (`package/opc.ts:203`) calls `rels(part)`, which rebuilds the whole list (resolving every target) on **each** call.
  Word calls it once per hyperlink, picture and chart (`word/docx.ts` lines 353, 421, 558, 627, …).
- The sheet reader does `rels.find(...)` once per hyperlink over a list it already built (`sheet/xlsx.ts:451`).
- `OpcPackage.bytes` (`opc.ts:114`) calls `unzipSync(zip, { filter })` for every part. That re-reads the ZIP directory each time, which
  matches probe 03's cost per call growing with the entry count. A deck reads two to three parts per slide at open (the slide, its relationships, often its layout's).

A `.docx` with 2,000 external links (a reference list, an exported catalogue) already costs about 1 s; 10,000 costs 23 s and blocks the engine
thread with no deadline (RR-02). **Fix:** build one `Map` of relationships by id per part the first time `rels(part)` is called and reuse it;
build the ZIP entry offsets once in `readDirectory` and inflate by offset instead of by filtered `unzipSync`.

Slides have two more points to know. `readPptx` parses **every** slide at open and the XML cache keeps every tree for the life of the document
(+103 MiB at 2,000 slides of 40 shapes), and `maxPages` is not applied to slides (a deck whose `sldIdLst` repeats one slide 16,000 times opens
in 75 ms and reports 16,000 slides). Neither is a crash; both make big decks heavier than the named limits suggest.

### 4.3 What the user sees is not what the file contains

**RR-04: one bad part fails everything.** Probe 01 P1 replaces one part with `<broken><x></broken>`:

| Document | Part broken | Result |
|---|---|---|
| docx | `docProps/core.xml` (metadata only) | `CorruptDocumentError` |
| docx | `word/styles.xml`, `word/numbering.xml`, `word/footnotes.xml` | `CorruptDocumentError` |
| xlsx | `xl/styles.xml`, `xl/sharedStrings.xml` | `CorruptDocumentError` |
| pptx | a notes slide | `CorruptDocumentError` |
| pptx | one slide of three | `CorruptDocumentError` (the other two are fine) |

`docProps/core.xml` is read unguarded by `readXlsx` (`sheet/xlsx.ts:600`) and `readPptx` (`slides/deck.ts:246`) too; the fixtures have no such
part, so only the docx case was run. A viewer is the one tool that should still show what it can: `convention.md` §11.6 rule 1 says "Optional
parts that fail to parse are skipped and counted as a warning instead of failing the open", and sheets already follow it for a broken sheet part
(`xlsx.ts:553-568`). The rest does not. Metadata (`core.xml`), notes, comments, numbering, footnotes and styles are optional for display;
a slide is not, but a placeholder slide ("This slide could not be read") is better than refusing the deck.

**RR-05: CSV numbers.** `sheet/csv.ts:48` turns any field matching `^-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$` into a JavaScript number. Probe 02 Q4:

| In the file | Shown |
|---|---|
| `00123` | `123` |
| `0912345678` | `912345678` |
| `1234567890123456789` | `1.23457E+18` |
| `12345678901234567890123` | `1.23457E+22` |
| `1e3` | `1000` |
| `+84901234567`, `abc` | unchanged (the pattern has no `+`; text stays text) |

Excel does the same when a CSV is opened by double-click, which is why people learn to avoid it; a *viewer* has no reason to. Identifiers,
phone numbers and postal codes are common in CSV, and the cell detail (`cellInfo`) shows the converted number as the "raw" value, so the
original text cannot be recovered in the app. **Fix:** a field is a number only if `String(Number(v)) === v.trim()` after allowing the
forms Excel itself writes (`1.50` is fine to show as `1.5`; `00123` and long digit strings are not).

**RR-08: pptx and XML names.** The XML parser drops namespace declarations and keeps local names (`package/xml.ts:50-57`: the first attribute
with a local name wins, the qualified name is also kept). Two consequences, both measured:

- `readPptx` finds slides with `attr(s, "r:id") ?? ""` (`slides/deck.ts:211`). If the producer binds the relationships namespace to another
  prefix (`rel:id`), the lookup misses: **0 of 2 slides**, two `part-missing` warnings, an empty deck (probe 02 Q5). The same change on a
  `.docx` still finds both links, because Word's code is written `attr(x, "r:id") ?? attr(x, "id")`.
- If `r:id` is written before `id` on `sldId`, `attrs.id` is the relationship id and the numeric slide id is lost. Slides still show, but
  `ids.indexOf(...)` for sections fails: `slideInfo(0).section` is `undefined` and the outline shows an empty "Intro" (probe 01 P4).

PowerPoint, LibreOffice and Google Slides all write `r:` and `id` first, so this is a robustness gap, not a common failure; it is silent
when it happens. **Fix:** record prefix → namespace URI while parsing and resolve `r:id` by namespace; at minimum add the fallback.

**RR-09: ZIP-level encryption.** `package/opc.ts:78` throws `NeedsPasswordError` for any entry with the encryption bit. `engine.ts:133`
builds `OpcPackage(bytes, limits)` without the password, so no password can ever work. In `DocumentService.openWithPasswordLoop`
(`document-service.ts:137-158`) the first call runs without a password and each failure asks the user, so the engine is called 5 times and
the user is **asked 4 times** (`MAX_PASSWORD_ATTEMPTS = 5` counts the first, password-less call) before `WrongPasswordError`. Probe 01 P2:
`NeedsPasswordError` with and without a password. Office never writes encrypted ZIP entries (it uses an OLE `EncryptedPackage`), so the realistic
case is a zip made with a ZIP tool and renamed. It also throws for an *unrelated* flagged entry such as a thumbnail.

**RR-10: fonts.** Probe 01 P6: a deck using a font the pack lacks reports `missingFonts: []` and no warnings at open; after drawing slide 1 it
reports the font and `fonts-substituted`. `readPptx` returns `fonts: new Set()` (`deck.ts:261`) and `slides/render.ts:237` fills it while
drawing. Core knows: `viewer-service.ts:133-135` says a deck "learns its substituted fonts … as pages are drawn, and that never was a notice".
Word reads its fonts at open (`word/handle.ts:44`). Sheets always return `missingFonts: []` (`sheet/handle.ts:220`; the painter picks the
font). `architect.md` §4.7 ("Missing fonts are reported in `missingFonts` and shown once per document") and `convention.md` §11.4 ("show
'n fonts substituted' once per document") do not say Word-only. Fonts are described as "the single biggest fidelity factor", so the user is
not told when it matters most for decks. Either collect font names at open (theme fonts and run fonts are in the XML already parsed) or
write the exception into the two documents.

### 4.4 Smaller points

**RR-11: OLE routing.** `containsUtf16` (`detect-kind.ts:69-81`) scans the whole file for the UTF-16 spelling of `EncryptedPackage`, then
`WordDocument`, then `Workbook` / `Book`, then `PowerPoint Document`; it is called from core's `route()` and again from the engine's
`dispatch`. Probe 01 P5: a valid `.doc` with the UTF-16 text `EncryptedPackage` appended (a synthetic stand-in for a document that contains
that phrase in a Unicode text run) is detected as encrypted and fails with `CorruptDocumentError("encryption streams")`. A `.ppt` whose
text contains `Book` in UTF-16 would be routed as `.xls` and fail as corrupt instead of "legacy `.ppt` is not supported". The engine parses
the compound file right after, so the directory names are available. **Fix:** route on `parseCfb(...).names`.

**RR-12: defined names.** `readXlsx` skips chartsheets, dialog sheets and dangling sheets (`xlsx.ts:545-548`) and then maps `localSheetId`
through the *filtered* list (`xlsx.ts:593-599`). Probe 01 P10: with a chartsheet first, a name scoped to workbook index 1 (the data sheet) is
stored under the third sheet's name (`hidden!total`). Effect: formulas that use sheet-scoped names resolve wrongly **after a recalculation**
(off by default); the displayed values come from the file.

**RR-13: CSV cell cap.** `parseDelimited` throws `new Error("too many cells")` (`csv.ts:30`); `engine.open` wraps it as
`CorruptDocumentError("unexpected structure")` (probe 02 Q4b). The user is told the file is damaged instead of "too large (limit …)".

**RR-14: text encodings.** `decodeText` handles byte-order marks, strict UTF-8 and Windows-1252 only (`formats/decode-text.ts`, written for
Hermes, whose `TextDecoder` knows UTF-8 and UTF-16 only). Legacy double-byte files appear as mojibake and HTML does not read `<meta charset>`
(`html.ts` has no charset handling). On Node, browsers and Electron `TextDecoder("gbk" | "shift_jis" | "big5" | "euc-kr")` exists, so the
engine could use it when the runtime has the label and keep the fallback for Hermes.

**RR-16: approximations worth knowing.**

- Column definitions are materialised for at most 2,048 columns (`xlsx.ts:422`): `<col min="27" max="16384" hidden="1">` (a common way to
  hide unused columns) hides columns up to about index 2,073 and shows the rest.
- Inline strings use `textOf(is)` (`xlsx.ts:365`), which includes phonetic runs (`rPh`); shared strings skip them (`textOfSi`).
- Word `find` ignores `maxSearchResults` (`word/handle.ts:93-108`); Slides and Sheets cap with it.
- The slide scene cache evicts in insertion order (`slides/handle.ts:37`), so a search over more than 64 slides drops the scene of the slide on screen.
- Sheet `window()` filters and sorts each row's column keys on every call (`sheet/handle.ts:87`): fine for a screenful, paid again on each band fetch.
- Open runs `detectKind` twice (core `route()`, then the engine's `dispatch`), including the OLE byte search of RR-11.

---

## 5. Word, Slides and Sheets: logic notes

**Word.** Layout is whole-document and synchronous (`word/handle.ts:36`), so the first `pageCount` of a large file blocks the engine thread
for the time in §2 and cannot be cancelled; only the raster step checks the signal. `maxPages` truncation is reported late and core
turns it into a notice (`lateOf`). Hit testing, selection and `find` use the laid-out runs, so they trigger layout too: the first search in
an unopened-by-view document pays for layout (the search indexer reads pages through the same handle).

**Slides.** `readPptx` is the heaviest reader at open (every slide). Render is per slide on demand. The show controller composites a transition
from a cached pair of bitmaps. Slide `title` falls back to the first shape text; `hidden` comes from `show="0"`; `sections` and custom shows
are matched by slide id and by relationship id, which is where RR-08 bites.

**Sheets.** `xlsx` is the most careful reader: rows stream into a sink, shared strings stream, sheets are lazy and failure-isolated, windows
are capped, geometry is sparse. Its weak points are the lookups in §4.2 and the small approximations in §4.4. CSV is the weakest sheet
format (RR-05, RR-13, RR-14, and the delimiter sniffer looks at comma, tab and semicolon only: a `|`-separated file is one column).

**Other kinds.** PDF, vector and design derive their bitmap checks from `OpenLimits` and cap inflate per stream; their readers were not
reviewed line by line.

---

## 6. Where the documents and the code disagree

| Document says | Code does | Resolve by |
|---|---|---|
| `architect.md` §4.5 (platform table), §7.1 step 3 and §9.1: password-protected `.pptx` is not supported | `TS_CAPABILITIES.slides.password` is `true` (`engine.ts:26`); an Agile-encrypted `.pptx` opens with the right password (probe 06 B) | Correct the three places |
| `architect.md` §4.7 and `convention.md` §11.4: "n fonts substituted", once per document | Word reports at open; decks only after drawing and never as a notice; sheets never | Decide (RR-10), then correct code or text |
| `convention.md` §11.2: `maxPages` is a named limit | applied to Word, PDF, vector, design; not to slides | Apply it to `sldIdLst` (warn `pages-truncated`) or say so |
| `architect.md` §10.1 and `convention.md` §11.2: a stuck engine is killed by the host's deadline; open, **render**, find and recalc run under a deadline | VS Code only; render is not under a deadline anywhere; core's `withDeadline` wraps open, find and recalc | Fix RR-02, then keep the text |
| `convention.md` §11.6 rule 1: only typed errors leave the engine; optional parts skipped with a warning | a bare `RangeError` from `renderScene` (RR-06), a bare `Error` from CSV (RR-13), and RR-04 | Fix the code |

---

## 7. Tests to add with the fixes

Each goes in `packages/engine-ts/test/hostile.test.ts` (or the kind's file) with a crafted file built in the test, per `convention.md` §11.6
rule 6. Test names are `[F-…]` ids from the plan once the plan adds rows; the titles below say the behaviour.

| For | Test |
|---|---|
| RR-01 | "a PNG whose IDAT inflates past what its header allows is refused without allocating it" (1×1 header, 64 MiB IDAT: `undefined`, RSS growth under 20 MiB) |
| RR-02 | desktop E2E: the engine process is replaced after a request outlives the watchdog limit (use the existing `VIEWDOCS_E2E_ENGINE_CRASH` style hook with a "spin" action, as `apps/vscode/src/engine/worker.ts:74` does) |
| RR-03 | "a docx with 5,000 hyperlinks opens in under 1 s" (budget, not equality); "reading N parts of a package costs O(N)" |
| RR-04 | one case per optional part: the document opens, shows the rest, reports a warning |
| RR-05 | "csv keeps `00123`, `0912345678` and 19-digit ids as text" |
| RR-06 | "renderTile refuses an area beyond maxBitmapSide with LimitError"; a protocol test for a negative or huge `rectPt` |
| RR-07 | "a part with more retained nodes than the cap raises LimitError before memory is exhausted" |
| RR-08 | "a deck with prefix `rel:` and with `r:id` before `id` keeps its slides and sections" |
| RR-09 | "an archive with an encrypted entry is refused once, without asking for a password" |
| RR-11 | "a legacy .doc containing the UTF-16 text `EncryptedPackage` opens as a document" |
| RR-17 | "no line ends between two words joined by U+00A0" for Word and for a slide text box, at several widths (the probe 08 pattern), and "the text layer keeps U+00A0" |
| RR-18 | "dark paper draws the page and ink colours the code names" once the owner decides which pair is intended; the e2e visual baselines for dark paper move with it |

---

## 8. The probes

| File | Covers | Takes |
|---|---|---|
| `read-render-probes/01-read-path.ts` | P1 damaged parts · P2 ZIP encryption flag · P3 lying ZIP size · P4 attribute order and prefix · P5 OLE routing · P6 deck fonts · P7 slide count · P8 heap per XML node · P9 sheet hyperlinks · P10 scoped names | about 25 s |
| `02-render-and-values.ts` | Q1 tile area · Q2 docx hyperlinks · Q3 layout time · Q4 CSV values and cell cap · Q5 relationship prefix · Q6 deck open cost | about 45 s |
| `03-zip-part-cost.ts` | cost of one part read against the entry count | seconds |
| `04-png-bomb.ts` | PNG inflate against its header (peaks near 1.1 GB of memory) | seconds |
| `05-nesting.ts` | RTF, HTML and Markdown nesting | seconds |
| `06-deadline-and-encrypted-pptx.ts` | a deadline against a same-thread open; encrypted `.pptx` | seconds |
| `07-xml-to-pixels-trace.ts` | the stage-by-stage trace of §9: one Word, one Slides and one Sheet sample from detection to pixels or cell text | seconds |
| `08-nbsp-line-breaking.ts` | RR-17: where lines break around a no-break space, Word and Slides | seconds |

The probes build every file in memory from the engine's own test fixtures (`packages/engine-ts/test/fixtures`); they read no real document and
write nothing. `04` and `02` allocate large buffers on purpose: run them on a machine with a few GB free. The 60,000 pt tile case that ended a
probe process is **not** in the file and should not be added back (see the note in `02-render-and-values.ts`).

---

## 9. The logic, branch by branch: from XML to what the user sees

Each format below follows one small sample through the same five stages: **detect** (core) → **decode** (bytes to an XML tree) → **define** (tree
to model: style cascade, units, defaults) → **place** (layout, or the cell rules of core) → **draw** (pixels, or cell text). Every row gives the XML,
the rule the code applies, the conversion and the default, and where it is (`file:line`). The sample outputs are copied from a run of
[`read-render-probes/07-xml-to-pixels-trace.ts`](read-render-probes/07-xml-to-pixels-trace.ts) at `a90ab2b`; nothing is mocked or illustrative.
Line numbers drift: search for the function name if one has moved.

### 9.0 The five stages, and who owns each

| Stage | Owner | What it decides | The rule |
|---|---|---|---|
| **1 Detect** | core `formats/detect-kind.ts`, then the engine again in `dispatch` | which reader opens the bytes | By **content**, the extension is a hint. `PK` → read the ZIP directory names, lower-cased: `word/document.xml` → docx; `xl/workbook.xml` → xlsx; `xl/workbook.bin` → xlsb; `ppt/presentation.xml` → pptx; else ODF `mimetype`; else `document.json` / `canvas.fig`; else any `word/`, `xl/`, `ppt/` folder (damaged package). OLE signature → byte search for stream names (RR-11). `%PDF-<digit>` in the first KiB. Then JSON header, gzip, `{\rtf`, `<!doctype html`. Plain text only by extension and only without NUL bytes in the first 4 KiB. A kind that disagrees with the extension sets `extensionMismatch`; the content wins. `DocumentService.route` then refuses a format the engine does not list |
| **2 Decode** | engine `package/opc.ts`, `package/xml.ts` | bytes → part → tree | §9.1 |
| **3 Define** | engine readers (`word/docx.ts`, `slides/deck.ts`, `sheet/xlsx.ts`) | tree → model, with units in points and the style cascade resolved | §9.2 to §9.4 |
| **4 Place** | engine layout for Word and Slides; **core** `features/grid-view` for Sheets | where each thing goes | §9.2 to §9.4 |
| **5 Draw** | engine rasteriser (Word, Slides: a bitmap); `ui-dom` `sheet-painter.ts` (Sheets: a canvas) | pixels | §9.2 to §9.4 |

Between stages 4 and 5 core checks and plans, and the UI displays: §9.5.

### 9.1 Decode: bytes to an XML tree (every OOXML and ODF part)

| Step | Rule | Where |
|---|---|---|
| Text of a part | BOM `FF FE` → UTF-16 LE; `FE FF` → UTF-16 BE; **anything else UTF-8**. The `encoding="…"` in the XML declaration is not read, so a part declared `windows-1252` is decoded as UTF-8 | `opc.ts:126-134` |
| Byte-order mark in the text | U+FEFF at the start is skipped | `xml.ts:115` |
| Text between tags | kept as a string child **with its whitespace** (no trimming; `xml:space` is not interpreted). Text outside the root element is ignored | `xml.ts:141-147` |
| `<!-- … -->` | skipped; unterminated → `CorruptDocumentError` | `xml.ts:151-154` |
| `<![CDATA[ … ]]>` | literal text, entities not decoded | `xml.ts:156-160` |
| `<?xml … ?>` and other processing instructions | skipped | `xml.ts:162-165` |
| `<!DOCTYPE … [ … ]>` | skipped, one level of `[ ]` honoured; **declared entities are never expanded** (no entity bomb) | `xml.ts:167-177` |
| End tag `</w:p>` | must equal the innermost open element, else `CorruptDocumentError("mismatched XML tags")`; the fast path compares the raw name | `xml.ts:179-197` |
| Start tag | a character-code scanner reads plain `name (ws attr="v")* /?>`; anything unusual (odd whitespace, unquoted values) goes to a general reader. The two must agree on every input (`test/xml-differential.test.ts`) | `xml.ts:67-107, 198-247` |
| Names | reduced to the local part: `w:p` → `p`. Namespace declarations are dropped. **Attributes:** the local name is set only if absent (first wins) and the qualified name is also kept: `w:val="center"` is reachable as `val` and `w:val` (trace below) | `xml.ts:31, 50-57` |
| Entities | `&amp; &lt; &gt; &quot; &apos;` decoded; `&#N;` / `&#xH;` accepted only for 0 < code point ≤ 0x10FFFF and not a surrogate, else removed; **an unknown named entity is left as written** | `xml.ts:17-29` |
| Limits | more than `maxXmlNodes` elements → `LimitError`; depth ≥ `maxXmlDepth` (256) → `LimitError`; a second root → corrupt; the walk is iterative | `xml.ts:234-246` |
| Reading helpers | `onOff`: no `val` → **true**; `0`, `false`, `off`, `none` → false; anything else true. `numAttr`: empty or non-finite → `undefined` so the caller's default applies. `hex6`: exactly six hex digits → `#rrggbb` (lower case), else `undefined` | `xml.ts:276-304`, `color.ts:8` |

### 9.2 Word: from `<w:p>` to pixels

**The sample** (a centred paragraph with a bold red 16 pt word and a plain word):

```xml
<w:p>
  <w:pPr><w:jc w:val="center"/><w:spacing w:before="240" w:after="120"/></w:pPr>
  <w:r><w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="FF0000"/></w:rPr><w:t>Hello</w:t></w:r>
  <w:r><w:t xml:space="preserve"> world</w:t></w:r>
</w:p>
```

**Stage 2, decode** (trace): `p[pPr[jc{"val":"center","w:val":"center"}, spacing{"before":"240","w:before":"240","after":"120","w:after":"120"}], r[rPr[b, sz{"val":"32",…}, color{"val":"FF0000",…}], t["Hello"]], r[t{"space":"preserve","xml:space":"preserve"}[" world"]]]`. The prefix is gone and every attribute is reachable twice.

**Stage 3, define.** `readDocx` (`docx.ts:1220`) reads the main part named by the package's `officeDocument` relationship (fallback `word/document.xml`), then styles, numbering and comments, then the body. For each paragraph `parsePara` (`docx.ts:939`) builds the properties **lowest priority first**, each step overriding the last:

1. built-in `DEFAULT_PARA` and `DEFAULT_RUN` (Calibri 11 pt) →
2. `docDefaults` (`pPrDefault`, `rPrDefault`) →
3. the table style the cell belongs to (whole table, then conditional parts) →
4. the **style chain**: `pStyle` (or the document's default paragraph style when there is none), walked through `basedOn` to the root and applied **root first**, with a `seen` set so a `basedOn` loop cannot hang (`chain`, `docx.ts:108`) →
5. direct `pPr`; for each run also the `rStyle` chain, then the run's own `rPr`.

How each property is decoded (`applyRPr`, `docx.ts:127`; `applyPPr`, `docx.ts:185`; units: twips ÷ 20 = points, half-points ÷ 2, EMU ÷ 12,700):

| XML | Rule | Result in the model |
|---|---|---|
| `<w:rFonts ascii\|hAnsi\|eastAsia>` | the first one present is the font. **Else** an `asciiTheme`/`hAnsiTheme` that starts with `major` → the theme's heading font, otherwise its body font. A symbol font is mapped to Unicode instead of being drawn, and is not reported missing | `font`; others join `model.fonts` (the missing-font check) |
| `<w:sz val>` | **if** 0 < val < 4000: size = val / 2; **else** ignored (the inherited size stays, silently) | `32` → 16 pt |
| `<w:b/>`, `<w:i/>`, `<w:strike/>`, `<w:caps/>`, `<w:smallCaps/>` | `onOff` (§9.1); a toggle overrides **only when the element is present** | `<w:b/>` → bold |
| `<w:color val>` | `auto` → delete the colour (default ink); else `hex6(val)`, invalid → unchanged | `FF0000` → `#ff0000` |
| `<w:u val>` | `none` → off; `words`, `double`/`wavyDouble`, `thick`, `dotted`/`dotDash…`, `dash…`, `wav…` fold into six looks, anything else is a single line; colour `auto` → the text colour | `underline`, `underlineStyle`, `underlineColor` |
| `<w:vertAlign>` | `superscript` → sup, `subscript` → sub, `baseline` → clear | the layout draws it at 65 % size and moves the baseline |
| `<w:vanish/>` | size set to 0 | the layout drops any run whose size is ≤ 0 (`words`, `layout.ts:145`) |
| `<w:spacing val>`, `<w:w val>`, `<w:position val>` | clamped: spacing −20…100 pt, scale 0.01…6, raise ±200 pt; a zero value clears spacing and raise, and 0 or 100 % clears the scale | `spacing`, `scale`, `raise` |
| `<w:jc val>` | `center` → center; `right` or `end` → right; `both` or `distribute` → justify; **anything else** → left | `align` |
| `<w:ind left\|start right\|end firstLine hanging>` | twips → pt; **hanging wins over firstLine** and is stored as a negative first-line indent | `left`, `right`, `firstLine` |
| `<w:spacing before after line lineRule>` | before and after in twips → pt; `line` with rule `exact` → fixed height, `atLeast` → minimum height, **else** (auto) a multiple of `line / 240`. `beforeAutospacing`/`afterAutospacing` force 14 pt, and the reader later removes it before a first paragraph and between two list items | `before`, `after`, `lineExact` \| `lineAtLeast` \| `lineMul` |
| `<w:tabs><w:tab pos val leader>` | `clear` removes an inherited stop; `val` center/right (`end`)/decimal else left; leader dot, hyphen, underscore (`heavy`), middleDot else none; stops sorted by position | `tabs` |
| `<w:pBdr>` | each edge via `borderLine`: `nil`/`none` → no line; `sz` is eighths of a point, clamped 0.25…12; double/triple/thin-thick → double, `dash` → dashed, `dot` → dotted | `borders` |
| heading | style name matches `heading <n>` → level n; style name `title` → 1; else `outlineLvl` + 1 when < 9 | `props.heading` (feeds the outline) |
| `<w:numPr>` | `numId`/`ilvl` (or the style's) → label text and level indents; the list's own indent applies **only when the paragraph has no `ind` of its own** | `label`, `left`, `firstLine` |

What each child of `<w:r>` becomes (`runsOf`, `docx.ts:486`), and what each container does:

| XML | Rule | Result |
|---|---|---|
| `<w:t>`, `<w:delText>` | text, mapped through the symbol-font table if the run's font is one | `text` inline with the run style |
| `<w:tab/>`, `<w:br/>`, `<w:cr/>` | `br type="page"` → page break, `"column"` → column break, anything else a line break | `tab`, `br` |
| `<w:noBreakHyphen/>`, `<w:softHyphen/>`, `<w:sym>` | U+2011; U+00AD (an invisible break point, a hyphen only where a line breaks there); the symbol's character | `text` |
| `<w:footnoteReference id>` | numbered **by order of first reference**, separately for foot- and endnotes; drawn superscript | `noteref` |
| `<w:drawing>`, `<w:pict>`, `<w:object>` | picture, chart, SmartArt, shape or VML; an OLE object shows its preview; nothing drawable → warning `object-not-drawn` | `image` / `vector` |
| `<w:fldChar begin\|separate\|end>`, `<w:instrText>` | a **stack** of open fields (at most 32): `begin` pushes, instruction text goes to the innermost field whose result has not started, `separate` starts the result, `end` pops. `PAGE` and `NUMPAGES` are live: their stored result is dropped and the value is filled in when the line is drawn | `field-begin` … `field-end` |
| `<w:hyperlink r:id \| anchor>` | `r:id` → the relationship, **only if external** (its URL); else `anchor` → `#anchor`; the children are read with that link | link on the inlines |
| `<w:fldSimple instr>` | like a complex field; a `HYPERLINK` instruction links its result | same |
| `<w:ins>`, `<w:del>` (and `moveTo`, `moveFrom`) | content kept, marked `ins` or `del` | shown only with markup on |
| `<w:sdt>`, `<w:smartTag>`, `<w:customXml>` | transparent: their children are read in place | — |
| `<mc:AlternateContent>` | `chooseAlternate`: the branch the engine understands (Choice, else Fallback) is read as if written in place | — |
| `<m:oMath>`, `<m:oMathPara>` | an equation inline, or one per line with its justification | `vector` |
| anything else (proofing marks, permissions) | ignored | — |

The model for the sample (trace): paragraph props `{"align":"center","before":12,"after":6,"lineMul":1}`; inlines `[{text:"Hello", font:"Calibri", size:16, bold:true, color:"#ff0000"}, {text:" world", font:"Calibri", size:11, bold:false}]`; section `{w:612, h:792, left:72, top:72}`. Check: `240 / 20 = 12`, `120 / 20 = 6`, `32 / 2 = 16`, `12240 / 20 = 612`, `1440 / 20 = 72`.

**Stage 4, place** (`layout.ts`). The layout is whole-document and synchronous (RR-02, RR-03). For every paragraph:

| Step | Rule | Where |
|---|---|---|
| **Atoms** | text is split with `/(\s+)/` into words and spaces (**this is where RR-17 lives**); a run of spaces is capped at 8; `caps` upper-cases; `smallCaps` draws lower-case letters as capitals at 80 % size; soft hyphens become break points and are removed from the text; the list label and a tab to the text indent come first; a deleted run is dropped with markup off; pictures wider than the text are scaled down proportionally | `toAtoms`, `layout.ts:137-234` |
| **Line break** (greedy) | an atom goes on the line **unless** `x + width (+ glued pieces) > limit` **and** the line already holds something other than a space. Then: **if** the word can be hyphenated (a soft hyphen, or automatic hyphenation when the document asks, outside the hyphenation zone and under the consecutive-hyphen limit) its head stays and the rest wraps; **else** the line ends. A word wider than the whole line is split by characters. Spaces at the start of a line are dropped, trailing spaces never count | `breakLines`, `layout.ts:237-385` |
| **Tabs** | the first custom stop right of the position; else the hanging indent; else the next multiple of 36 pt. Centre, right and decimal stops are resolved when their segment ends | `layout.ts:329-335, 269-289` |
| **Line height** | natural = ascent + descent + line gap of the largest font on the line; a line with a picture uses the picture's height; `lineExact` → that height; `lineAtLeast` → at least that; else natural × `lineMul` (snapped to the document grid when there is one) | `lineHeight`, `layout.ts:410-420` |
| **Align** | centre: shift = (available − used) / 2; right: shift = available − used; justify (not on the last line, not before a forced break): the free space is shared equally between inner spaces; right-to-left paragraphs swap left and right and reorder the line (UAX #9) | `drawLine`, `layout.ts:488-511` |
| **Baseline** | line top + (line height − natural) / 2 + gap / 2 + ascent; superscript moves up 0.35 × size, subscript down 0.15 × size, `position` adds its shift | `layout.ts:513, 557` |
| **Items** | neighbouring atoms with the same style and link are merged into one `text` item; a highlight is a rect behind it; a link draws in `#0563c1` and underlined when the run has no colour of its own, and adds a link region | `layout.ts:542-564` |
| **Pagination** | per line unit: a new page when it is the first, the section changes, a break is forced or `pageBreakBefore` applies; it **fits** when `y + h ≤ bottom + 0.01` **or** the page is still empty (so an oversize unit is placed instead of looping); widow/orphan control and keep-lines/keep-with-next push a unit to the next page by treating it as not fitting; a table row taller than the room splits when more than 24 pt remain; past `maxPages` the layout stops and flags `truncated`. A second pass draws headers, footers (first/even variants), footnotes, line numbers and page numbers | `paginate`, `layout.ts:771-956` |

The trace: the text area is 612 − 2 × 72 = 468 pt wide; the two atoms are 34.61 + 28.29 = 62.90 pt, so the centred line starts at `72 + (468 − 62.90) / 2 = 274.55`, exactly the first item's `x`. The line top is `72 + 12` (top margin + `before`) = 84 (the text-layer run's `y`), and the baseline `99.23 = 84 + 15.23` where 15.23 is the 16 pt font's ascent. Scene items: `text x=274.55 y=99.23 "Hello" 16pt bold #ff0000 width 34.61` and `text x=309.16 y=99.23 " world" 11pt #000000 width 28.29`.

**Stage 5, draw.** Core first plans the bitmap, then the engine draws exactly that many pixels (`coordinates.ts`, `scene/render-scene.ts`):

| Step | Rule | Where |
|---|---|---|
| **Scale** | device px per point = zoom × devicePixelRatio × 96 / 72; the size is `ceil(width × scale)`, and core plans at `scale × (1 − 1e-9)` so a whole-number size does not round up one pixel | `renderScale`, `planBitmap` |
| **Font** | `fonts.resolve(family, bold, italic)`: the family itself → its metric substitute (Calibri → Carlito, Cambria → Caladea, Arial → Liberation Sans, …) → a generic by name (mono, serif, else Carlito) → Liberation Sans → any registered face. A missing bold or italic is **synthesised** (bold: every glyph advances 0.02 × the font size more and the outline is also stroked thinly; italic: a shear of 0.2) | `font-db.ts:94-137`, `render-scene.ts:540-576` |
| **Glyphs** | per character: the face's glyph, else the same character from another face (`glyphFallback`); kerning with the previous glyph; the TrueType outline (quadratic contours, each curve flattened in 4 steps) is transformed to device pixels and filled by the signed-area rasteriser | `render-scene.ts:556-575, 591-618` |
| **Baseline snap** | for upright text the baseline is moved onto a whole device pixel row, so flat letter bottoms are crisp; horizontal positions are untouched | `render-scene.ts:548-549` |
| **Boxes and rules** | a plain filled box without radius, stroke or shadow is filled on whole pixels; a horizontal or vertical rule is moved so one edge lies on a pixel boundary | `render-scene.ts:488, 497` |
| **Paper theme** | `light`: colours unchanged. `sepia`: lightness > 0.92 → the paper colour, < 0.15 → the ink colour, else unchanged. `dark`: lightness is inverted with the hue kept (black → white, white → black), **pictures are never remapped**. The page is the scene's own background (`#ffffff` for every Word and Slides scene) put through the same mapping, so **in dark mode it is `#000000` and black text becomes `#ffffff`**, not the `#1e1e1e` and `#e6e6e6` listed in `PAPER_COLORS` (those are used only for a scene without a background; RR-18) | `scene/paper.ts:13-34`, `render-scene.ts:83-85` |
| **A picture that cannot be decoded** | a grey box (`#e0e0e0`) keeps the layout visible | `render-scene.ts:517` |

The trace: scale 2.666667 → bitmap 1,632 × 2,112 = what `planBitmap` said (so the UI can show it 1:1); the ink sits in the box x 734–897, y 235–265 px, which is `(274.55 … 337.45) × 2.667` and the baseline 99.23 pt × 2.667 = 264.6 px; 1,810 ink pixels on light paper and 1,729 on dark; the page pixel is `#ffffff` on light, `#000000` on dark and `#f4ecd8` on sepia (probe 07).

### 9.3 Slides: from `<p:sp>` to pixels

**The sample** (a filled text box with a centred bold 24 pt title):

```xml
<p:sp>
  <p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
  <p:spPr><a:xfrm><a:off x="914400" y="457200"/><a:ext cx="4572000" cy="914400"/></a:xfrm>
          <a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="DDEEFF"/></a:solidFill></p:spPr>
  <p:txBody><a:bodyPr anchor="ctr"/>
    <a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="2400" b="1"><a:solidFill><a:srgbClr val="003366"/></a:solidFill></a:rPr>
      <a:t>Quarterly plan</a:t></a:r></a:p></p:txBody>
</p:sp>
```

**Stage 3, define** (`readPptx`, `deck.ts:192`, at open, for every slide): slide size from `sldSz` in EMU ÷ 12,700 (default 9,144,000 × 6,858,000 = **720 × 540 pt**; a side under 10 or over 14,400 pt → `CorruptDocumentError`); slides in `sldIdLst` order, each found through its `r:id` (a missing part is skipped with `part-missing`: RR-08); `hidden` is `show="0"`; the **title** is the text of the `title`/`ctrTitle` placeholder, else the first shape's text; notes are the body placeholder of the notes slide; transitions and the animation click groups are read from `p:transition` and `p:timing`; sections and custom shows are matched by slide id and relationship id. The trace: `{"slideSizePt":{"w":720,"h":540},"slides":1,"slide0":{"hidden":false,"title":"Quarterly plan","clickGroups":1}}`.

**Stages 4 and 5, place and draw** (`renderSlide`, `render.ts:729`, on first use of a slide; there is no separate layout engine, text is placed while the shapes are drawn):

| Step | Rule | Where |
|---|---|---|
| **Theme and colours** | the master's theme file gives colours and fonts; the master's `clrMap` maps `bg1`, `tx1`, … to them; a layout's `overrideClrMapping` replaces entries | `render.ts:735-739` |
| **Background** | first that exists: the slide's, the layout's, the master's (explicit fill; a gradient uses its first stop; else a `bgRef` colour), else `#ffffff` | `render.ts:674-684, 743` |
| **Master and layout decorations** | their **non-placeholder** shapes are drawn first, underneath, with their shape ids removed; skipped when the slide or the layout says `showMasterSp="0"`. Placeholders of master and layout are never drawn, only used for inheritance | `render.ts:741-758` |
| **Order** | the slide's tree is drawn in document order, so later shapes are on top. Groups map child coordinates: scale = ext ÷ chExt, offset aligns the origins; nesting deeper than 32 is cut; `AlternateContent` uses the first `Choice` | `render.ts:642-671` |
| **Position** | `xfrm`: `off`/`ext` in EMU ÷ 12,700 → points, `rot` in 60,000ths of a degree, `flipH`/`flipV`. A shape with no `xfrm` takes the one of the matching placeholder in the layout, then the master; with none it is **not drawn** | `render.ts:50-60, 416-417` |
| **Placeholder match** | same `idx` and same type, else same type; `ctrTitle` counts as `title` and `subTitle` as `body` | `render.ts:155-161` |
| **Fill** | own fill → the placeholder's fill in the layout → in the master → the style reference when `fillRef idx > 0`. **Outline:** own line (`none` means no outline) → the style's `lnRef` colour when `idx > 0`. Hidden shapes (`hidden="1"`) are skipped | `render.ts:421-432` |
| **Geometry** | a line preset or a connector → a line corner to corner honouring the flips, with arrowheads; otherwise the preset geometry, or a custom path scaled into the box. Outer shadow, glow, soft edge and reflection are drawn; **other effects are not, and add the warning `effect-not-drawn`** | `render.ts:433-450` |
| **Text box insets** | `lIns`/`rIns` default 91,440 EMU = 7.2 pt, `tIns`/`bIns` 45,720 = 3.6 pt; the text width is the box minus the insets (at least 4 pt) | `render.ts:199-201` |
| **Vertical anchor** | the `anchor` attribute, **else** `ctr` for a title or centred title, `t` for everything else; `wrap="none"` turns wrapping off | `render.ts:203-204` |
| **Style cascade for text** | lowest first: the master's `txStyles` for the placeholder's kind (title, body or other), the master placeholder's `lstStyle`, the layout placeholder's, the shape's own, then the paragraph's `pPr`; the level is `lvl + 1` (`lvl1pPr` …) | `render.ts:209-224` |
| **Run properties** | `sz` ÷ 100 = points (0 < sz < 400000), default **18 pt**; `b`, `i` as `1`/`true`; `baseline` ÷ 100,000 is a shift (smaller by 33 %); colour = the first solid or the first gradient stop; font `+mj-lt`/`+mn-lt` → theme heading/body font; a hyperlink without a colour uses the theme's `hlink` or `#0563c1` | `render.ts:95-110, 233-239` |
| **Bullets** | `buNone` → none; `buChar` → that character; `buAutoNum` → a counter per level (reset by an unnumbered paragraph), written as arabic, roman or letters with the scheme's punctuation; no bullet on an empty paragraph | `render.ts:85-88, 251-255` |
| **Line break** | words and spaces measured separately; greedy: break when `x + width > box width` and the line holds a word, unless `wrap="none"` | `render.ts:241-265` |
| **Autofit** | the stored `normAutofit fontScale` (÷ 100,000) if present; **else**, when `normAutofit` is there and the text is taller than the box, the font scale is multiplied by 0.9 up to six times (down to about 0.53) | `render.ts:279-283` |
| **Line height and spacing** | `spcPts` (÷ 100) is absolute; else natural (ascent + descent + gap, or 1.2 × size) × `max(0.5, lnSpc − lnSpcReduction)`; space before and after in points or as a share of 1.2 × size | `render.ts:268-273` |
| **Baseline and alignment** | line baseline = **line top + 0.8 × line height** (a constant: an approximation, Word's path uses the font's ascent); `ctr` → `marL + (width − marL − line width) / 2`, `r` → `width − line width`, else `marL`; the bullet sits at `marL + indent` | `render.ts:291-298` |
| **Hit test, links, media** | each shape records its rect for hit testing and its hyperlink; media is returned as bytes and rectangles, played by the UI | `render.ts:463-466` |

The trace (EMU → points): the box is `914400 / 12700 = 72`, `457200 / 12700 = 36`, `4572000 / 12700 = 360`, `914400 / 12700 = 72` → `rect x=72 y=36 w=360 h=72 fill #ddeeff`. The text: width = 360 − 14.4 = 345.6; the line is 144.8 pt wide; `x = 72 + 7.2 + (345.6 − 144.8) / 2 = 179.58` (the item's `x`); the box is centred (`ctr`), so the one 29.3 pt line starts at `36 + 3.6 + (64.8 − 29.3) / 2 = 57.35`, and `baseline = 57.35 + 0.8 × 29.3 = 80.79` (the item's `y`). Item: `text x=179.58 y=80.79 "Quarterly plan" 24pt bold #003366`. The raster draws it through the same `drawItem` as Word (§9.2 stage 5): 720 × 540 px at scale 1, ink in x 180–323, y 64–84.

### 9.4 Sheets: from `<c>` to a cell on screen

**The sample** (one row, eight cells; styles map to `General`, `#,##0.00;[Red]-#,##0.00`, the built-in date `m/d/yyyy` and `0.00%`):

```xml
<c r="A1" t="inlineStr"><is><t>Hello</t></is></c>   <c r="B1" s="1"><v>-1234.5</v></c>   <c r="C1" s="2"><v>45000</v></c>
<c r="D1" s="3"><v>0.256</v></c>   <c r="E1"><v>123456789012</v></c>   <c r="F1" t="b"><v>1</v></c>
<c r="G1" t="e"><v>#DIV/0!</v></c>   <c r="H1" s="1"><f>B1*2</f><v>-2469</v></c>
```

**Stage 3, define** (`readRow`, `xlsx.ts:333`; rows are streamed and dropped, `readSheetPart`):

| XML | Rule | Result (`raw`) |
|---|---|---|
| address `r="B1"` | parsed to row and column; **no `r`** → follows the previous cell or row; outside 1,048,576 × 16,384 → ignored | position |
| `t="s"` | `v` is an index into the shared strings; **a bad index shows an empty string** | `{t:"s", v}` |
| `t="str"`, `t="inlineStr"` | the formula string, or the inline text (`textOf`, RR-16 notes its phonetic runs) | `{t:"s"}` |
| `t="b"` | `v === "1"` | `{t:"b"}` |
| `t="e"` | the error text as written | `{t:"e"}` |
| `t="d"` | an ISO date → a serial number relative to 1899-12-30 (1904-01-01 when the workbook uses the 1904 system); **unparsable → text** | `{t:"n"}` |
| no `t` (number), or `t="n"` | `Number(v)`; **finite → number, else the text as written**; no `v` → blank (kept only if it has a style) | `{t:"n"}` / `{t:"s"}` |
| `<f>` | the formula text is kept for the cell panel; the **cached `v` is what is shown** (recalculation is off by default). A shared formula (`t="shared" si`): the master stores the text, the children get a copy shifted by their distance from the master | `formula` |
| style `s` | an index into `cellXfs`; its number format is `formats.get(id)` for ids ≥ 164 (the `numFmts` of the file), **else** the built-in table, **else** `General` | `numFmt` |

The model (trace): `A1 raw s "Hello"`, `B1 n -1234.5 style 1 "#,##0.00;[Red]-#,##0.00"`, `C1 n 45000 "m/d/yyyy"`, `D1 n 0.256 "0.00%"`, `E1 n 123456789012 General`, `F1 b true`, `G1 e "#DIV/0!"`, `H1 n -2469 formula B1*2`.

**Stage 4, place and format** (`SheetView.format` → `formatValue`, `numfmt.ts:437`). The engine turns each stored value into the **text the cell shows**:

| Case | Rule |
|---|---|
| boolean | always `TRUE` / `FALSE` |
| text value | the format's text section (the one with `@`) if any, else the text as is |
| `General` | 0 → `0`; non-finite → `#NUM!`; magnitude ≥ 1e11 or < 1e-9 → scientific with up to 5 decimals and a two-digit exponent (`1.23457E+11`); else at most 10 significant digits, no trailing zeros |
| section choice | conditions (`[>100]`…) first: the first section whose condition holds, else the first without one; **no conditions**: 1 section for every value; 2 sections = positive and zero / negative; 3 sections = positive / negative / zero |
| date or time section | the number is a serial date (1900 or 1904 system) → the date parts; a value that is not a valid date → `##########` |
| number section | `%` multiplies by 100 each; commas after the last digit placeholder divide by 1,000 each; rounding is done in decimal (so `1.005` → `1.01` like Excel); a lone section shows its own minus sign, a dedicated negative section supplies its own |
| colour | `[Red]` and the other colour codes pass through as `color` to the painter |

The result (trace): `-1,234.50` in red (`#ff0000`), `3/15/2023`, `25.60%`, `1.23457E+11`, `TRUE`, `#DIV/0!`, `-2,469.00` in red. The same formatter alone: `formatValue(1234.5, "General")` → `1234.5`; `(1e12, "General")` → `1E+12`; `(45000, "yyyy-mm-dd")` → `2023-03-15`; `(0, "0;-0;\"zero\"")` → `zero`, `(7, …)` → `7`.

**Core's decisions** (`features/grid-view`, called by the painter) and the **painter** (`ui-dom/src/viewers/sheet-painter.ts`):

| Decision | Rule | Result in the trace |
|---|---|---|
| **Which cells to ask for** | the visible range plus a prefetch margin on each side; if the area exceeds `maxCellWindow` the margin is dropped, then rows are cut so it fits (`planGridWindow`); the engine refuses a larger window with `LimitError("maxCellWindow")` | — |
| **Alignment** (`effectiveAlign`) | an explicit `left`/`center`/`right` wins; `centerContinuous` and `distributed` → centre; an **error**, `TRUE` or `FALSE` → centre; **else** a numeric cell → right, text → left | `Hello` left; numbers right; `TRUE` and `#DIV/0!` centre |
| **Hashes** (`shouldShowHashes`) | a **numeric** cell whose text is wider than the column (the painter passes column − 4 px) shows `###`; text is clipped instead | a 56 px number in a 40 px column → `true`; the same widths for text → `false` |
| **Spill** (`overflowColumns`) | only for left-aligned, unwrapped text: it borrows the empty cells to its right until the text fits or a non-empty cell stops it | 150 px text, 64 px columns, empty neighbours → 2 columns; with B1 filled → 0 |
| **Layers** | background: the search mark, else the conditional-format fill (colour scale, rule), else the style fill; then gridlines; then the text (clipped to the cell or the spilled width); then the borders. Data bars sit behind the text; icons and sparklines are drawn in their cell | — |
| **Text colour** | conditional-format font colour → the number format's colour (`[Red]`) → the style's font colour → the palette's ink | B1 and H1 red |
| **Vertical position** | top → 10 px below the top, bottom (or no style) → 10 px above the bottom, else the middle | — |
| **Wrap** | greedy words into the cell width, centred vertically when it fits, else from the top; clipped by the cell | — |

### 9.5 Who checks, who defines, who displays

| Concern | Core (check, define, plan) | Engine (decode, resolve, draw) | UI (display) |
|---|---|---|---|
| **Size and kind** | hard size limit before reading; soft limit asks the user; `detectKind` routes; the engine must list the format; password loop (at most 5 engine calls) | `maxFileBytes` again; `OpcPackage` limits; typed errors only | dialogs |
| **Units** | the only place that converts points ↔ device pixels (`paged-view/coordinates.ts`); grid units (`grid-view/units.ts`) | points in the scene; CSS px at 96 dpi for sheets; EMU ÷ 12,700, twips ÷ 20 in the readers | — |
| **Bitmap** | `RenderService.validate`: index in range, `scale ≤ maxRenderScale`, `ceil(size × scale) ≤ maxBitmapSide` (RR-06 for tiles); `planBitmap` gives the whole-pixel size; cache key = document, index, exact scale, view, tile | rasterises exactly the planned size | `drawBitmap`: `putImageData`, canvas CSS size = bitmap ÷ devicePixelRatio, so every bitmap pixel is a device pixel |
| **Text** | `findInText` on the text layer; selection from runs | `textRuns` with character edges (the layer for selection, search and screen readers) | hidden text layer over the canvas |
| **Fonts** | `FontService` registers the pack; shows the missing-font notice (RR-10) | `FontDb.resolve`: substitute, generic, synthesise | — |
| **Sheets** | window plan and cap; align, hashes, spill rules | cell text, geometry, objects | canvas painter draws what core decided |

### 9.6 Text-based formats: the decode branch

Plain text, CSV, Markdown and HTML do not go through the XML parser. `decodeText` (`formats/decode-text.ts`) decides the characters: **if** the first bytes are `FF FE` → UTF-16 LE; `FE FF` → UTF-16 BE; `EF BB BF` → UTF-8 without the mark; **else** try a strict UTF-8 decode; **if** that throws (an invalid sequence) → Windows-1252 (the 0x80–0x9F range mapped, the rest as Latin-1). Nothing else is tried (RR-14). Then:

- **txt**: line endings normalised, one paragraph per line, tabs kept as tab stops (`text.ts`).
- **csv/tsv**: the delimiter of a `.csv` is the most frequent of `,`, tab, `;` in the first line (comma on a tie); `"` quoting with `""` as an escaped quote; CR, LF and CRLF end a row; a field that matches `-?digits[.digits][e±n]` becomes a number (RR-05); more than `maxCellWindow × 100` cells aborts (RR-13); rows past 1,048,576 or columns past 16,384 are dropped (`csv.ts:34-50`).
- **html, md, rtf**: iterative readers that build the same Word model; the 2 M-group RTF and 500 k-element HTML probes (§2) did not break them.

### 9.7 What reading the logic this closely turned up

**RR-17: the no-break space.** `toAtoms` (`layout.ts:152`) and the slide text builder (`slides/render.ts:241`) both split with `/(\s+)/`, and **a space atom is rebuilt as `" "` (ASCII)** (`layout.ts:155`, `render.ts:243`). In JavaScript `\s` also matches U+00A0 (no-break space), U+2007, U+202F (narrow no-break space) and U+3000. Word and PowerPoint never break a line at U+00A0. Probe 08 lays out `AAAAAAAAAA<U+00A0>BBBBBBBBBB ` repeated: **3 of 7 Word lines end after the first word of a pair**, and at box widths 345 to 390 pt **5 of 10 slide lines do** (at 300 to 330 pt and 405 to 420 pt the breaks happen to fall at the ordinary space, so the defect depends on the width). The text layer and copy also receive an ordinary space instead of U+00A0. Real documents use it for "10 km", "€ 100", French `« mot : »` and fixed names; Word documents contain it often. **Fix:** split with `/([^\S   ]+)/` (whitespace except those three) and keep the original character in the atom.

**Other things the logic read showed** (traced, not fixed here; small):

- `w:sz` outside 0 < sz < 4000 half-points is ignored silently, so an invalid size shows at the inherited size (`docx.ts:141`); a slide `sz` outside 0 < sz < 400000 likewise.
- `xml:space` is not interpreted: whitespace inside `<w:t>` and `<a:t>` is always kept (a run of up to 8 spaces stays 8 spaces, longer ones become 8). A pretty-printed file with indentation inside a text element shows it.
- The slide baseline is a constant 0.8 × line height (`slides/render.ts:292`), where the Word path uses the font's ascent: the same text at the same size sits a little differently in the two kinds.
- A part's `encoding="…"` is never read (§9.1): only the byte-order mark and UTF-8 are tried.
- **RR-18, dark paper.** `mapColor` in `dark` inverts lightness (`k = 1 − max − min` added to each channel), so white becomes `#000000` and black becomes `#ffffff`; `sepia` instead snaps near-white to its paper colour and near-black to its ink colour. The dark constants (`#1e1e1e`, `#e6e6e6`) are used only when a scene has no background, which no Word or Slides scene does. The e2e visual baselines record what is drawn today, so changing it moves them.
- In Word, a paragraph that holds only floating pictures gets one empty text atom so it keeps the height of its paragraph mark (`docx.ts:1006-1007`): correct, but it is why such a paragraph is not zero-height.
