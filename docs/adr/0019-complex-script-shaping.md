# 0019: Complex-script shaping with harfbuzzjs

- Status: proposed
- Date: 2026-11-02
- Deciders: owner

## Context

ADR 0018 §6 keeps simple scripts on the engine's own TrueType code and leaves complex-script shaping to "its own
ADR". The backlog round (plan §8.1) added the parts that need no shaper:

- `fonts/bidi.ts`: UAX #9 levels and visual order (reduced: no explicit embeddings or isolates, no bracket pairs).
- Right-to-left Word paragraphs (`w:bidi`) laid out from the right margin, with mixed-direction lines reordered.

Hebrew now reads correctly with the bundled fonts (Liberation fonts cover Hebrew). What still does not:

- **Arabic, Syriac, N'Ko**: letters must take their joining forms (initial, medial, final, isolated) and ligatures
  (lam-alef). This needs the font's GSUB `init`/`medi`/`fina`/`rlig` features. Arabic Presentation Forms are a partial
  workaround, but many modern Arabic fonts do not map them.
- **Indic, Southeast Asian and other complex scripts** (Devanagari, Bengali, Tamil, Thai, Khmer, Myanmar, …):
  reordering, conjuncts and mark positioning need GSUB and GPOS lookups driven by script-specific shaping rules.
- **Kerning and mark positioning** for every script (GPOS), which the engine's `kern`-table-free advance model ignores.
- The bundled fonts have **no Arabic or Indic glyphs** at all, so even shaped text would draw missing-glyph boxes
  unless the document embeds its fonts.

The reference engines shape with `rustybuzz` (a HarfBuzz port). Writing an OpenType shaper in TypeScript is a large,
specialised job (HarfBuzz's Arabic, USE and Indic shapers alone are many thousands of lines) and would still lag
HarfBuzz's correctness.

## Decision

1. Shape complex scripts with **`harfbuzzjs`** (HarfBuzz compiled to WebAssembly, MIT licence) behind one module,
   `packages/engine-ts/src/fonts/shape.ts`, the only file allowed to import it (dependency-cruiser rule
   `harfbuzz-only-in-shape`).
2. The shaper is used only for runs whose script needs it (Arabic, Hebrew with marks, Indic, Southeast Asian, …);
   Latin, Greek, Cyrillic and CJK keep the current fast path. Results are glyph ids with advances and offsets, which
   scene text items gain as an optional `glyphs` field drawn by `render-scene.ts`.
3. The WASM binary (about 1–2 MB) is loaded lazily, the first time a document needs it, on every host (Electron
   utility process, web worker, mobile JS runtime). If it cannot load, text falls back to unshaped drawing with the
   warning `font-not-loaded`.
4. Add open fonts for the scripts in scope to `packages/fonts` with their licence rows: **Noto Naskh Arabic**,
   **Noto Sans Hebrew**, **Noto Sans Devanagari** (all SIL OFL 1.1), more as documents need them.
5. Bidi stays in `fonts/bidi.ts` (TypeScript, no dependency); the shaper receives runs already split by level.

## Consequences

- Arabic and Indic documents become readable; kerning improves for every script that the shaper handles.
- One WebAssembly dependency enters the engine. Its supply-chain check and the size budget (architect §11) must be
  accepted by the owner. Mobile hosts need WebAssembly support in their JavaScript runtime (Hermes does not have it
  today; spike T1 must confirm a runtime that does, or mobile keeps unshaped complex scripts).
- Font assets grow by a few megabytes; the font package may need to load them on demand.
- To revisit when spike T1 (mobile runtime) and T3 (draw-list output) report.

## Compliance

- dependency-cruiser rule `harfbuzz-only-in-shape` (added with the implementation).
- Tests with Arabic joining (a lam-alef word), a Devanagari conjunct and a Thai word, each comparing glyph ids with
  HarfBuzz's own `hb-shape` output for the bundled fonts.
- `pnpm check:assets` covers the new font files.
