# Porting follow-ups (backlog after ADR 0018)

Things the backlog round (plan §8.1) could not finish or could only partly verify. Each entry says what is
missing, why, and the suggested solution. Owner decisions are marked **Owner**.

Status values: **open** (not done), **partial** (works, with a named gap), **verify** (done, but not checked
against files produced by Microsoft Office).

## Summary

| § | Area | Status | Main gap | Blocked on |
|---|---|---|---|---|
| 1 | Legacy encryption (`.doc`, `.xls`) | verify + open | no Office-made samples; `.xls` XOR obfuscation refused | samples from someone with Office |
| 2 | Embedded fonts | partial | MicroType Express and CFF outlines | work (CFF: M, MTX: M–L) |
| 3 | Word page decorations | partial | VML shapes and picture watermarks, art borders | work (VML reader: M) |
| 4 | EMF/WMF pictures | partial | dx advances, clipping, hatches, EMF+, sheet images | work (S–M each; EMF+: L) |
| 5 | Legacy `.doc` drawing objects | open | floating 0x08 objects, list numbering | work (M each) |
| 6 | Sheet comments and conditional formats | open (CF in `.xls`/`.xlsb`) | binary formula (rgce) decoder | work (M–L), no reference |
| 7 | Slide animation details | partial | paragraph builds, easing, repeat | work (S–M) |
| 8 | Shape effects | partial | text inside effects, inner shadows, theme effect styles | work (S–M) |
| 9 | Word equations | partial | MATH table not used yet (Noto Sans Math is now bundled), no display wrapping | work (M) |
| 10 | Right-to-left text and complex scripts | partial | no shaping (Arabic joining, Indic) | **Owner**: ADR 0019 (harfbuzzjs, Noto fonts) |
| 11 | 3-D transitions and Morph | partial | particle/curl transitions, Morph geometry | work (M–L) |
| 12 | Word text boxes, shapes and groups | partial | text rectangles of presets, wrap polygons, turned pictures | work (S–M each) |
| 13 | Word view fidelity (tables, VML, fields, sections, hyphenation) | verify | not compared with Word; CJK character grid and kinsoku | samples rendered by Word; **Owner**: a CJK font |

Owner decisions needed: ADR 0019 (a WebAssembly shaper and new font assets), a math font for §9, and samples
made with Microsoft Office for §1. Everything else is engineering work sized above.

---

## 1. Legacy encryption (`.doc`, `.xls`): **verify** + one **open** gap

**What was done.** `crypto/rc4.ts` implements MD5, RC4, the RC4 (1.1) and RC4 CryptoAPI (2/3/4 . 2) headers with
password verification, and Word's XOR obfuscation. `.doc` decrypts the WordDocument and Table streams; `.xls`
decrypts BIFF8 record data after FILEPASS.

**Why it needs a follow-up.**

- The tests use encrypted files built by our own fixture code (`test/fixtures/binary.ts`). The RC4 and MD5/SHA-1
  steps there are independent of the engine (`node:crypto` hashes, a separate RC4), so a mistake in only one side
  would show. But both sides follow the same reading of the specifications, so a shared misreading would not.
- `.doc` follows the reference (`$WORDCRAFT docbin::crypt`), which was tested upstream against real Word files.
- `.xls` has **no reference**: GridCraft refuses encrypted `.xls`. The rules (keystream by absolute stream
  position, 1024-byte blocks, BOF/FILEPASS/INTERFACEHDR/USREXCL/FILELOCK/RRDINFO/RRDHEAD and the BOUNDSHEET
  position left plain) come from [MS-XLS] 2.2.10.
- The XOR-obfuscation test builds its file with the engine's own `xorVerifier`/`xorArray`, so it only checks the
  plumbing, not the key derivation.
- **Open:** `.xls` files protected with XOR obfuscation (FILEPASS type 0) are refused with
  `UnsupportedFormatError("xls-xor-obfuscation")`. Excel has not written them since Excel 97's default changed;
  the method needs per-record rotation rules that have no reference implementation here.

**Suggested solution.**

1. Add redistributable samples to the corpus: one `.doc` and one `.xls` saved by Word/Excel with "Encrypt with
   password" (RC4 CryptoAPI is Office 2003+'s default), plus a Word 95-style XOR-obfuscated `.doc`. The owner or a
   contributor with Office creates them; record the password in `MANIFEST.md`.
2. Add one test per sample: wrong password refused, right password opens, text/cells equal.
3. If an `.xls` sample fails, compare with `msoffcrypto-tool` (MIT, Python) on the same file to locate the
   difference (block size, plain records, position base).
4. `.xls` XOR obfuscation: implement only if a real file turns up ([MS-XLS] 2.2.10.2 and [MS-OFFCRYPTO] 2.3.7.2,
   method 1 with record-type rotation).

---

## 2. Embedded fonts: **partial**

**What was done.** Word `.odttf` parts are de-obfuscated with their `w:fontKey` and PowerPoint `.fntdata` parts are
unwrapped (plain TrueType or uncompressed Embedded OpenType). They go into a per-document font database
(`FontDb.withDocumentFonts`), so they never leak into other documents.

**Gaps and why.**

- **MicroType Express (MTX) compressed EOT** `.fntdata` parts are not loaded; they produce the `font-not-loaded`
  warning. MTX is a compression format (W3C submission, 2008) with its own Lempel-Ziv variant and glyph-table
  transformation. The reference (`$DECKCRAFT fonts::embedded_sfnt`) does not decode it either.
- **CFF-flavoured OpenType** (`OTTO` header) faces are accepted by the unwrapping step but cannot be drawn:
  `fonts/truetype.ts` only reads `glyf` outlines, so `FontDb.add` skips them and text falls back to a substitute.
- Fonts embedded in `.doc` (Word 97-2003 stores them in the `ObjectPool`) and in `.odt` are not read.

**Suggested solution.**

1. CFF: add a CFF/CFF2 charstring interpreter (Type 2 charstrings → cubic outlines) behind `parseTrueType`
   (`fonts/cff.ts`); the rasteriser already flattens cubics. Size: M. Test with an OFL CFF font (Source Sans 3).
2. MTX: port a decoder (reference: the W3C MTX submission; `libeot` is MPL-2.0 and can guide the port). Size: M–L.
   Only worth it once a real deck with MTX fonts is in the corpus.
3. `.odt`: read `office:font-face-decls` with `svg:font-face-src` parts in `Fonts/`; small once needed.

---

## 3. Word page decorations: **partial**

**What was done.** Page borders (F-WORD-28), line numbers (F-WORD-29), drop caps (F-WORD-30) and Word's text
watermark (F-WORD-31), each following the WordCraft reference.

**Gaps and why.**

- **Picture watermarks** (Design › Watermark › Picture) are a VML `v:shape` with `v:imagedata` in the header. VML
  shapes in general (`w:pict`: text boxes, lines, legacy WordArt other than the watermark) are still reported as
  `object-not-drawn`, because the engine has no VML reader yet; only the watermark shape is recognised.
- **Page border art** (`w:pgBorders` edges with `w:val` art names such as `apples`) draw as plain lines: the art
  borders are bitmaps Word ships, which cannot be bundled (proprietary assets, convention rule 9).
- **Drop-cap size** comes from the run size Word stores; a document whose cap run has no explicit size gets the
  paragraph font size, so the letter does not fill the dropped lines.
- **Line numbers in tables and text boxes** are not drawn (Word doesn't number them either, except in some
  compatibility modes).

**Suggested solution.**

1. Port the VML subset WordCraft reads (`$WORDCRAFT docx read/story/vml.rs`: `v:shape`, `v:rect`, `v:line`,
   `v:imagedata`, `v:textbox`) into `word/vml.ts`, mapping shapes to the existing vector inline (positioned with
   the same `mso-position-*` rules). Picture watermarks then fall out: an image float centred on the margins with
   the washout effect (brightness 85 %, contrast 15 %). Size: M.
2. Art borders: draw a neutral dashed or double rule in their place and report `effect-not-drawn`. Size: S.
3. Drop caps without a size: compute the size so the cap height spans `w:lines` lines (cap height ≈ 0.7 em). S.

---

## 4. EMF/WMF pictures: **partial**

**What was done.** `image/metafile.ts` ports `$WORDCRAFT metafile`: EMF and WMF (placeable and plain) records for
mapping modes, world transforms, the object table and DC stack, pens, brushes, fonts, lines, polygons, Béziers,
rectangles, ellipses, arcs/chords/pies, path brackets, bitmaps (BITBLT, STRETCHBLT, STRETCHDIBITS,
SETDIBITSTODEVICE, ALPHABLEND, WMF DIB records) and EXTTEXTOUTW. Word and slide pictures use it; the same caps as the
reference apply (items, objects, pixels, stack depth, path size, bytes).

While testing it, a real bug in the image sampler was fixed: the half pixel before the first source pixel mixed
in the second pixel instead of clamping, which showed on every picture's left and top edge when upscaled.

**Gaps and why.**

- **Per-character advances** (the EMF `dx` array) are not used: scene text items have one width per run, so text in
  a metafile is drawn with the font's own advances and may be wider or narrower than in Office.
- **EMF+ records** (GDI+ drawing inside `EMR_COMMENT`) are ignored, as in the reference. Dual EMF+/EMF files draw from
  their EMF fallback records; EMF+-only files draw nothing.
- **Clipping regions**, hatch and pattern brushes, and dashed pen styles are not drawn (shapes are not clipped;
  hatched fills draw nothing; dashed lines are solid).
- **Sheet images** in EMF/WMF are passed to the UI as bytes with MIME `image/x-emf`/`image/x-wmf`, which browsers
  cannot decode.
- Word **VML pictures** (`w:pict` with `v:imagedata`) are still not drawn (see §3).

**Suggested solution.**

1. `dx`: add an optional `advances` array to scene text items and place glyphs by it in `render-scene.ts`. Size: S.
2. Clipping: track `INTERSECTCLIPRECT`/`EXTSELECTCLIPRGN` as a clip rectangle per item, then reuse the per-pixel
   visibility function of the animation masks. Size: M.
3. Sheets: in `SheetHandle.objects`, convert EMF/WMF images into chart-like drawing primitives
   (`metafileItems` already produces scene items; map them to core `DrawItem`s). Size: S.
4. EMF+: port only if a corpus file needs it; the record set is large (see [MS-EMFPLUS]). Size: L.

---

## 5. Legacy `.doc` drawing objects: **open**

**What was done.** The `.doc` reader now resolves the style sheet (STSH base chains for paragraph and character
properties, headings by style name), the font table (SttbfFfn, `sprmCRgFtc0`), and inline pictures (PICF in the
Data stream; PNG, JPEG, DIB and compressed EMF/WMF BLIPs, crops), ported from `$WORDCRAFT docbin`.

**Gaps and why.**

- **Floating drawn objects** (character 0x08: pictures, text boxes and shapes anchored with FSPA in the PlcSpaMom
  table, drawn from the OfficeArt drawing group in the Table stream) are still skipped with `image-skipped`. The
  reference handles them in `docbin::drawing` (about 280 lines) plus the OfficeArt group parser.
- **BLIP formats**: TIFF and PICT BLIPs are not decodable here (the reference shows a placeholder too); DIB BLIPs
  draw only when the BMP decoder supports their depth (24 and 32 bit).
- **List numbering** (LSTF/LVL in the Table stream) is not read, so `.doc` list paragraphs have no labels.

**Suggested solution.**

1. Port `docbin::drawing`: read PlcSpaMom (CP → FSPA: shape id, anchor rectangle, wrap), find each shape in the
   OfficeArt DgContainer, and emit floating image/vector inlines with the existing wrap support. Size: M.
2. Port `docbin::list` for numbering labels (the docx numbering formatter is reusable). Size: M.
3. Extend the BMP decoder to 1/4/8-bit palettes and 16-bit masks (the metafile DIB decoder already handles them and
   can be shared). Size: S.

---

## 6. Conditional formats in `.xls` and `.xlsb`: **open**

**What was done.** `.ods` files now show their annotations as comments and their `calcext:conditional-formats`
(cell-value conditions such as `>5` or `between(2;3)` with their applied cell style, colour scales, data bars).
`.xls` notes (OBJ + TXO + CONTINUE + NOTE records) and `.xlsb` comments (the sheet's comments part:
BrtCommentAuthor, BrtBeginComment, BrtCommentText) are read too. None of this is in the reference (GridCraft reads
these formats for values only); it is written from ODF 1.3 §9 (LibreOffice's calcext extension), [MS-XLS] 2.4.179/
2.4.181/2.4.329 and [MS-XLSB] 2.4.

**Gaps and why.**

- **`.xls` CF/CF12 and `.xlsb` BrtBeginCFRule rules are not read.** Their conditions are stored as *parsed
  formulas* (BIFF8 `rgce` / BIFF12 `CellParsedFormula` token arrays), not as text. Showing them needs a token
  decoder (about 80 operand and operator tokens, relative references against the rule's first cell, shared and
  name references) that turns tokens into formula text the existing evaluator can run. The reference has no such
  decoder, and the engine's `.xls`/`.xlsb` readers today keep only the cached values of formula cells for the same
  reason.
- **ODS:** only `calcext` rules are read (what LibreOffice writes). The older `style:map` conditions on cell styles
  and date conditions (`calcext:date-is`) are not drawn; formula conditions (`formula-is(...)`) use the
  shared evaluator and may meet unsupported functions.
- **`.xls` notes** use the CONTINUE record right after TXO only; long notes spread over several CONTINUE records are
  cut at the first one, and rich-text formatting runs are dropped. Comment authors in `.xlsb` threaded comments
  (Microsoft 365 `threadedComments` parts) are not read.

**Suggested solution.**

1. Write `sheet/rgce.ts`: a BIFF8/BIFF12 parsed-formula decoder (ptgInt/Num/Str/Bool/Err, ptgRef/Area and their
   relative `N` forms, ptgFunc/FuncVar with the shared function table, operators, ptgName). Specification: [MS-XLS]
   2.5.198 and [MS-XLSB] 2.5.97. It also lets `.xls`/`.xlsb` formulas be recalculated, not only shown. Size: M–L.
2. With it, read CF (0x01B1), CF12 (0x087A) and CONDFMT/CONDFMT12 for `.xls`, BrtBeginConditionalFormatting/
   BrtBeginCFRule (0x01CD/0x01CF) and the DXF records for `.xlsb`, and map them to the existing `CfRule`. Size: M.
3. Join every CONTINUE after a TXO for long notes (S); read `style:map` conditions for older ODS files (S).

---

## 7. Slide animation details: **partial**

**What was done.** Colour emphases (Fill, Font, Line and Object Color, Color Pulse, Complementary Color, Darken,
Lighten, Desaturate, Bold Flash) and motion paths (`p:animMotion` path syntax, followed by arc length) now play, and
the effects on one shape compose in timeline order (a motion path after an entrance keeps the shape moved; a
fill change stays under a later spin), as in `$DECKCRAFT anim::AnimState::compose`. Colour changes mix every
colour of the shape (gradient stops, outline, text) instead of the reference's single replacement fill colour.

**Gaps and why.**

- **By-paragraph builds** ("as one object / by paragraph", `p:bldP` and `p:txEl` targets) animate the whole shape:
  the scene groups items per shape only, and the timeline reader takes the shape id from `p:spTgt` and ignores the
  paragraph range. The reference splits text into per-paragraph layers.
- **Easing** (`accel`, `decel`, `autoRev`, `repeatCount`, `bounceEnd`) is ignored; entrances play linearly and motion
  paths use the reference's default smoothstep. Repeating and auto-reversing effects play once.
- **Motion path extras**: `rAng` (rotation along the path), `origin="parent"` and the preset default paths for effects
  saved without a path are not used. PowerPoint always saves the path text, so only hand-made files are affected.
- **Colour animations by HSL offset** (`p:animClr/p:by` with `p:hsl`) and custom (non-preset) colour animations are
  not read; only the preset ids above with a `p:to` colour. Pictures are not recoloured (as in the reference).
- **After-animation actions** ("dim to colour", "hide after animation", `p:tmplLst` / `afterEffect`) are not applied.

**Suggested solution.**

1. Paragraph builds: give text scene items a `para` index next to `shape`, read `p:txEl/p:pRg` into the effect and
   key states by `(shape, para)`. Size: M.
2. Easing: read `accel`/`decel` into the effect and port `$DECKCRAFT anim::easing::ease` (plus repeat/auto-reverse
   in the progress computation). Size: S.
3. `rAng` and `p:by` colours: small additions to `motion()` and `emphasis()` once a sample needs them. Size: S.

---

## 8. Shape effects: **partial**

**What was done.** Besides outer shadows, shapes and pictures on slides now draw `a:glow` (a blurred widened
silhouette, sized as the reference measured on PowerPoint's export), `a:softEdge` (the item drawn into a layer whose
alpha ramps from 0 on the outline to 1 at the radius) and `a:reflection` (the layer mirrored below the shape with the
start/end alpha, end position, distance, vertical scale and blur). Effects no longer reported as `effect-not-drawn`.

**Gaps and why.**

- **Text is not reflected or feathered.** The scene keeps a shape's geometry and its text as separate items, and the
  effects are attached to the geometry item. PowerPoint reflects the whole shape including text.
- **Rotated shapes** reflect about the bottom of their device bounding box and straight down (`dir`, `algn`,
  `rotWithShape` and `kx`/`ky` skews are not used), because the reflection is built from the item's layer in device
  space.
- **Inner shadows** (`a:innerShdw`), preset shadows (`a:prstShdw`), `a:blur`, `a:fillOverlay` and text effects on
  runs (glow, shadow and outline effects in `a:rPr/a:effectLst`) are still reported, not drawn.
- **Effects from the theme** (`p:style/a:effectRef` into the theme's effect style list) are not resolved; only effects
  written on the shape are drawn.
- **3-D** (`a:scene3d`, `a:sp3d`: bevels, extrusion, camera) and **WordArt warps** (`a:prstTxWarp`) remain out of
  scope (plan §5): they need a mesh renderer and a text-on-path layout.

**Suggested solution.**

1. Group items per shape in the scene (a `group` item, or a per-shape item range) so the effect layer covers the
   geometry and its text together; then reflection and soft edges include the text. Size: M.
2. Inner shadow: the inverse coverage, offset and blurred, clipped to the shape (reuse `blurAlpha` and the layer).
   Size: S.
3. Theme effect styles: resolve `effectRef idx` against `a:effectStyleLst` with `effectsOf`. Size: S.
4. Text effects: attach `glow`/`shadow` to text items and draw them from the glyph outlines. Size: S–M.

---

## 9. Word equations (OMML): **partial**

**What was done.** `word/math.ts` reads `m:oMath` / `m:oMathPara` into the reference's node model and lays it out
with the reference's no-math-font rules (`$WORDCRAFT layout::math`, constants as fractions of the em): fractions
(bar, no bar, linear, skewed), sub/superscripts and pre-scripts, radicals with degrees, n-ary operators with limits
under/over or beside, delimiters with separators, functions, lower/upper limits, accents, bars, border boxes,
group characters (braces, brackets, arrows), equation arrays aligned at `&`, matrices and phantoms. Inline equations
stand on the text baseline; display equations take their own line with `m:jc`. Equation text joins the text layer.

**Gaps and why.**

- **No OpenType MATH table.** The reference reads Cambria Math's (or another math font's) MATH table for exact
  script shifts, size variants and glyph assemblies. Cambria Math cannot be bundled (proprietary, convention rule 9).
  Noto Sans Math (OFL) is now bundled, as a symbol fallback face, but its MATH table is not read yet, so the
  em-fraction fallback is still used: spacing is close to Word, not identical, and stretched delimiters, radicals
  and braces are drawn as stroked paths instead of font glyphs.
- **Glyph extents are approximated** (0.72 em above, 0.22 em below for descending characters) because the engine's
  `Measurer` returns advances only; a superscript over a short letter sits a little higher than in Word.
- **Long display equations do not wrap** (`m:brkBin`, `m:wrapIndent`); an equation wider than the column is scaled
  down instead.
- **Run formatting inside equations** (`w:rPr` colour, size, highlight in `m:r`) is not applied: the paragraph's run
  style is used. `m:scr` alphabets (script, fraktur, double-struck) are drawn in the normal alphabet.
- `.doc` equations (Equation Editor 3 OLE objects and MathType) and `.odt` MathML are not drawn.

**Suggested solution.**

1. Add an open math font (STIX Two Math or Latin Modern Math, both OFL) to the font assets with its licence row, read
   its MATH table (port `$WORDCRAFT fonts::math`: constants, italic corrections, variants, assemblies) and use it
   when present; keep the current fallback otherwise. Size: M–L.
2. Glyph bounds: expose `bounds(text, font)` from the font database (the outlines are already parsed) and use them
   for ascent/descent. Size: S.
3. Apply `w:rPr` inside `m:r` through the existing `applyRPr`, and map `m:scr` to the Unicode math alphanumerics. S.
4. Display wrapping at binary operators per `m:brkBin` (reference `rows.rs`). Size: M.

---

## 10. Right-to-left text and complex scripts: **partial** + **Owner** decision

**What was done.** `fonts/bidi.ts` implements the Unicode bidi algorithm (UAX #9): character classes from a compact
range table, weak types W1–W7, neutrals N1–N2, implicit levels I1–I2, the line-end reset L1, visual order L2 and
mirroring L4. Word paragraphs with `w:bidi` start at the right margin (Word's `left`/`right` alignment means
start/end there), and any line holding right-to-left text is split into level runs and drawn in visual order.

**Gaps and why.**

- **No shaping (Owner decision).** Arabic letters are not joined (no initial/medial/final forms, no lam-alef), and
  Indic and Southeast Asian scripts are not reordered or combined. This needs an OpenType shaper (GSUB/GPOS). ADR 0018
  §6 reserves it for its own ADR; **ADR 0019** (status *proposed*) suggests `harfbuzzjs` behind `fonts/shape.ts` plus
  OFL Noto fonts, because the bundled Liberation/Carlito/Caladea fonts have no Arabic or Indic glyphs at all. Adding a
  WebAssembly dependency and new font assets is the owner's call (supply chain, size budget, mobile runtime support).
- **Reduced algorithm**: explicit embeddings, overrides and isolates (U+202A–U+202E, U+2066–U+2069) are treated as
  neutrals, bracket pairs (N0) are not matched, and levels are resolved per line instead of per paragraph. Word
  documents mark direction with `w:bidi`/`w:rtl` rather than control characters, so this rarely shows.
- **Right-to-left layout details**: indents, first-line indents, list labels and tab stops are not mirrored in
  `w:bidi` paragraphs; table direction (`w:bidiVisual`) and section direction (`w:rtlGutter`, `w:textDirection`) are not
  read. `w:rtl` runs and complex-script run properties (`w:cs`, `w:szCs`, `w:bCs`) are not used.
- **Text layer order**: the text runs of a reordered line hold the visual order, so copying Hebrew text from a page
  gives it reversed and search must match the drawn order.
- **Only Word**: slide text boxes (`a:pPr rtl="1"`) and sheet cells (`readingOrder`) are not reordered.
- **Verify**: the swap of `left`/`right` alignment in right-to-left paragraphs follows how Word is known to write
  them; check it against a real Hebrew or Arabic document saved by Word.

**Suggested solution.**

1. Owner: accept or change ADR 0019. Then implement `fonts/shape.ts`, glyph-id text items and the Noto fonts. Size: L.
2. Mirror paragraph indents, labels and tabs for `w:bidi`; read `w:bidiVisual` for tables. Size: S–M.
3. Keep the logical text in the text layer (store a logical-to-visual map per run so copy and search use the logical
   string). Size: S.
4. Reuse `visualLine` for slide paragraphs with `rtl="1"` and for sheet cells with right-to-left reading order. M.
5. Explicit embeddings/isolates and N0 brackets: complete the algorithm when a document needs it. Size: M.

---

## 11. 3-D transitions and Morph: **partial**

**What was done.** `slides/transition3d.ts` ports the reference's layer model (`$DECKCRAFT anim::transition`): a
frame is a list of textured quads over black, 3-D cards are projected by a perspective camera and drawn with a
projective texture map (per pixel, so pictures stay straight). On it: flip, cube, box, rotate, orbit (`p14:prism`
with `isContent`/`isInverted`), gallery (with its reflection), conveyor, switch, doors and window in 3-D, ferris
wheel, fly-through (in/out, bounce), and the `p15:prstTrans` presets fall over, drape, curtains, wind and prestige
(`invX` read per preset). `slides/morph.ts` builds Morph frames: shapes matched by `!!name`, name, then text move and
resize between their boxes; the others fade out or in; backgrounds and decorations cross-fade.

While doing this a latent bug was fixed: master and layout decorations kept their shapes' ids, so an animation
of a slide shape could also move a master shape with the same id.

**Gaps and why.**

- **Particle and curl transitions** (ripple, vortex, honeycomb, shred, glitter, fracture, crush, peel off, page curl,
  airplane, origami) still cross-fade (glitter and shred use the pixel dissolve). In the reference they are built
  from opacity fields, polygon clipping and many small cards (`transition_geom::field`, `fan`, `clip`,
  `poly_layers`, about 600 lines); the layer compositor now in place can draw them, the effect code is not ported.
- **Slide parts**: the reference renders a slide's background and its content separately for rotate, orbit,
  window, conveyor, ferris, pan and fly-through (only the content moves). This engine renders whole slides, so the
  whole slide moves over a cross-fade.
- **Morph is reduced**: matched shapes cross-fade from the old look to the new one in the moving box instead of
  morphing their geometry (`MorphPath`), colours, picture crops, rotation and flips; Morph by word or character
  (`option="byWord"`/`"byChar"`) moves whole shapes; shapes of the same kind and preset without text are not paired
  (rendered shapes keep no kind); animations of the incoming slide's first step are not combined with Morph.
- **Performance**: 3-D frames are composited per pixel on the CPU (a few million pixel lookups for a full-HD frame);
  smooth playback at 60 fps needs the draw-list output of spike T3 (ADR 0018 §5) or a GPU painter.

**Suggested solution.**

1. Port `transition_geom::{field, fan, clip, poly_layers, soft_rect}` and the remaining effects onto the existing
   layer compositor. Size: M–L.
2. Render slide parts: a `renderSlide` option that stops after the decorations (background) or skips them
   (content), cached like whole renders; map `OldBack`/`NewContent` sources to them. Size: S–M.
3. Morph: keep each placed shape's geometry path and fill colour so paired shapes can interpolate paths
   (`morph::MorphPath`) and colours; split text runs by word for `byWord`. Size: M.
4. After spike T3: hand layers to the platform painter (Canvas2D `setTransform` + `drawImage` per triangle, or Skia
   meshes) instead of compositing pixels. Size: M.

---

## 12. Word text boxes, shapes and groups: **partial**

**What was done.** Documents whose layout is built from text boxes (CVs, flyers, forms) used to render as a photo and
nothing else: `runsOf` read only a `w:drawing` that was a direct child of a run, so every `mc:AlternateContent`
wrapper was skipped, and a group's first picture was mistaken for the drawing's payload. Now (F-WORD-33):

- `word/shapes.ts` chooses the branch of `mc:AlternateContent` like the reference (`children_of_choice`: the first
  Choice whose required namespaces are known, else the Fallback; `wpi` and `w14` are deliberately not known, so
  ink and checkbox content take their picture or glyph fallback) and reads `wps:wsp` shapes, `wpg:wgp` groups
  (nested, with their `chOff`/`chExt` space mapped onto the frame) and `wpc:wpc` canvases, inline or anchored, from
  the body, headers and footers. A line shape may have a zero-height frame.
- The shapes are drawn by the **same DrawingML drawer as slides and SmartArt** (`slides/render.ts`
  `drawShapeTree`: preset geometries, fills, outlines, theme style references, effects, pictures with crop, rotation),
  so fixes there reach Word too. The drawer gets a hook, `ShapeTextHook`, for shapes whose text is Word content.
- A text box's `w:txbxContent` is parsed **by the document's own reader** (styles, numbering, hyperlinks, tables,
  fields) while the context is at hand, and laid out at draw time by `layoutTextBox` (`word/layout.ts`): the box minus
  its insets, anchored top, middle or bottom, optional `wrap="none"`, the shape style's font colour, the stored
  autofit shrink (`normAutofit`), vertical text (`vert`, `vert270`) and the shape's own rotation. Links inside a text
  box are clickable and `PAGE` fields show the page they are on: a vector draw now receives the page, the page
  count and the view (`DrawAt`), and a `VectorResult` carries links.
- Limits: at most 256 text boxes per drawing, 20 000 shape nodes, text boxes nested three deep, alternates followed
  four deep; whatever is dropped is reported as `object-not-drawn`.

Two defects found on the way, both fixed (F-WORD-14, F-WORD-34):

- A paragraph holding only floating objects was one default-font line tall instead of as tall as its paragraph mark,
  so everything anchored to the paragraphs below it sat at the wrong height.
- `w:contextualSpacing` was not implemented at all: list items kept their space after, so a text box with list
  items ran about 15 pt past the box. It is applied by the reader per container (`applyContextualSpacing`), with
  the reference's per-side rule.

Also fixed: a text item's rotation `origin` was not moved or scaled with the item (`offsetItem`, `scaleItem`), which
only mattered once rotated text was embedded in a frame (the watermark is drawn in page space).

**Gaps and why.**

- **Done since**: VML-only shapes (§13), linked text boxes (the story continues box to box; later boxes keep the first
  box's line width), clipping at the box edge (unless the shape grows to fit its text), and turned text in the text
  layer (`TextRun.turn`: selection, hit testing and the DOM text layer follow the turn).
- **Turned boxes**: pictures and free-form paths inside a turned text box are not turned (the scene has no transform
  for them); flips never mirror text (Word does not either).
- **Text rectangles** other than the full box are only applied to ellipses (the inscribed rectangle); rounded
  rectangles, callouts and other presets use the whole box. `spAutoFit` keeps the stored size.
- **Wrapping** around shapes uses the shape's box (square, tight and through alike), as it does for pictures; wrap
  polygons are not read.
- **Bookmarks inside text boxes** do not record a page, so internal links to them do not resolve.

**Suggested solution.**

1. Text rectangles: the preset's `<a:rect>` guide from the shape definitions (needs the preset geometry formulas). M.
2. Wrap polygons (`wp:wrapPolygon`): an exclusion per line from the polygon instead of the box. S–M.
3. Bookmarks in text boxes: return marks from `layoutTextBox` and record them on the page. S.

---

## 13. Word view fidelity: **verify**

**What was done.** A review of what a Word document needs to look right, against what the reader and layout did.
Each item below was missing or wrong and now has a test (F-WORD-35 … F-WORD-41):

- **Tables** (F-WORD-35): borders were one on/off flag drawn as a 0.5 pt black grid. Now every cell edge resolves its
  own line (colour, width, single/double/dashed) from the table's outer and inside borders, the table style, the
  style's conditional parts and the cell, with `nil` removing a line. Table styles apply their conditional
  formatting in Word's order (whole table < bands < first/last column < first/last row < corner cells) as
  `w:tblLook` asks: shading, borders, and the paragraph and run properties of the text in the cell. Cell margins
  (`tblCellMar`, `tcMar`), vertical alignment, exact row heights and centred/right tables are honoured.
- **VML** (F-WORD-36, `word/vml.ts`, the reader suggested in §3): pictures (`v:imagedata`, metafiles included),
  text boxes (`v:textbox` with insets, anchor and vertical flow), rectangles, rounded rectangles, ovals, lines,
  groups (`coordsize`/`coordorigin`), gradients and opacity, rotation, absolute placement with `mso-position-*`
  and `w10:wrap`, horizontal rules (`o:hr`, as their own `rule` inline across the text width), OLE objects shown by
  their preview, and Word's picture watermark (washout drawn at 30 % opacity: image items got an `alpha`).
- **Character formatting** (F-WORD-37): small capitals were drawn as full capitals; they are now smaller capitals
  (the word's pieces are glued so a line never breaks inside it). Character spacing (`w:spacing`), scale (`w:w`)
  and raised/lowered text (`w:position`) are drawn (scene text got `tracking`; `stretch` was there). Theme fonts
  (`asciiTheme`) used to be Calibri/Calibri Light whatever the theme said; they now come from the theme.
  `w:sym` always showed "•"; Symbol and Wingdings codes now map to the Unicode characters they stand for, in
  `w:sym` and in list bullets.
- **Fields** (F-WORD-38): one field slot meant nested fields (a table of contents holds HYPERLINK fields holding
  PAGEREF fields) lost their ends. Fields are now a stack, and HYPERLINK and REF/PAGEREF `\h` results are links:
  table-of-contents entries jump to their headings.
- **Sections** (F-WORD-39): odd/even headers and footers (`w:evenAndOddHeaders`), page-number restart and format
  (`w:pgNumType`; PAGE shows "iv", "B" …), the page colour (`w:background`), and floating objects anchored in
  headers and footers, which were never drawn (logos, watermark pictures). NUMPAGES in the body read 0 (the count
  is not known while the body is drawn); a body that shows it is now paginated twice, the second time with the count.
- **Lists and borders** (F-WORD-40): labels take their level's run properties (colour, bold, font) and separator
  (`w:suff` tab/space/nothing); consecutive paragraphs with the same borders are one box, with the `between` line.
- **Glyph fallback** (F-WORD-41): a character missing from the resolved face was drawn as its `.notdef` box. Carlito
  (Calibri, Aptos) has no ■ ► ▲; Caladea (Cambria) not even ◦ ▪ ● ○, so the second-level bullets the engine itself
  emits were boxes in Cambria documents. `FontDb.glyphFallback` now draws such characters from another bundled face,
  and dingbats no bundled face has (✔ ☐ ☑ ➢ ❖) as lookalikes (√ □ ■ ► ♦). Measuring and drawing agree.

**Gaps and why.**

- **Done in the second round** (F-WORD-42 … F-WORD-48): floating tables and text frames (positioned, text wrapped
  around them), underline styles and colours, automatic hyphenation (Liang patterns for English, German, Italian and
  Polish; Word's zone, consecutive-hyphen limit, capitals and per-paragraph opt-out) and soft hyphens, automatic
  paragraph spacing, document-grid line pitch, VML paths with shapetype formulas and flips, flipped pictures, all five
  Word symbol fonts (Unicode's mapping tables) and two bundled OFL symbol faces (Noto Sans Symbols 2, Noto Sans Math),
  so ✔ ☐ ☑ ➢ ∈ ⇒ are real glyphs. Found on the way: a word whose formatting changed mid-word could wrap at the change
  (run boundaries were break points); such pieces are now joined.
- **Not verified against Word**: there is no Word on the build machine; behaviour follows the reference engine and
  the specification, and was checked on synthetic documents and one real CV. Size and line-break differences remain
  wherever a document uses a font that is not bundled (a metric-compatible or generic face draws it).
- **Hyphenation**: languages other than English, German, Italian and Polish use the English patterns (as the
  reference does); the reference's word-list lookup before the patterns is not ported, so a few words break
  differently from Word's own dictionary.
- **East Asian layout**: the character grid (`linesAndChars`/`snapToChars` character pitch) and line-breaking rules
  (kinsoku) are not applied; without a bundled CJK font such text cannot be drawn faithfully anyway.
- **VML WordArt** (`v:textpath` other than Word's watermark) is not drawn.

**Suggested solution.**

1. Render samples from Word (to PDF) for the features above and compare them pixel-wise with `compareImages`
   (**Owner**: someone with Word produces the PDFs; the samples must be redistributable).
2. A CJK font (for example Noto Sans CJK, OFL, ~16 MB per weight) would let the character grid and kinsoku be
   implemented and verified (**Owner**: asset size decision). Size: M after the asset.
3. WordArt: draw `v:textpath` text stretched to its shape box like the watermark. Size: S.
