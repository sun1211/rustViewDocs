# P1 · Engine foundation (headless, any machine)

**Goal:** the engine contract and the foundation modules of `engine-ts` exist in Rust: XML, ZIP/OPC and OLE readers,
crypto, image decoders, fonts and bidi, the rasteriser and the scene. Hostile bytes never panic.

**Paths:** `$SRC` paths are under `packages/engine-ts/` unless they start with `packages/`. Every step follows recipe
`R:engine` (port the `$SRC` file, not the idea; JS number rules; oracle rule; hostile input).

## Steps

### P1-01 · Contracts, `engine-base` scene types + JS number helpers, test-support

Port from: `packages/core/src/interfaces/document-engine.ts`, `packages/core/src/{domain,errors,testing}/`;
`src/scene/{scene,offset}.ts`, `src/color.ts` · Target: `crates/{contracts,test-support}`,
`engine/base/src/{scene,color,js}`

**Implement**
1. `vd-contracts`: `ENGINE_API_VERSION` 4, `DocumentEngine` and the 6 handle traits with every member of `$SRC`,
   capabilities, `OpenLimits`, models, units, `Bitmap`, `EngineError`, `CancelToken`, `Deadline`, `Secret` (zeroised);
   the open request carries a fixed "today".
2. `engine-base`: the scene data types, `offset`, `color`, and `js` (number and string helpers of `R:engine`), backed by
   the maths source P0-04 chose.
3. `vd-test-support`: corpus loader; oracle reader with the D5 compare (reports % and worst pixel); PNG read/write.

**Test** · `cargo nextest run -p vd-contracts -p vd-test-support -p vd-engine-base`
1. Port the listed case of `contracts.test.ts` (**1**).
2. Write: the `js` helpers against `fixtures/oracle/units`.
3. Write: the compare at exactly 0.1 % passes; one pixel more fails.
4. Write: no handle trait has a `save write export setCell insert delete edit lock` method (a test over the trait
   method names).

**Evaluate**
1. Test command → pass.
2. Red check: make `js::round` use `f64::round` → the `-2.5` case fails.

### P1-02 · Package: bounded XML, OPC/ZIP with limits, CFB

Port from: `src/package/{xml,opc,cfb}.ts` · Target: `engine/base/src/package/`

**Implement**
1. Bounded XML parser: depth, node count, entity rules, the streaming hooks the sheet reader uses.
2. OPC: ZIP central directory, inflate, part / total / count / ratio limits, relationships, content types, media cache.
3. CFB: sectors, FAT / mini-FAT, directory, cycle detection.

**Test** · `cargo nextest run -p vd-engine-base -E 'test(package)'`
1. Port `xml-differential.test.ts` 6 and `perf-equivalence.test.ts` case 6 (**7**).
2. Write: ratio bomb; entry over the part limit; CFB chain cycle; XML depth limit and limit + 1; truncated central
   directory.

**Evaluate**
1. Test command → pass.

### P1-03 · Crypto

Port from: `src/crypto/*.ts` · Target: `engine/base/src/crypto/`

**Implement**
1. MD5, SHA-1/256/384/512, AES, RC4 through RustCrypto.
2. ECMA-376 Agile and Standard decryption.
3. Key derivation of legacy `.doc` (XOR, RC4, RC4 CryptoAPI) and `.xls` (RC4, RC4 CryptoAPI). (The files open in P2-05,
   P2-07.)

**Test** · `cargo nextest run -p vd-engine-base -E 'test(crypto)'`
1. Port `crypto.test.ts` 2, `legacy.test.ts` case 1 (**3**).
2. Write: wrong password → `WrongPassword`; empty password; unknown algorithm → `UnsupportedFormat`; spin count over the
   limit; decrypt one corpus package to the oracle's inner bytes.

**Evaluate**
1. Test command → pass.

### P1-04 · Images

Port from: `src/image/{types,png,jpeg,gif,bmp,metafile,decode}.ts` · Target: `engine/base/src/image/`

**Implement**
1. PNG (all colour types, interlace); JPEG (baseline, progressive, reduced 1/2, 1/4, 1/8); GIF; BMP.
2. WMF/EMF → scene items.
3. `decode` dispatch with the pixel limit (checked before allocating).

**Test** · `cargo nextest run -p vd-engine-base -E 'test(image)'`
1. Port `jpeg-differential` 5, `jpeg-reduced` cases 1–5, `metafile` case 1, `photo-fixtures` cases 2, 3, 6 (**14**).
2. Write: an image over the pixel limit is refused before allocation; truncated JPEG scan; PNG with a bad CRC (same
   result as `$SRC`).
3. Write: every corpus image decodes byte-equal to `oracle/images/*.png`.

**Evaluate**
1. Test command → pass.

### P1-05 · Fonts

Port from: `src/fonts/*.ts`; `packages/fonts/` · Target: `engine/base/src/fonts/`, `assets/fonts/`

**Implement**
1. TrueType/OpenType parser (composite depth limit), font db, metric-compatible substitution, measurement.
2. Embedded fonts (obfuscated ODTTF, EOT); bidi.
3. The bundled pack under `assets/fonts` with its `ATTRIBUTION.md` rows.

**Test** · `cargo nextest run -p vd-engine-base -E 'test(fonts)'`
1. Port `bidi` cases 1, 2, `fonts-embedded` case 1, `perf-equivalence` cases 1–3 (**6**).
2. Write: composite glyph cycle; a font with 0 glyphs; every pack file parses.

**Evaluate**
1. Test command → pass.
2. `cargo xtask assets` → green.

### P1-06 · Raster, scene, paper themes, picture cache

Port from: `src/raster/*.ts`, `src/scene/{render-scene,paper,tint}.ts`, `src/image/picture-cache.ts`; spike C ·
Target: `engine/base/src/{raster,scene}/`, `engine/base/src/image/picture_cache.rs`

**Implement**
1. Path flattening, signed-area rasteriser, canvas, blur, box-filter reduction (from spike C).
2. Scene → bitmap, paper themes, tint.
3. The byte-bounded picture cache (on `LruCache` of `doc-rules`, P4-01).

**Test** · `cargo nextest run -p vd-engine-base -E 'test(raster) | test(scene) | test(picture)'`
1. Port `raster` 8, `jpeg-reduced` cases 6–9, `perf-equivalence` cases 4, 5, 10, 11, `picture-cache` cases 1, 2, 3, 5
   (**20**).
2. Write `oracle_scenes`: the 13 exported scenes at scales 1 and 2.

**Evaluate**
1. Test command → pass; every scene within the D5 bar.

### P1-07 · Foundation hostile suite + proptest no-panic

Port from: `test/hostile.test.ts` · Target: `engine/base/tests/hostile.rs`

**Implement**
1. A counting allocator for tests; proptest strategies of arbitrary bytes and mutated corpus files.

**Test** · `cargo nextest run -p vd-engine-base`
1. Port `hostile` cases 1, 5, 6 (**3**).
2. Write: proptest, 10,000 cases per entry (`parse_xml`, `open_zip`, `open_cfb`, `decode_image`, `parse_font`): never a
   panic, every error typed, no allocation over its limit. Commit the seeds.

**Evaluate**
1. Test command → all pass.
2. A fix found here lands with its crafted file in the hostile corpus.

## Phase gate

- [x] `plan.py cases` of P1-01…P1-07 all ported and passing (54).
- [x] Corpus images byte-equal to the oracle; 13 scenes within the D5 bar; no panic under proptest.
- [ ] CI on 3 OSes (README Q2), including the oracle tests.
