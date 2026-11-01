# ViewDocs: Repository Convention

This is the repo-wide rulebook for the ViewDocs monorepo, a read-only viewer for Word, Excel and PowerPoint
documents. It defines what is true for **every** package and app:

- repository layout
- package boundaries and dependency direction
- engine-access and OS-access rules (documents are hostile input)
- TypeScript, Rust, naming, and **rendering rules**
- errors, logging, privacy, data-format compatibility
- testing and workflow

It is adapted from ShareX's convention (`/Users/tam/data/ai/shareX/docs/convention.md`, cited as `$SHAREX`). Where a
rule is unchanged, it keeps ShareX's wording so people moving between the repos meet the same rules. Rules that exist
only because ViewDocs wraps **Rust engines** (WordCraft, DeckCraft, GridCraft; see
[`research/`](research/)) are marked **[engine]**.

Platform-specific rules live in per-platform conventions:

| Platform | Convention | Status |
|---|---|---|
| Desktop (`apps/desktop`, Electron: Windows, macOS, Linux) | `desktop/convention.md` (written when Phase 3 starts) | **First** |
| Web (`apps/web`) | `web/README.md`, convention written when Phase 5 starts | Future |
| Mobile (`apps/mobile`, bare React Native, no Expo) | `mobile/README.md`, convention written when Phase 6 starts | Future |
| CLI (`apps/cli`) | `cli/README.md`, written when Phase 7 starts | Future |
| Engine (`engine/`, Rust) | §11.6 of this file; may get `engine/CONVENTION.md` when it outgrows it | **First** |

**Precedence:** this file → platform convention (which may add rules but may not relax these) → code.

- On system design, [`architect.md`](architect.md) wins.
- On scope and sequencing, [`plan/`](plan/) wins.
- On *what the engines do*, the research documents in [`research/`](research/) and the vendored engine sources
  (`docs/research/<engine>/`, `engine/UPSTREAM.md`) are the reference.

Deviations require an ADR in [`adr/`](adr/).

**Placeholder names:** `@viewdocs/*` is the working package scope and "ViewDocs" the working product name. If the
name changes (architect §14.2), rename it once, everywhere.

**Engine references** always cite the engine and a crate, type or function name (`$WORDCRAFT layout::layout`,
`$GRIDCRAFT engine/io.rs open_bytes_with`), never a line number (line numbers drift). The vendored revision is in
`engine/UPSTREAM.md`.

---

## 0. Non-negotiable rules (all packages, all apps)

1. **All non-UI, non-engine functionality lives in `@viewdocs/core`.** Format detection, render planning and caching,
   paged-view and grid geometry, search, selection, outline, link policy, slide-show control, settings, recents and
   orchestration services are never re-implemented in an app. Apps compose core and render it (§5.1).
2. **The engine is reached only through `DocumentEngine`.** Parsing, layout and rasterisation of Office files happen in
   the Rust engine and nowhere else. TypeScript never parses an Office file's internals (beyond the cheap routing
   check in `formats/detect`) and never calls engine binaries directly; adapters implement the interface (§11, §12).
3. **The viewer never alters the user's file.** There is no write, save, lock or "export over the source" API in any
   interface. Files are opened read-only and the engine receives bytes, not a path (§11.4).
4. **Documents are hostile input.** Every byte, size, count, coordinate and string that comes from a document is
   untrusted. The engine runs isolated with limits; nothing in a document is executed, fetched or opened without a
   policy check (§11.2, §11.4).
5. **Dependencies point one way:** `core ← protocol / react / engine-* / node ← ui-dom, ui-native ← apps/*` (§6).
   Shared packages never import from apps. `core` never imports React, DOM, Node built-ins, Electron, React Native,
   WASM or native modules.
6. **No inline conditions in rendering.** A render expression never contains a ternary, `&&`, `||`, `??`, or IIFE
   that decides *what* to render. The decision moves into a named function (§8). This applies to **every** React
   surface: `@viewdocs/ui-dom`, `@viewdocs/ui-native`, `@viewdocs/react`, the desktop renderer, web and mobile.
7. **Document content and passwords never appear in logs, crash reports, settings or recents.** No text, no cell
   values, no file contents, no full paths, no passwords (§13).
8. **Explain the logic inline, not only in the header.** Every non-trivial step, guard, limit, geometry formula and
   workaround gets a short comment where it happens (§7.1).
9. **No proprietary fonts or assets.** Never bundle Calibri, Cambria, Aptos or any Microsoft/Adobe font, icon, image
   or template. Every bundled asset has an `ATTRIBUTION.md` row (author, source, licence) (§11.7).
10. **Platform constraints stay in their platform.** "The renderer never touches Node" is a desktop rule; it lives in
    `desktop/convention.md`, not in core.

---

## 1. Platforms & status

| Target | Folder | Status |
|---|---|---|
| **Desktop** (Windows, macOS, Linux) | `apps/desktop` | **First** (Phases 3–4) |
| Web | `apps/web` | Future (Phase 5) |
| Mobile (iOS, Android) | `apps/mobile` | Future (Phase 6) |
| CLI | `apps/cli` | Future (Phase 7) |

Until an app's phase starts, **its folder is not created** and no code is written for it. Shared packages are still
designed so every future app adopts them without restructuring: core CI runs on Node, a browser and Hermes from day
one (§15).

---

## 2. Tooling

| Concern | Choice | Why |
|---|---|---|
| Package manager | **pnpm** 10 workspaces (`apps/*`, `packages/*`, `tools/*`), `node-linker=hoisted` in `.npmrc`, Node from `.nvmrc`, lockfile committed | Hoisted layout keeps Metro (RN) and electron-builder working ($SHAREX precedent) |
| Task runner | **Turborepo** (`turbo.json`) | Cached typecheck/test/build |
| Language (TS) | TypeScript `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `verbatimModuleSyntax`, via `tsconfig.base.json` | |
| Language (engine) | **Rust**, edition 2024, toolchain pinned in `engine/rust-toolchain.toml` (engines require 1.95+); `cargo fmt`, `clippy -D warnings` | The vendored engines are Rust |
| Module format | ES modules everywhere (`"type": "module"`) | Core must load in Node, browsers/Workers, Hermes |
| Unit tests | **Vitest** (Node; browser mode for core's browser run and DOM packages); `cargo test` for the engine | |
| Image tests | `compareImages` from `@viewdocs/core/testing` (pixel diff with tolerance), golden PNGs under `fixtures/golden/` | Renders are verified by pixels |
| E2E | Playwright for Electron (desktop), Playwright (web), Maestro (mobile) | |
| Boundaries | **dependency-cruiser** in CI, plus `cargo` workspace layering checks for the engine (§11.6) | Enforces §6 mechanically |
| Lint / format | ESLint flat config at root (**includes the §8 rendering rule**) + Prettier | |
| Runtime validation | `zod` at trust boundaries (IPC, settings, engine results that cross a process boundary) | |
| Commits | Conventional Commits (§17) | |
| Line endings | **LF** (`.gitattributes` `* text=auto eol=lf`) | Cross-platform |

---

## 3. Repository layout

`[now]` = created from Phase 0/1. `[future]` = reserved; do not create it until its phase starts.

```
viewDocs/
├── CLAUDE.md  AGENTS.md                         [now]    quick reference for AI agents
├── package.json  pnpm-workspace.yaml  turbo.json  tsconfig.base.json            [now]
├── .nvmrc  .npmrc  .editorconfig  .gitattributes  eslint.config.js  .dependency-cruiser.cjs  [now]
├── docs/
│   ├── README.md                    [now]    documentation index
│   ├── architect.md                 [now]    system architecture (all platforms)
│   ├── convention.md                [now]    this file
│   ├── research/                    [now]    engine studies and read-only engine sources
│   ├── adr/                         [now]    architecture decision records
│   ├── plan/  flow/  testing/       [now]    phases and cards · behaviour specs · test strategy
│   ├── design/  review/  issue/     [now]    design system and screens · reviews · tracked issues
│   ├── desktop/                     [Phase 3] desktop convention
│   └── web/  mobile/  cli/          [future] README with intent only
├── engine/                          [now]    Rust workspace (crates/, bindings/, assets/, tools/, UPSTREAM.md)
├── packages/
│   ├── core/                        [now]    @viewdocs/core
│   ├── protocol/                    [now]    @viewdocs/protocol
│   ├── react/                       [now]    @viewdocs/react
│   ├── ui-dom/                      [now]    @viewdocs/ui-dom
│   ├── ui-native/                   [Phase 6] @viewdocs/ui-native
│   ├── engine-wasm/  engine-napi/   [now]    engine adapters (Phase 1)
│   ├── engine-mobile/               [Phase 6] mobile engine adapter
│   ├── node/                        [Phase 3] @viewdocs/node: Node adapters (desktop main + CLI)
│   ├── fonts/  tokens/  i18n/       [now]    data packages
├── tools/                           [now]    gen-fixtures, golden-generator, check-comments, check-trace
└── apps/
    ├── desktop/                     [Phase 3] Electron
    ├── web/                         [future] Phase 5
    ├── mobile/                      [future] Phase 6
    └── cli/                         [future] Phase 7
```

**Each file has one home.** If a file doesn't clearly belong in one of these places, either the design is wrong or
it needs an ADR. Don't invent a top-level folder.

---

## 4. Documentation layout rules

- Repo-wide documents sit directly in `docs/`. Platform documents sit in `docs/<platform>/`.
- A platform folder always has a `README.md` or `convention.md` stating its status (`First` / `Active` / `Future`).
- Future-platform documents describe **intent, constraints and open decisions only**.
- Every ADR is one file, `docs/adr/NNNN-kebab-title.md`, from `docs/adr/0000-template.md`. The numbers in
  `architect.md` §14.1 are reserved.
- Every core service and every engine façade names the **upstream thing it ports or wraps** in its header JSDoc
  (`// Engine: $GRIDCRAFT engine/io.rs open_bytes_with`).
- `docs/research/<engine>/` is a **read-only reference copy**. Never edit it; changes go to the vendored copy in
  `engine/` and are recorded in `engine/UPSTREAM.md`.

---

## 5. Packages

### 5.1 `@viewdocs/core`: all non-UI, non-engine functionality

| | |
|---|---|
| **Contains** | Everything in `architect.md` §4.3: `domain/`, `formats/`, `features/`, `services/`, `stores/` (+ `wiring/`), `interfaces/`, `errors/`, `log/`, `testing/` |
| **May depend on** | Small, pure-JS, ESM-compatible libraries approved in `packages/core/DEPENDENCIES.md` (e.g. `zod`, `zustand/vanilla`, `fflate`) |
| **Must not** | Import React, React Native, DOM (`window`, `document`, `HTMLCanvasElement`, `OffscreenCanvas`), Node built-ins, Electron, WASM glue, native modules, global `fetch`/`WebSocket`/`crypto.subtle`; hold mutable module-level state; read `process.platform` (the platform is data passed in) |
| **Runs on** | Node (Electron main, CLI, tests), browsers and Web Workers (renderer, web), Hermes (mobile) |
| **Compile-time guard** | `packages/core/tsconfig.json` uses `"lib": ["ES2022"]` and `"types": []`. The globals core needs (`AbortController/AbortSignal`, `TextEncoder/TextDecoder`, timers, `queueMicrotask`, `Uint8Array`) are declared in one `ambient.d.ts`, with a comment per entry |

**Internal layers** (enforced by dependency-cruiser exactly like packages):

```
stores/ (+ wiring/)  →  services/  →  features/  →  formats/  →  domain/
                     interfaces/, errors/, log/   ← importable from every layer
                     testing/                      ← importable only from tests
```

| From ↓ may import → | domain | formats | features | services | stores |
|---|---|---|---|---|---|
| `domain` | ✅ own | ❌ | ❌ | ❌ | ❌ |
| `formats` | ✅ | ✅ own | ❌ | ❌ | ❌ |
| `features` | ✅ | ✅ | ✅ own | ❌ | ❌ |
| `services` | ✅ | ✅ | ✅ | ✅ own | ❌ |
| `stores`, `wiring` | ✅ (types) | ❌ | ❌ | ✅ (types + events) | ✅ own |

`domain/`, `formats/` and `features/` are **pure**: no I/O and no calls into interfaces that perform I/O. They take
data and return data. `services/` is the only layer that calls I/O interfaces and the `DocumentEngine`.

### 5.2 `@viewdocs/protocol`: service RPC

This package holds frame types (JSON request/response/event + binary payload frames for bitmaps), zod schemas for every
service method, event and stream frame (one file per service), `createRemoteServices(transport)` (client proxy),
`serveServices(services, transport)` (host), an in-process transport, and the `Transport` interface (Electron IPC /
`MessagePort`; in-process for mobile and web).

It may depend on `@viewdocs/core` (types and service interfaces) and `zod`. It contains no business logic. A method
either exists in core's service API or it does not exist in the protocol. **It never exposes raw bytes of arbitrary
files, paths, shell or process access.**

### 5.3 `@viewdocs/react`: hooks

Hooks over services and stores (`useDocument`, `usePage`, `useSheetWindow`, `useSearch`, `useOutline`, `useSlideShow`,
`useViewSettings`, `useCapabilities`, `useRecents`). Written against the protocol client interface so they work over
IPC or in-process. No DOM or React Native imports. All apps use the **same React major version**.

### 5.4 `@viewdocs/ui-dom` and `@viewdocs/ui-native`: screens

Screens and components shared by the desktop renderer and web (`ui-dom`) or by mobile (`ui-native`).

- Depend only on `@viewdocs/react`, `@viewdocs/tokens`, `@viewdocs/i18n`, core **pure** layers (types, geometry in
  `features/paged-view`, `features/grid-view`) and approved UI libraries.
- Never import Electron, `window.viewdocsBridge`, a transport, an engine adapter or WASM glue. The app shell injects
  services through a provider.
- Painters (canvas in `ui-dom`, Skia in `ui-native`) **draw what core decided**: visible range, cell rectangles,
  overflow and clipping come from `features/grid-view`; the painter has no layout logic of its own.
- The two UI packages must produce the same result for the same state; shared logic that is not DOM/RN specific
  belongs in core.
- **Mobile is bare React Native (no Expo).** `ui-native`, `engine-mobile` and `apps/mobile` use only libraries that
  work in the bare workflow; every native dependency is listed in `apps/mobile/DEPENDENCIES.md` with its iOS (Pod) and
  Android (Gradle) setup and licence. The React Native version is pinned and upgraded by ADR.

### 5.5 `@viewdocs/engine-wasm`, `engine-napi`, `engine-mobile`: engine adapters

Each implements `@viewdocs/core/interfaces` `DocumentEngine` over its binary. They hold **no viewer logic**: they
translate calls and results (typed arrays, errors, abort signals) and run the engine contract suite.

- **No viewer feature is added in an adapter.** If an adapter needs a new engine operation, add it to the
  `DocumentEngine` interface and `engineApiVersion` first (ADR), then to the Rust façade, then to all adapters, with
  a contract test (§12).
- Adapters are the only place that imports WASM glue, `.node` addons or React Native native modules.
- Engine calls run off the UI thread: Worker (web), utility process (desktop), background thread (mobile).

### 5.6 `@viewdocs/node`: Node adapters

Node implementations of core interfaces shared by desktop main and the CLI (`NodeFileSystem` read-only,
`NodeKeyValueStore`, `NodeProcessLauncher`, system-font discovery). Native modules live **only** here, in
`engine-napi` or in `apps/desktop`, each listed in `packages/node/DEPENDENCIES.md` with its prebuild/rebuild story.

### 5.7 `@viewdocs/fonts`, `@viewdocs/tokens`, `@viewdocs/i18n`

- Fonts: font files plus `manifest.json` (family, style, licence, source URL, SHA-256, role). No logic. Every file has
  an `ATTRIBUTION.md` row; CI fails if a file lacks one (§11.7).
- Tokens: plain `as const` data (theme colours light/dark, paper colours, accent, spacing, radius, type scale).
  Apps convert tokens to CSS variables (DOM) or theme objects (RN).
- i18n: catalogs, **one file per feature** (`catalogs/<lang>/<feature>.json`). Keys are stable ids; English is the
  source.

### 5.8 Package manifest rules

- Internal packages are `"private": true`, versioned `0.0.0`, referenced by workspace (`"@viewdocs/core": "workspace:*"`).
- Each package has an `exports` map with explicit subpaths (`"./domain"`, `"./formats"`, `"./features"`,
  `"./services"`, `"./interfaces"`, `"./testing"`). No deep imports outside the map.
- `"sideEffects": false` for every package except apps and engine adapters (which load binaries).
- Heavy optional features are separate subpaths so apps bundle only what they use.

---

## 6. Dependency direction & enforcement

```
@viewdocs/tokens   @viewdocs/i18n   @viewdocs/fonts      (standalone, no internal deps)
@viewdocs/core                                            (no internal deps)
@viewdocs/protocol     → core
@viewdocs/engine-*     → core (interfaces)
@viewdocs/node         → core
@viewdocs/react        → protocol, core
@viewdocs/ui-dom       → react, protocol (types), core (types + pure layers), tokens, i18n
@viewdocs/ui-native    → react, core (types + pure layers), tokens, i18n
apps/*                 → any package above; never another app
```

| From ↓ may import → | core | protocol | engine-* | node | react | ui-dom | ui-native | tokens / i18n / fonts | apps |
|---|---|---|---|---|---|---|---|---|---|
| `core` | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `protocol` | ✅ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `engine-*` | ✅ interfaces | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `node` | ✅ | ❌ | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ |
| `react` | ✅ | ✅ | ❌ | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ |
| `ui-dom` | ✅ types + pure | ✅ types | ❌ | ❌ | ✅ | ✅ own | ❌ | ✅ | ❌ |
| `ui-native` | ✅ types + pure | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ own | ✅ | ❌ |
| `tokens`, `i18n`, `fonts` | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ own | ❌ |
| `apps/*` | ✅ | ✅ | ✅ (the ones that app ships) | ✅ (not web/mobile) | ✅ | ✅ (not mobile) | ✅ (mobile only) | ✅ | ❌ other apps |

- Import across packages **by package name and exported subpath** (`@viewdocs/core/features`), never by relative path.
- CI fails on any boundary violation, on a platform global in `core`, on an Electron/Node import in
  `ui-*`/`react`, and on an engine-adapter import anywhere but an app's composition root.
- **Where does new code go?** Ask in this order:
  1. Is it Office parsing, layout, shaping or rasterisation? → the **engine** (`engine/`), exposed through
     `DocumentEngine`.
  2. Does it need a platform API, window chrome or a transport? → the app (or `@viewdocs/node` if desktop main and
     CLI both need it).
  3. Is it a visual component or screen? → `ui-dom` (DOM) or `ui-native` (RN).
  4. Is it a React binding to state? → `react`.
  5. Is it orchestration, state or policy? → `core/services` / `core/stores`.
  6. Is it a pure rule, geometry, format or parser? → `core/domain`, `core/formats` or `core/features`.

---

## 7. TypeScript & module rules

- **No `any`.** Use `unknown` and narrow. Use `as` only at a platform/SDK boundary, with a comment.
- **Relative imports carry an explicit `.js` extension** (`"./detect-kind.js"`). No path aliases.
- **Named exports only.** Allowed default exports (Electron/Vite entry files, React Native `index.js`/`App` entry, lazy route modules) are listed in
  each platform convention.
- **Explicit return types on exported functions.**
- **Interfaces for object shapes, type aliases for unions.** Finite states are string-literal or discriminated unions
  (`DocumentStatus = { kind: "opening" } | { kind: "ready"; … } | { kind: "failed"; … }`).
- **Absent values are `undefined`, never `null`**, in return types, state and props. `null` exists only at
  JSON/storage/SDK boundaries and is converted there.
- **No TS `enum`.** Use `as const` objects plus derived union types (`DocumentKind`, `LayoutMode`, `ThemeName`).
- **Data is `readonly`**: `readonly` properties, `ReadonlyArray`, `ReadonlyMap`.
- **Every exported symbol has a one-line JSDoc.**
- **No mutable module-level state** in shared packages. Create instances and pass them in.
- **Exhaustive switches** on unions end with `assertNever(x)` from `core/domain`.
- **Async APIs that open, render, search or recalc accept an `AbortSignal`** as their last parameter.
- **Pixels and bytes stay typed.** Bitmaps are `Bitmap { width, height, rgba: Uint8Array }` (straight alpha unless the
  name says `premultiplied`); file bytes are `Uint8Array`. Never pass images or file contents as base64 strings or
  number arrays inside core, across the protocol or across the engine boundary.
- **Coordinates and units say their space.** Branded types or name suffixes: `…Pt` (points, page and slide space),
  `…Px` (device pixels), `…Css` (CSS pixels at 96 dpi, sheet geometry), `…Cell` (row/column indices). Conversions live
  in `core/features/paged-view/coordinates.ts` and `core/features/grid-view/units.ts`; nothing converts inline.
- **Indices are validated at the boundary.** A page, slide, sheet, row or column index that came from outside core is
  checked against counts before use; out-of-range is a typed error or `undefined`, never an exception from an array
  access.

### 7.1 Inline comments: explain the code where it happens (all code)

A header JSDoc says what a symbol is for. That alone is not enough to follow, trace or debug the logic later.
**Inside functions, add short comments that say what each logical step does and, when it isn't obvious, why.**
This applies to every `.ts`/`.tsx` file and to the Rust engine façade crates and bindings (`//` comments).

**Enforcement (not optional).** The rule applies to every implementation, code change, PR and new file, including
tests and `tools/*.mjs`. It is machine-checked by `pnpm check:comments` (`tools/check-comments.mjs`) at four points:

1. **Claude Code:** a PostToolUse hook (`.claude/settings.json`) checks each edited file and feeds violations back.
2. **Commit:** `.githooks/pre-commit` (installed by `pnpm i` via `prepare`) checks the staged files.
3. **`pnpm check`:** includes `check:comments` across the whole repo.
4. **CI / PR:** the CI workflow runs `pnpm check`; the PR template has a comments checkbox.

**Implemented today:** `tools/check-comments.mjs` (run with `pnpm check:comments`, included in `pnpm check`) parses every
`.ts` file under `packages/*/src` and `packages/*/test` with the TypeScript compiler. **Rule: every function whose body spans
6 or more lines needs at least `floor(lines / 10) + 1` inline comment lines inside it** (tests included). A header JSDoc does not
count. The Claude Code hook, pre-commit hook and CI step listed above are still to be wired (`.claude/settings.json`,
`.githooks/pre-commit`, workflow); until then run `pnpm check:comments` before every commit. There is no baseline: the whole
current code base passes.

Legacy files with too few comment lines are listed in `tools/comment-baseline.json`. That file may only shrink: new
files and new code have no allowance.

**Comment these, every time:**

| What | Example comment |
|---|---|
| Each step of a multi-step flow (open pipeline, render, boot) | `// 3. Route by content first: the extension can lie (an RTF saved as .doc)` |
| Every guard / early return | `// Over the hard limit → refuse before reading more bytes into memory` |
| Limits and budgets | `// 2 GiB cap mirrors the engine's own MAX_TARGET_BYTES; the app limit is lower` |
| Geometry and unit conversions | `// Points → device px: multiply by zoom × devicePixelRatio, then round up to a whole pixel` |
| Grid math | `// Prefix sums let us binary-search the first visible column instead of scanning` |
| Cache and eviction rules | `// Evict least-recently-used bitmaps until we are under the byte budget` |
| Regexes and parsers | `// Matches "A1:C20" → start/end cell; the sheet name is parsed separately` |
| Safety policies (§11.4) | `// Never fetch external relationships: a document must not make network calls` |
| State transitions and events | `// opening → ready: emit documentOpened only after the handle is registered` |
| Concurrency: cancellation, stale results | `// Drop the result if the page scrolled out of range while rendering` |
| Workarounds, platform quirks | `// WORKAROUND: Hermes has no TextDecoder for utf-16le; decode by hand` |
| Behaviour taken from the engines | `// Engine: $GRIDCRAFT DocState::with_calc — show cached values, do not recalc on open` |
| Render helpers in UI (§8) | `// Show the password dialog only while the engine is asking for one` |

**How to write them:** short (one line, about 100 characters), on the line **above** the step; say what the step
achieves and why; number steps in orchestration methods; use the tags `// Why:`, `// Engine: <crate::item>`,
`// WORKAROUND:`, `// TODO(#issue):`; keep comments true (a stale comment is a bug); don't comment the trivial; English
only; **never include secrets, real user paths, emails or document content** (§13). Tests: comment the scenario setup
and the reason for any non-obvious expectation; a regression test starts with a comment naming the bug.

**Example (service method):**

```ts
/** Opens a document: read → detect → engine open → password loop; counterpart of the engines' open dispatch. */
async open(file: OpenedFile, signal?: AbortSignal): Promise<DocumentId> {
  // Engine: $WORDCRAFT engine/io.rs read_bytes, $GRIDCRAFT engine/io.rs open_bytes_with
  // 1. Read the bytes read-only; the source file can never be modified from here
  const bytes = await this.files.read(file, signal);

  // 2. Hard size limit first, so a huge file never reaches the engine
  if (bytes.byteLength > this.limits.maxFileBytes) {
    throw new LimitError("file too large", { limit: "fileBytes" });
  }

  // 3. Route by content: the extension can lie (an RTF saved as .doc)
  const kind = detectKind(bytes.subarray(0, DETECT_HEAD_BYTES), file.name);

  // 4. Open in the isolated engine; ask for a password only when the engine says it needs one
  let handle = await this.openWithPasswordLoop(kind, file, bytes, signal);
  return this.register(handle);
}
```

---

## 8. Rendering rule: no inline conditions (all React code)

This applies to every `.tsx` file in the repo: `@viewdocs/ui-dom`, `@viewdocs/ui-native`, `@viewdocs/react`,
`apps/desktop/src/renderer`, `apps/web` and `apps/mobile`.

### 8.1 The rule

**A JSX expression container (`{ … }`) never holds the decision about what to render or which value to pass.**
That rules out ternaries (`a ? <X/> : <Y/>`), logical rendering (`a && <X/>`, `a || …`, `a ?? …`), conditional prop
values (`className={a ? "x" : "y"}`, `disabled={!a || b}`), IIFEs, and conditional `.map` bodies.

Instead, **define a named function that checks the condition and returns the result.** JSX only *calls* it.

### 8.2 Examples

❌ **Not allowed**

```tsx
export function DocumentTab({ doc }: DocumentTabProps): ReactElement {
  return (
    <div className={doc.status === "failed" ? "tab tab-failed" : "tab"}>
      {doc.warningCount > 0 && <WarningBadge count={doc.warningCount} />}
      {doc.encrypted ? <LockIcon /> : t("Open")}
    </div>
  );
}
```

✅ **Required**

```tsx
export function DocumentTab({ doc }: DocumentTabProps): ReactElement {
  return (
    <div className={getTabClass(doc.status)}>
      {renderWarningBadge(doc.warningCount)}
      {renderEncryptionMark(doc.encrypted)}
    </div>
  );
}

function getTabClass(status: DocumentStatus["kind"]): string {
  // Failed documents are tinted so the problem is visible without opening them
  if (status === "failed") {
    return "tab tab-failed";
  }
  return "tab";
}

function renderWarningBadge(count: number): ReactElement | undefined {
  if (count === 0) {
    return undefined;
  }
  return <WarningBadge count={count} />;
}

function renderEncryptionMark(encrypted: boolean): ReactElement | string {
  if (encrypted) {
    return <LockIcon />;
  }
  return t("Open");
}
```

✅ **Multi-state: one function, exhaustive `switch`**

```tsx
function renderViewer(doc: OpenDocument): ReactElement | undefined {
  switch (doc.kind) {
    case "word":
      return <PagedViewer doc={doc} />;
    case "slides":
      return <SlideViewer doc={doc} />;
    case "sheet":
      return <SheetViewer doc={doc} />;
    default:
      return assertNever(doc);
  }
}
```

✅ **Whole-component early return** is allowed: the decision lives in the component body, not in JSX.

### 8.3 Details

- **Names:** `render<Thing>()` returns `ReactElement | undefined` (or `readonly ReactElement[]`); `get<Thing>()` returns
  a value; `is/has/can<Thing>()` return a boolean.
- **Placement:** helpers without hooks go at module scope **below** the component, in order of use; helpers that need
  state take it as **parameters**; a helper beyond ~30 lines or reused becomes a component or a `*.view-logic.ts`.
- **Domain decisions are not UI helpers.** "Does this platform support the slide show?", "is this link allowed?",
  "is recalculation available?" come from core (capability data, link policy). The UI helper maps the answer to
  elements.
- **Event handlers with logic are named functions too.** `onClick={() => isPlaying ? stop() : start()}` is not
  allowed; `onClick={handlePlayClick}` holds the `if`. A plain call (`onClick={() => open(doc)}`) is fine.
- **Return `undefined`, never `null`**, from render helpers.
- **Not covered:** non-JSX code (services, geometry, pixel loops, **canvas/Skia painters**) may use ternaries when a
  single expression is the clearest form. Painters are imperative drawing code, not JSX.
- **Enforcement:** ESLint `no-restricted-syntax` in the root config; `pnpm lint:render` runs it alone. It fails CI and
  cannot be disabled per line without an ADR:

```js
// eslint.config.js (excerpt; applies to **/*.tsx)
"no-restricted-syntax": ["error",
  { selector: "JSXExpressionContainer ConditionalExpression",
    message: "No conditional expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
  { selector: "JSXExpressionContainer LogicalExpression",
    message: "No logical expression inside JSX (including props and map callbacks). Use a named function (convention §8)." },
  { selector: "JSXExpressionContainer > CallExpression > ArrowFunctionExpression.callee",
    message: "No IIFE in JSX. Use a named render function (convention §8)." },
],
```

---

## 9. Naming (shared)

| Thing | Convention | Example |
|---|---|---|
| Files in shared packages | kebab-case `.ts` / `.tsx` | `detect-kind.ts`, `render-service.ts`, `paged-viewer.tsx` |
| Core module folder | kebab-case noun | `core/src/features/grid-view/` |
| Capability interface | noun, no `I` prefix | `DocumentEngine`, `FileSource`, `LinkLauncher` |
| Adapter | `<Tech><Interface>` | `WasmDocumentEngine`, `NapiDocumentEngine`, `NodeFileSource` |
| Service | `<Domain>Service` | `DocumentService`, `RenderService` |
| Document-kind specific code | `word-…`, `sheet-…`, `slides-…` | `sheet-service.ts`, `slides-show.ts` |
| Parser / codec / detector | `parse<Thing>` / `encode<Thing>` / `decode<Thing>` / `detect<Thing>` / `validate<Thing>` | `detectKind`, `decodeSettings` |
| Planner (pure) | `plan<Thing>` | `planRender`, `planGridWindow` |
| Vanilla store factory | `create<Domain>Store` | `createDocumentsStore` |
| Selector | `select<Thing>`, next to its store | `selectOpenDocuments` |
| React hook | `use<Thing>` | `useDocument` |
| Component | PascalCase, file kebab-case | `PagedViewer` in `paged-viewer.tsx` |
| Render helpers | `render<Thing>` / `get<Thing>` / `is<Thing>` (§8) | `renderWarningBadge` |
| Typed error | `<Kind>Error` | `NeedsPasswordError`, `LimitError`, `EngineError` |
| Constants | `SCREAMING_SNAKE_CASE` | `MAX_BITMAP_SIDE` |
| Booleans | `is/has/should/can` prefix | `isEncrypted`, `canRecalc` |
| Rust crates (façades) | `viewer-<kind>` (`viewer-word`, `viewer-slides`, `viewer-sheet`); vendored crates keep upstream names until an ADR renames them | `viewer-word` |
| Rust bindings | `bindings/<target>/` | `bindings/wasm/` |
| Tests | `test/<mirror path>.test.ts` in packages; `test/` or colocated in apps; Rust unit tests in the crate | `core/test/formats/detect-kind.test.ts` |
| Contract suite | `<capability>.contract.ts` | `document-engine.contract.ts` |
| Test ids | `data-testid` kebab-case `<area>-<thing>` | `page-frame`, `sheet-cell-layer`, `slide-show-next` |

---

## 10. Errors

- Typed errors live in `@viewdocs/core/errors`: `UnsupportedFormatError` (kind or extension), `NeedsPasswordError`,
  `WrongPasswordError`, `CorruptDocumentError` (redacted reason), `LimitError` (which limit), `TimeoutError`,
  `OutOfMemoryError`, `EngineError` (engine crashed or panicked; the document is lost, the app is not),
  `EngineUnavailableError` (binary missing for this platform), `NotFoundError`, `PermissionError` (file access),
  `ValidationError`, `StorageError`, `CancelledError`.
- Always attach the cause: `new StorageError("could not write settings", { cause: err })`.
- **Not found → `undefined`; failure → a typed error.**
- No silent catches. A deliberate swallow has a comment explaining why.
- User-facing text comes from `describeError(err) → { key, params }`, which the app translates. Messages are
  plain-English with a remediation ("This file needs a password", "The file is larger than this device can open
  (limit 50 MB)").
- Cancellation always surfaces as `CancelledError`; the UI treats it as "no error" (e.g. scrolling away from a page
  that was rendering).
- Errors are classified by **typed fields**, never by parsing English text. The engine's string errors are mapped to
  typed errors in **one** place per adapter (for example the password strings `PASSWORD_REQUIRED` / `WRONG_PASSWORD`
  exposed by WordCraft's docx crate map to `NeedsPasswordError` / `WrongPasswordError`).
- Errors never contain document text, passwords or full paths.

---

## 11. Engine & OS access rules

### 11.1 The engine boundary **[engine]**

- Office files are parsed, laid out and rasterised **only** in the Rust engine. TypeScript receives bitmaps, text runs,
  geometry and plain data.
- The `DocumentEngine` interface is the Contract. Adding an operation needs an ADR, an `engineApiVersion` bump, the
  Rust façade function, all three adapters and a contract test, in that order.
- Adapters pass **bytes**, not paths. The engine has no file-system, network or process access in any build target
  (the research confirms the reader APIs are byte-slice based and WASM-safe).
- Results cross the boundary as typed arrays (bitmaps, bytes) and small structured data (JSON or a binary schema
  validated by zod when they cross a process boundary). Never base64.
- Engine handles have an explicit lifetime: created by `open`, freed by `dispose()`. A handle is used by one document
  only; `dispose` is idempotent and also runs on close, reload and crash recovery.

### 11.2 Hostile input **[engine]**

- Every limit has a name, a default per platform, and a test: `maxFileBytes`, `maxOpenMillis`, `maxPages`,
  `maxBitmapSide`, `maxRenderScale`, `maxCellWindow`, `maxSearchResults`, `maxMediaBytes`. They live in
  `core/formats/limits`; the engine enforces its own bounds in addition.
- **Check before allocating.** A size, count or dimension from a document or caller is validated against its limit
  before memory is allocated for it.
- **Windows of data, never everything.** A sheet window request is capped (`maxCellWindow`); render scale and tile
  size are capped; search results are capped.
- **Timeouts and cancellation.** Open, render, find and recalc run under a deadline and an `AbortSignal`. A call that
  exceeds its deadline is abandoned, the engine process/worker is recycled, and the document shows `TimeoutError`.
- **Nothing in a document is executed or fetched:** macros, OLE objects, scripts, external relationships (linked
  images, external workbook links, remote templates) are ignored. This is a Contract of the engine façades and is
  covered by tests with crafted files (§15).
- A **hostile corpus** (crafted and fuzz-found files) runs in CI against every engine adapter: no crash, no hang, no
  unbounded memory, typed error or best-effort result only.

### 11.3 Execution

- Only adapters spawn processes, load binaries or open sockets, and they live in `engine-*`, `@viewdocs/node` or an
  app composition root. They never use `shell: true`, pass argv as an **array**, and kill the process tree on
  abort or timeout.
- Heavy work never runs on Electron's main thread or the UI thread: engine → utility process / Worker / background
  thread.
- Every long operation accepts an `AbortSignal` (§7).
- An engine crash restarts the engine process or worker and fails only the documents it held; the app, other
  documents and the UI stay up.

### 11.4 Safety policies (in core, never bypassed by UI)

| Situation | Policy |
|---|---|
| Opening a file | Read-only handle; engine receives bytes; **no write path exists** (architect §9.3) |
| File larger than the soft limit | `confirmLargeFile`; above the hard limit refuse with `LimitError` |
| Document needs a password | Ask via `ViewInteraction.requestPassword`; at most a bounded number of attempts; password kept in memory only, cleared on close; never logged or stored |
| Reader skipped or repaired parts | Show `warnings` once per document; never block viewing |
| Fonts missing | Substitute; show "n fonts substituted" once per document |
| External link clicked | `formats/links` classifies; only `http`, `https`, `mailto`; confirm unless the user opted out for that document; all other schemes blocked with a message |
| Embedded media | Played only after a user gesture unless the user enabled autoplay; media bytes never leave the app |
| External relationships (images, workbooks) | **Never fetched** |
| Macros, OLE, scripts | **Never executed** |
| Sheet recalculation | Off by default; on request only, in the engine worker, with a time limit |
| Reload after file change | Offer, never auto-replace the view silently |
| Settings write | Atomic (temp + rename) on desktop; schema-validated; unknown keys preserved |
| Recent files | Name + opaque handle/path only; never content |

### 11.5 Capabilities

- Features call interfaces. They never check which platform they're on.
- An adapter that can't do something throws `UnsupportedOnPlatformError` and the platform reports it in
  `PlatformCapabilities`. The UI reads capabilities to hide or disable features (with §8 helpers, e.g.
  `renderPresenterViewItem(capabilities)`).
- Per-OS **data** (font folders, default shortcuts, file-association lists) lives in core tables keyed by `platform`,
  passed in as data.
- The engine's own limits (formats it can read, password support) come from `EngineCapabilities`, not from guessing.

### 11.6 Rust engine rules **[engine]**

These rules come from the engines' own `AGENTS.md` files and apply to everything under `engine/`:

1. **No panics in non-test code:** no `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`.
   Every production crate root carries `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic,
   clippy::unimplemented, clippy::todo, clippy::unreachable)]`. Errors are `Result<T, E>` with a typed error.
2. **Safe Rust only** in engine crates (`unsafe_code = "forbid"` through `[workspace.lints]`).
   **Exception (ADR 0013):** the crates under `engine/bindings/*` may contain the minimum `unsafe` that their
   binding framework requires (wasm-bindgen, napi-rs, JSI/UniFFI glue). They set their own lints, contain no engine
   logic, and every `unsafe` block has a safety comment.
3. **Input-derived numbers are hostile:** use `get()` instead of `[i]`, slice strings only at char boundaries,
   checked/saturating arithmetic, clamp sizes, cap allocations, bound recursion.
4. **Catch at the boundary:** every binding function wraps the call so a panic that escapes (a bug) becomes a typed
   error (`EngineError`) instead of aborting the process, where the target supports unwinding; where it does not
   (some WASM/mobile builds), the host recycles the worker/process.
5. **Prove it:** every crash fix lands with a regression test (a crafted file in the hostile corpus plus a Rust test).
6. **Layering:** the vendored crates keep their upstream layer order. A new façade crate depends downward only.
   A layering check runs in CI. No crate depends on a UI toolkit (egui, eframe, winit, rfd), a file dialog or
   `std::process`.
7. **WASM stays buildable:** `cargo check --target wasm32-unknown-unknown` for every crate except the napi and mobile
   bindings runs in CI. A dependency that breaks it needs an ADR.
8. **Pinned and recorded:** the toolchain is pinned; each vendored engine's upstream revision, licence and the list
   of removed parts are in `engine/UPSTREAM.md`. A sync from upstream is its own PR with the diff of removed parts
   re-applied.
9. **View-only build:** write paths, editor sessions, commands, MCP, UI and media codecs are removed or feature-gated
   out of the artifacts shipped. A test asserts the façade exposes no write function.
10. **Time through one library (`chrono`), no hand-rolled calendar code** (kept from the upstream engines).

### 11.7 Assets and fonts

- Every file in `@viewdocs/fonts`, `engine/assets/` and app resources has a row in `ATTRIBUTION.md`: author, source,
  licence, SHA-256. CI (`pnpm check:assets`) fails otherwise.
- Allowed licences: OFL, Apache-2.0, MIT, CC0/public domain, CC-BY (with attribution). Never Microsoft, Adobe or other
  proprietary fonts, icons, images, templates or sounds.
- Documents asking for a proprietary font are rendered with the metric-compatible substitute (Carlito for Calibri,
  Caladea for Cambria, Liberation for Arial/Times New Roman/Courier New) or another open font; this mapping is data
  in the engines and mirrored in `@viewdocs/fonts/manifest.json`.
- UI icons are drawn in code or come from an open icon set recorded in `ATTRIBUTION.md`.

---

## 12. Interfaces, adapters & contract tests

- Platform and engine capabilities are **interfaces in `@viewdocs/core/interfaces`** (architect §4.4).
  Implementations (**adapters**) live in the adapter package or app that needs them.
- Adapters **translate** a platform/engine API into the interface. Validation and decisions are core functions that
  adapters call.
- Every interface has a **contract suite** in `@viewdocs/core/testing`, and every adapter runs it.
  `document-engine.contract.ts` runs the **same corpus** against `engine-wasm`, `engine-napi` and `engine-mobile`
  and asserts: detection results, page/slide/sheet counts, bitmap size for a given scale, text content equality,
  typed errors for password and corrupt files, cancellation, dispose idempotence and the absence of write methods.
- Only true platform or engine boundaries get an interface. Pure JS libraries are used directly inside core (behind
  a module, so they can be replaced).
- A fake for every interface (`FakeDocumentEngine` that returns scripted documents, `MemoryFileSource`, `FakeClock`,
  `ScriptedViewInteraction`) lives in `core/testing`.

---

## 13. Logging & privacy

- Use `log.debug/info/warn/error(message, context)` from `@viewdocs/core/log`. Apps register sinks (dev console,
  rotating file, OS log). **No `console.*`** in shared packages or app code, except entry files before the log facade
  is ready.
- `context` is a flat object of **allow-listed** fields: document id (random, not derived from the name), kind,
  step name, durations, byte counts, page/slide/sheet counts, bitmap dimensions, error kinds, platform, app and
  engine version.
- **Never log:** document text, cell values, notes, comments, file contents, file names or full paths (log the
  extension and size only), passwords, clipboard content, search queries, URLs clicked, author or title metadata.
- `core/log/redact` runs before every sink and on every error message shown in a debug view.
- **No telemetry** in v1; no network calls except the desktop update check (version only) and user-confirmed external
  links. If telemetry is ever added it needs an ADR and an opt-in.
- There are **no stored secrets**. Document passwords are in memory only and are never part of a task object, a store,
  a log, a protocol message beyond the single open request, or a crash report.

---

## 14. Data formats & compatibility

### 14.1 Contracts

| Contract | Owner module | Fixtures |
|---|---|---|
| `DocumentEngine` interface and message shapes (`engineApiVersion`) | `core/interfaces/document-engine`, `core/domain/models` | `core/fixtures/engine-contract/` |
| Service protocol (`protocolVersion`) | `@viewdocs/protocol` | client N ↔ host N tests |
| `settings.json` (`version`) | `core/services/settings` | `core/fixtures/settings/` |
| Supported-format matrix | `core/formats/support` | `core/fixtures/corpus/` |
| Golden renders | `core/testing/compare-images` | `core/fixtures/golden/` + manifest tolerance |
| Link policy and limits | `core/formats/links`, `core/formats/limits` | unit tests |
| Fonts pack manifest | `@viewdocs/fonts` | manifest schema test |

### 14.2 Rules

- **The corpus is ours to redistribute.** Files are created for the project or have a clear licence; each has a
  `MANIFEST.md` row (source, licence, what it covers: features, languages, encryption, size). Documents produced by
  proprietary software are included only when the owner of the document permits redistribution.
- **Goldens come from the engine at a pinned revision** (`engine/UPSTREAM.md`), generated by `tools/golden-generator`.
  They are a regression oracle, not a claim of identity with Microsoft Office. Tolerance per fixture is recorded in
  the manifest.
- Readers accept every known version; writers emit the current version. Unknown keys are preserved.
- Changing a contract needs an ADR plus fixtures for old and new.
- Cross-backend rule: the same corpus rendered by `engine-wasm` and `engine-napi` must agree within tolerance; a
  difference is a bug in an adapter or the build, not a reason to keep two sets of goldens.

---

## 15. Testing

| Target | Runner | Location | Required |
|---|---|---|---|
| `core` pure layers (`domain`, `formats`, `features`) | Vitest on **Node**, **browser** mode, and **Hermes** (compat job) | `packages/core/test/` | Every exported function: happy path plus edge/error cases; geometry has property-style tests (prefix sums, visible ranges) |
| Detection | Vitest + corpus | `packages/core/test/formats/` | Every supported extension; renamed-extension files; truncated and empty files |
| `core` services | Vitest with fakes | `packages/core/test/services/` | Every method, state transition and §11.4 policy (password loop, large file, warnings, link confirm) |
| Engine (Rust) | `cargo test`, clippy, wasm check | `engine/` | Upstream tests kept for the crates in use; a regression test per crash fix; façade tests |
| Engine adapters | Vitest integration on ubuntu/macOS/Windows | `packages/engine-*/test/` | Each adapter runs `document-engine.contract.ts` on the corpus and the **hostile corpus** |
| Golden images | `compareImages` | `packages/core/test/golden/` | Every corpus document: first page/slide/window within tolerance; cross-backend agreement |
| `react`, `ui-dom`, `ui-native` | Vitest + Testing Library (jsdom; browser mode for canvas) | `packages/*/test/` | Components render every state (opening, ready, failed, needs password, warnings) |
| Painters | Vitest browser mode + pixel compare | `packages/ui-dom/test/painters/` | Grid painter output vs goldens for a fixed window |
| Desktop E2E | Playwright `_electron` against the **built** app | `apps/desktop/e2e/` | Open each kind, scroll, zoom, search, outline, slide show, password flow, corrupt file, link confirm |
| Web E2E | Playwright | `apps/web/e2e/` | Same, within web limits |
| Mobile | Jest + Maestro smoke | `apps/mobile/` | Open each kind; memory-pressure test |
| Visual | pixelmatch baselines | `apps/*/e2e/visual/` | Every screen in light and dark |

- Test names are behaviour sentences (`"keeps showing the document when the reader skipped a part"`).
- Bug fixes add a regression test in the lowest layer where the bug lives; crashes add a crafted file to the hostile
  corpus.
- Unit tests make no network calls and spawn nothing. Real I/O only in adapter integration and E2E, each in its own
  temp dir.
- **Coverage contract:** every feature id in the plan (`F-…`) has a unit test, and every user-visible feature has an
  E2E scenario tagged with its id in the test name (`"[F-SHEET-03] frozen rows stay visible while scrolling"`).
  `pnpm check:trace` enforces it; exemptions only in `tools/trace-exemptions.json` with the owner's approval.
- **Test hooks are designed in:** the desktop app accepts `VIEWDOCS_E2E_FAKE_ENGINE=<script>` (a `FakeDocumentEngine`
  for UI-only tests), `VIEWDOCS_NO_UPDATE_CHECK=1`, `VIEWDOCS_DATA_DIR=<dir>`. They are read only in the composition
  root and are inert in packaged builds unless `--e2e` is passed.

---

## 16. Shared design tokens & i18n usage

- Colours, spacing, radius and type scale come only from `@viewdocs/tokens`. Apps may not hard-code them. Document
  paper colours (white, dark, sepia) are tokens too; the colours *inside* a document are data from the file.
- Every user-visible string goes through `t()` with keys from `@viewdocs/i18n`. New strings go into the English
  catalog first. Never concatenate translated fragments; use placeholders and ICU plurals.
- Document content, author names, sheet names and file names are **not** translated.

---

## 17. Workflow

- **Commits:** Conventional Commits, see §17.1.
- **Branches:** `task/<CARD-ID>-<kebab-title>` for plan cards; `fix/<scope>-<topic>`, `docs/<topic>` otherwise.
- **ADRs** are required for: a new top-level folder, a new shared-package dependency, a contract change
  (`engineApiVersion`, `protocolVersion`, settings), a boundary exception, disabling a lint rule (including §8), a new
  capability interface, `unsafe` outside the allowed binding crates, a vendored-engine sync policy change, any
  deviation from a convention.
- **Pull requests** state: what changed and where; which engine behaviour or core feature it relates to (crate/type
  names); contracts touched with fixture updates; capability impact (desktop/web/mobile); how it was verified (which
  tests, which corpus files).

### 17.1 Commit messages (Conventional Commits)

Every commit follows the [Conventional Commits](https://www.conventionalcommits.org/) specification.

```text
<type>(<scope>): <description>

[optional body: why the change was made]

[optional footer: BREAKING CHANGE: …, Refs: P1-08, Engine: v2]
```

- **Type** (required): `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `style`, `build`, `ci`, `chore`, `revert`
  with the usual meanings (`feat(core): add document kind detection`).
- **Scope** (strongly recommended): `core`, `formats`, `detect`, `render`, `paged-view`, `grid-view`, `search`,
  `selection`, `outline`, `slide-show`, `fonts`, `engine`, `engine-wasm`, `engine-napi`, `engine-mobile`, `protocol`,
  `react`, `ui`, `node`, `tokens`, `i18n`, `desktop`, `web`, `mobile`, `cli`, `ci`, `docs`, `plan`.
- **Description** (required): imperative, present tense, lower-case first word, no trailing period, ≤ 72 characters
  for the whole subject line.
- **Body** (optional, recommended for core and engine changes): after one blank line, explain **why**; wrap at
  100 characters.
- **Breaking changes** are marked with `!` or a `BREAKING CHANGE:` footer. In this repo a breaking change is anything
  that changes a Contract (§14), a public package export, `engineApiVersion` or `protocolVersion`.
- **Footers:** `Refs: <card id>` for plan cards; `Engine: vN` when `engineApiVersion` changes; `Protocol: vN` when the
  protocol changes.
- **No co-author or AI trailers.** Commit messages contain **no** `Co-Authored-By:` lines, no "Generated with …"
  lines and no other text that attributes the commit to an AI tool. The agent id belongs in handoff notes and PR
  descriptions, not in commits. *(Carried over from $SHAREX; the owner may reverse this rule by ADR.)*

- **Definition of done:** typecheck, lint (including §8 and the comments check), boundaries, `cargo fmt`/`clippy` for
  engine changes, and the relevant unit, contract, golden and E2E tests pass; new logic has inline step comments
  (§7.1); docs updated when structure or decisions changed; the migration map in `architect.md` §13 updated when a
  feature lands; the plan card's row updated.

---

## 18. What NOT to do (repo-wide)

- **Do not** render with inline conditions (§8).
- **Do not** parse Office files in TypeScript beyond `formats/detect`; the engine does that.
- **Do not** add a write, save, export-over-source or file-lock API anywhere.
- **Do not** pass file paths to the engine, or give it file-system, network or process access.
- **Do not** execute or fetch anything a document references (macros, OLE, external links/relationships).
- **Do not** open an external link without the policy check.
- **Do not** log or store document content, file paths or passwords.
- **Do not** load whole sheets, render unbounded scales or skip a limit check on a size that came from a document.
- **Do not** call engine functions on the UI thread, or import an engine adapter outside an app's composition root.
- **Do not** put render planning, caching, link policy or safety rules in an app, adapter or component.
- **Do not** branch shared code on the platform. Use capability data.
- **Do not** import platform APIs in `core`, or Electron/Node/WASM in `react`/`ui-*`.
- **Do not** create `apps/web`, `apps/mobile`, `apps/cli` before their phase.
- **Do not** add Expo or any `expo-*` package to `apps/mobile`, `ui-native` or `engine-mobile`: mobile is bare React Native
  (native projects are committed; native setup is done in Xcode/Gradle files, not config plugins).
- **Do not** add a dependency to `core` without a row in `packages/core/DEPENDENCIES.md` (reason + Node/browser/Hermes
  compatibility), or to the engine without checking it builds for wasm and has a compatible licence.
- **Do not** keep mutable module-level state.
- **Do not** use `console.*`.
- **Do not** return or store `null`; use `undefined`.
- **Do not** bundle proprietary fonts or assets (§11.7).
- **Do not** edit `docs/research/<engine>/`; change the vendored copy in `engine/` and record it.
- **Do not** use `unsafe` outside `engine/bindings/*`.
- **Do not** use `unwrap`/`expect`/`panic!` in non-test Rust code.
- **Do not** change a contract (§14) without an ADR and fixtures.
- **Do not** use path aliases, default exports (outside allowed entry files) or TS `enum`.
- **Do not** leave non-trivial logic explained only by a header JSDoc.

---

## 19. Recipes (repo-wide)

**Port an engine capability into the viewer**
1. Find it in the research doc for that engine and in the vendored source (crate, type or function name).
2. Add or extend the Rust façade function in `engine/crates/viewer-<kind>` (no panics, bounded inputs, a Rust test).
3. Add the operation to `DocumentEngine` (types in `core/domain`, interface in `core/interfaces`), bump
   `engineApiVersion`, update **all** adapters and the contract suite and fake.
4. Put the pure planning/geometry parts in `core/features`, the orchestration in `core/services` with `// Engine:`
   comments and the §11.4 policies.
5. Expose it in `@viewdocs/protocol`, then add a hook in `@viewdocs/react`.
6. Build the UI in `ui-dom` / `ui-native` following §8, with capability-driven visibility.
7. Add corpus files, goldens and an E2E scenario; update `architect.md` §13.

**Add support for a file format the engine already reads**
1. Add the extension to `core/formats/support` (kind, flags) and the detection rule if the signature is new.
2. Add corpus files (redistributable) and a manifest row; add the golden.
3. Run the contract suite on all adapters; update the platform scope table if the format is reduced anywhere.

**Add a document-kind feature (for example "show comments")**
1. Check the engine exposes it (`LayoutOptions`, `DisplayOptions`, `CellView` fields); if not, see "Port an engine
   capability".
2. Add the capability flag, the view-setting, and a `ViewService` method in core.
3. Add the UI control through a render helper (§8) hidden or disabled by capability.
4. Test in core (fake engine) and in the contract suite (real engine).

**Add a capability interface**
1. Write an ADR. Add the interface in `packages/core/src/interfaces/<capability>.ts` (+ typed errors).
2. Add a fake and a contract suite in `packages/core/src/testing/`.
3. Add the `ViewerFeature` entries and the capability values per platform.
4. Implement the adapter in each active app (running the contract suite).

**Add a screen or dialog**
1. Put it in `@viewdocs/ui-dom/src/<area>/` (and `ui-native` when mobile is active), kebab-case file, PascalCase
   component.
2. Data from `@viewdocs/react` hooks only; decisions in `render/get/is` helpers (§8); domain answers from core.
3. Strings through `t()`, colours from tokens, `data-testid`s on interactive elements; tests for every state.

**Add a font to the pack**
1. Verify the licence (OFL or compatible) and that it is the open substitute for a named proprietary font or a script
   gap.
2. Add the file to `@viewdocs/fonts`, a manifest row and an `ATTRIBUTION.md` row (CI checks both).
3. Re-run the golden corpus; record page-count changes.

**Vendor or sync an engine**
1. Copy with `engine/tools/scaffold.py` (checks the dependency closure and asset paths without needing `cargo`).
2. Record the upstream revision and licence in `engine/UPSTREAM.md`; list what was removed.
3. `cargo check` bottom-up, then `cargo test` and record the baseline; remove write paths and editor code in small
   commits; run the contract suite and goldens.

**Change a data format or the protocol**
1. Write an ADR with the migration and compatibility plan.
2. Update the codec, the readers for all versions and the fixtures (§14). For the protocol, bump `protocolVersion`;
   for the engine interface, `engineApiVersion`.

**Start a future app** (web, mobile, cli)
1. Confirm the phase gate in `plan/`.
2. Write `docs/<platform>/convention.md` from the platform README and this file.
3. Write ADRs for the platform's open decisions (for mobile: the result of spike S3), then create the folder.
