# Shared recipes

`plan.py brief` prints the recipe a step names in its "Reads" column (`R:ui`). Each recipe adds to the step's
Implement, Test and Evaluate lists; WORKFLOW §3–§5 still apply.

## engine

**Port the `$SRC` file, not the idea.** Most `$SRC` files name their Rust origin in an `// Engine: $REF …` line. Open that
item first: it is usually the same algorithm in Rust. Then follow `$SRC` line by line, because `$SRC` fixed and changed
things, and the tests and the oracle are `$SRC`'s.

**JavaScript and Rust differ here.** Each row is a wrong pixel or a panic if you translate it word for word. The helpers
live in `engine-base::js` (P1-01).

| `$SRC` | Rust |
|---|---|
| `Math.round(x)` (111 lines) | `js::round` = `(x + 0.5).floor()` with the JS edge cases. `f64::round` gives -3 for -2.5, JS gives -2 |
| `Math.sin`, `cos`, `pow`, `exp`, `log`, `atan2` | `js::*`, backed by the crate spike P0-04 chose. Rust `std` uses the OS maths library: its last bit differs from V8 and from OS to OS |
| `x \| 0`, `x >>> 0`, `&`, `<<` | `js::to_i32` / `to_u32` (wraps). `as i32` saturates: 2^31 gives 2147483647, JS gives -2147483648 |
| write to `Uint8Array` | wraps (`300` → 44). `Uint8ClampedArray` rounds half to even and clamps. `as u8` saturates |
| `Math.fround`, `Float32Array` | keep `f32` at exactly those places, `f64` elsewhere |
| `String(n)`, `toFixed`, `toPrecision` | `js::number_to_string`, `js::to_fixed`. `{}` prints 1e21 in full, and `{:.0}` rounds 2.5 to 2 |
| string index, `length`, `charCodeAt`, `slice` | UTF-16 units. Every offset that leaves the engine (`Pos`, `FindHit`) counts UTF-16 units |
| `a.sort((x, y) => x - y)` | stable `sort_by(f64::total_cmp)` after deciding where NaN goes. `sort_by` with an inconsistent order panics |
| `arr[i]` out of range is `undefined` | `.get(i)`, with `$SRC`'s fallback value |
| `Map`, `Object` key order | insertion order: `IndexMap` or a `Vec`, never `HashMap` iteration. Integer-like `Object` keys come first, ascending |
| `new Date()`, `Date.now()` | the fixed "today" in the open request |
| `TextDecoder("windows-1252" …)`, `localeCompare` | `encoding_rs`; a plain code-point compare with a test on the `$SRC` case (`sheet/cf.ts`) |

**Oracle rule.** The step's test `oracle_<kind>` walks the corpus files its card names and compares everything the oracle
holds for them (ARCHITECTURE §17.3). A file that is over the bar fails the test; it is never skipped. Look for the first
differing operation before touching anything else: compare the text runs and geometry JSON first, pixels last.

**Hostile input.** Every reader entry keeps `$SRC`'s limits and adds: an empty file, a truncated file, limit and limit + 1.

## platform

Every trait gets a fake in `crates/platform/src/fake/` that records calls, and a contract suite in
`crates/platform/tests/contract/<trait>.rs` that runs against the fake **and** the native implementation. The ported
`$SRC` adapter tests become those suites. A suite differs per OS only where `$SRC` does, with a `cfg` and a `// $SRC:`
line.

## service

How a `$SRC` core service becomes a feature (items 1–2 are Implement, 3–4 Test; Evaluate checks the Handoff mapping):

1. Each `ViewerApi` method in the feature's Appendix B row, and each public method of the service, becomes one of: a
   **command** (state change or request), a **job** (file, engine or index work) that ends in a completion command, or a
   **read-view selector**. The handoff lists `method → id`, or `not needed: <reason>`.
2. `ViewerService` snapshot fields become selectors with the same values. A `$SRC` case about snapshot transport is
   ported as the same rule on the read view (for example "an older result never replaces a newer one").
3. `$SRC` tests that use `FakeDocumentEngine` are ported as unit tests with the Rust fake engine, **plus** at least one
   integration test per feature that opens a real file. Use `.txt` corpus files until the kind's engine step is DONE.
4. `@viewdocs/react` hooks hold caching rules of the UI. They become feature tests with the same expected values.

## widget

- Every widget takes a `TestId` with the `$SRC` `data-testid` value and writes it into its AccessKit node, with a role,
  a name and its state.
- It draws only from its arguments, and has `egui_kittest` tests.
- Every number and colour comes from `ui-kit::style` / `theme` (ARCHITECTURE §21.2). After a change to a shared widget,
  run the whole `vd-ui-kit` tests and every visual state, not only the screen being built.
- DOM-only checks of `$SRC` (class names, CSS variables) are ported as the behaviour they guard: size, colour token,
  focus, keyboard, disabled, role.

## ui

- **Implement:** each screen lives in its feature's `ui` module as `*_vm(&ReadView, &ViewState) -> Vm` (unit-tested) +
  `render_*(ui, &Vm, &mut Intents)`, built from ui-kit widgets. Behaviour comes from the P4 commands, never from UI code.
  A missing widget goes into `ui-kit` first, with its kittest.
- **Test:** port the step's E2E cases to `apps/viewdocs/tests/e2e/<spec>.rs` with the same case names, test ids, expected
  values and pixel checks, and the `ui-dom` tests as view-model or kittest tests. A case that needs a later screen moves
  to that step in `tools/test-map.json` (record why). It is never `#[ignore]`.
- **Evaluate:** the cases with `--repeat 3`; red check ≥ 5 per step (remove a button, break a shortcut, shift a texture by
  one pixel); one screenshot per screen next to its `$SRC` baseline (`git show 7ee47e8:apps/desktop/e2e/visual/baselines/darwin/<name>.png`)
  when one exists. Add each new state to `fixtures/visual/states.toml`, run `cargo xtask visual --state <id>` for it in
  light and dark, and record both mask numbers and the cause of each difference; the bar applies in P8. Then run
  `cargo xtask resource`: a hard gate broken, or a number more than 10 % worse than the last closed step, fails the row.
