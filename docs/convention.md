# ViewDocs: Repository Convention

This is the repo-wide rulebook for the ViewDocs monorepo, a read-only viewer for Word, Excel and PowerPoint
documents. It defines what is true for **every** package and app:

- repository layout
- package boundaries and dependency direction
- engine-access and OS-access rules (documents are hostile input)
- TypeScript, engine coding, naming, and **rendering rules**
- errors, logging, privacy, data-format compatibility
- testing and workflow

It is adapted from ShareX's convention (`/Users/tam/data/ai/shareX/docs/convention.md`, cited as `$SHAREX`). Where a
rule is unchanged, it keeps ShareX's wording so people moving between the repos meet the same rules. Rules that exist
only because ViewDocs contains a **document engine** (`@viewdocs/engine-ts`, a TypeScript port of WordCraft,
DeckCraft and GridCraft; see [`research/`](research/) and ADR 0018) are marked **[engine]**.

**This is the only convention file.** Platform-specific rules are sections of this file, after the repo-wide ones, so
there is one place to read and one place to keep true:

| Platform | Rules | Status |
|---|---|---|
| Desktop (`apps/desktop`, Electron: Windows, macOS, Linux) | §20 | **Active** |
| Web (`apps/web`) | a section of this file, written when Phase 5 starts (intent in `web/README.md`) | Future |
| Mobile (`apps/mobile`, bare React Native, no Expo) | §21 | **Active** (iOS simulator verified; Android scaffolded) |
| CLI (`apps/cli`) | a section of this file, written when Phase 7 starts (intent in `cli/README.md`) | Future |
| VS Code (`apps/vscode`, the "Doc View" extension) | §22 (ADR 0029) | **Active** |
| Engine (`packages/engine-ts`, TypeScript) | §11.6 | **Active** |

**Precedence:** §0 to §19 → the platform sections §20 to §22 (which may add rules but may not relax §0 to §19) → code.

- On system design, [`architect.md`](architect.md) wins.
- On scope and sequencing, [`plan/`](plan/) wins.
- On *what the engine should do*, the research documents in [`research/`](research/) and the reference Rust
  sources (`docs/research/<engine>/` at the revisions in `research/UPSTREAM.md`) are the reference.

Deviations require an ADR in [`adr/`](adr/).

**Placeholder names:** `@viewdocs/*` is the working package scope and "ViewDocs" the working product name. If the
name changes (architect §14.2), rename it once, everywhere.

**Engine references** always cite the engine and a crate, type or function name (`$WORDCRAFT layout::layout`,
`$GRIDCRAFT engine/io.rs open_bytes_with`), never a line number (line numbers drift). The reference revision is in
`docs/research/UPSTREAM.md`.

---

## 0. Non-negotiable rules (all packages, all apps)

1. **All non-UI, non-engine functionality lives in `@viewdocs/core`.** Format detection, render planning and caching,
   paged-view and grid geometry, search, selection, outline, link policy, slide-show control, settings, recents and
   orchestration services are never re-implemented in an app. Apps compose core and render it (§5.1).
2. **The engine is reached only through `DocumentEngine`.** Parsing, layout and rasterisation of Office files happen in
   `@viewdocs/engine-ts` and nowhere else. No other package parses an Office file's internals (beyond the cheap
   routing check in core's `formats/detect`), and only an app's composition root, tools and tests import the
   engine (§11, §12).
3. **The viewer never alters the user's file.** There is no write, save, lock or "export over the source" API in any
   interface. Files are opened read-only and the engine receives bytes, not a path (§11.4).
4. **Documents are hostile input.** Every byte, size, count, coordinate and string that comes from a document is
   untrusted. The engine runs isolated (worker, utility process or background runtime) with limits; nothing in a
   document is executed, fetched or opened without a policy check (§11.2, §11.4).
5. **Dependencies point one way:** `core ← protocol / react / engine-ts / node ← ui-dom, ui-native ← apps/*` (§6).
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
    the desktop section (§20), not in core.

---

## 1. Platforms & status

| Target | Folder | Status |
|---|---|---|
| **Desktop** (Windows, macOS, Linux) | `apps/desktop` | **Active** (Phase 3 done; Phase 4 hardening open) |
| Web | `apps/web` | Future (Phase 5) |
| Mobile (iOS, Android) | `apps/mobile` | **Active** (Phase 6 started; see `plan/mobile-app-plan.md`) |
| VS Code ("Doc View") | `apps/vscode` | **Active** (see `plan/vscode-extension-plan.md`) |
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
| Language (engine) | **TypeScript**, same `tsconfig.base.json`; `packages/engine-ts` compiles with core's guard (`lib: ["ES2022"]`, `types: []`, one `ambient.d.ts`) | One language for the whole product (ADR 0018) |
| Module format | ES modules everywhere (`"type": "module"`) | Core must load in Node, browsers/Workers, Hermes |
| Unit tests | **Vitest** (Node; browser mode for core's and the engine's browser run and DOM packages; a Hermes compat job); **Jest** with the React Native preset for `ui-native` components (ADR 0011) | |
| Image tests | `compareImages` from `@viewdocs/core/testing` (pixel diff with tolerance), golden PNGs under `fixtures/golden/` | Renders are verified by pixels |
| E2E | Playwright for Electron (desktop), Playwright (web), **Detox** (mobile, ADR 0028; replaces Maestro) | |
| Boundaries | **dependency-cruiser** in CI, including the engine's internal layering (§11.6) | Enforces §6 mechanically |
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
│   ├── research/                    [now]    engine studies, read-only reference sources, UPSTREAM.md
│   ├── adr/                         [now]    architecture decision records
│   ├── plan/  flow/  testing/       [now]    phases and cards · behaviour specs · test strategy
│   ├── design/  review/  issue/     [now]    design system and screens · reviews · tracked issues
│   └── web/  cli/                   [future] README with intent only
├── packages/
│   ├── core/                        [now]    @viewdocs/core
│   ├── protocol/                    [now]    @viewdocs/protocol
│   ├── react/                       [now]    @viewdocs/react
│   ├── ui-dom/                      [now]    @viewdocs/ui-dom
│   ├── ui-native/                   [now]    @viewdocs/ui-native
│   ├── engine-ts/                   [now]    @viewdocs/engine-ts: the document engine (ADR 0018)
│   ├── node/                        [now]    @viewdocs/node: Node adapters (desktop main + CLI)
│   ├── fonts/  tokens/  i18n/       [now]    data packages
├── tools/                           [now]    viewdocs-dev, check-comments, check-trace, check-assets, clean; later gen-fixtures, golden-generator
└── apps/
    ├── desktop/                     [Phase 3] Electron
    ├── web/                         [future] Phase 5
    ├── mobile/                      [now]    bare React Native (Phase 6)
    └── cli/                         [future] Phase 7
```

**Each file has one home.** If a file doesn't clearly belong in one of these places, either the design is wrong or
it needs an ADR. Don't invent a top-level folder.

---

## 4. Documentation layout rules

- Repo-wide documents sit directly in `docs/`. **There is one convention file, `docs/convention.md`**: a platform's rules
  are a numbered section of it (§20 desktop, §21 mobile, §22 VS Code), never a separate `docs/<platform>/convention.md`.
- A platform section states its status (`First` / `Active` / `Future`) in its first lines.
- Future-platform documents (`docs/web/`, `docs/cli/`) describe **intent, constraints and open decisions only**.
- Every ADR is one file, `docs/adr/NNNN-kebab-title.md`, from `docs/adr/0000-template.md`. The numbers in
  `architect.md` §14.1 are reserved.
- Every core service and every engine module names the **reference it ports** in its header comment
  (`// Engine: $GRIDCRAFT engine/io.rs open_bytes_with`).
- `docs/research/<engine>/` is a **read-only reference copy**. Never edit it; the port lives in
  `packages/engine-ts`, and the reference revision is recorded in `docs/research/UPSTREAM.md`.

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
- Never import Electron, `window.viewdocsBridge`, a transport or the engine. The app shell injects services through
  a provider.
- Painters (canvas in `ui-dom`, Skia in `ui-native`) **draw what core decided**: visible range, cell rectangles,
  overflow and clipping come from `features/grid-view`; the painter has no layout logic of its own.
- The two UI packages must produce the same result for the same state; shared logic that is not DOM/RN specific
  belongs in core.
- **Mobile is bare React Native (no Expo).** `ui-native` and `apps/mobile` use only libraries that
  work in the bare workflow; every native dependency is listed in `apps/mobile/DEPENDENCIES.md` with its iOS (Pod) and
  Android (Gradle) setup and licence. The React Native version is pinned and upgraded by ADR.

### 5.5 `@viewdocs/engine-ts`: the document engine **[engine]**

The only package that parses, lays out and rasterises Office files (ADR 0018). It implements
`@viewdocs/core/interfaces` `DocumentEngine` for Word, Slides and Sheets and runs the engine contract suite.

| | |
|---|---|
| **Contains** | `package/`, `crypto/`, `image/`, `fonts/`, `raster/`, `scene/` (foundation); `chart/`, `formats/`, `word/`, `slides/`, `sheet/` (document kinds); `engine.ts`, `index.ts` (architect §4.8) |
| **May depend on** | `@viewdocs/core` (interfaces, domain types, errors) and pure, ESM, Hermes-compatible libraries listed in `packages/engine-ts/DEPENDENCIES.md` (today: `fflate`) |
| **Must not** | Import DOM, Node built-ins, Electron, React, React Native, workers or transports; read files, the network or the clock directly (time is injected); hold mutable module-level state (constant tables are fine) |
| **Runs on** | Node, browsers and Web Workers, Hermes; always off the UI thread (host chosen by the app) |
| **Compile-time guard** | Same as core: `"lib": ["ES2022"]`, `"types": []`, one `src/ambient.d.ts` |

- **No viewer feature is added in the engine.** Planning, caching, policies and orchestration stay in core. If the
  viewer needs a new engine operation, add it to the `DocumentEngine` interface and `engineApiVersion` first (ADR),
  then to the engine, the fake and the contract suite (§12).
- **Where the engine runs is the app's business.** A worker or process host lives in the app's composition root; the
  engine knows nothing about it.

### 5.6 `@viewdocs/node`: Node adapters

Node implementations of core interfaces shared by desktop main and the CLI (`NodeFileSource` read-only,
`NodeKeyValueStore`, `NodeFontProvider`, the font-pack reader, log sinks). Native modules live **only** here or in
`apps/desktop`, each listed in `packages/node/DEPENDENCIES.md` with its prebuild/rebuild story.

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
- `"sideEffects": false` for every package except apps.
- Heavy optional features are separate subpaths so apps bundle only what they use.

---

## 6. Dependency direction & enforcement

```
@viewdocs/tokens   @viewdocs/i18n   @viewdocs/fonts      (standalone, no internal deps)
@viewdocs/core                                            (no internal deps)
@viewdocs/protocol     → core
@viewdocs/engine-ts    → core (interfaces, domain types, errors)
@viewdocs/node         → core
@viewdocs/react        → protocol, core
@viewdocs/ui-dom       → react, protocol (types), core (types + pure layers), tokens, i18n
@viewdocs/ui-native    → react, core (types + pure layers), tokens, i18n
apps/*                 → any package above; never another app
```

| From ↓ may import → | core | protocol | engine-ts | node | react | ui-dom | ui-native | tokens / i18n / fonts | apps |
|---|---|---|---|---|---|---|---|---|---|
| `core` | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `protocol` | ✅ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `engine-ts` | ✅ interfaces, domain, errors | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| `node` | ✅ | ❌ | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ | ❌ |
| `react` | ✅ | ✅ | ❌ | ❌ | ✅ own | ❌ | ❌ | ❌ | ❌ |
| `ui-dom` | ✅ types + pure | ✅ types | ❌ | ❌ | ✅ | ✅ own | ❌ | ✅ | ❌ |
| `ui-native` | ✅ types + pure | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ own | ✅ | ❌ |
| `tokens`, `i18n`, `fonts` | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ own | ❌ |
| `apps/*` | ✅ | ✅ | ✅ (composition root and engine host only) | ✅ (not web/mobile) | ✅ | ✅ (not mobile) | ✅ (mobile only) | ✅ | ❌ other apps |

- Import across packages **by package name and exported subpath** (`@viewdocs/core/features`), never by relative path.
- CI fails on any boundary violation, on a platform global in `core`, on an Electron/Node import in
  `ui-*`/`react`, and on an engine import anywhere but an app's composition root, tools and tests.
- **Where does new code go?** Ask in this order:
  1. Is it Office parsing, layout, shaping or rasterisation? → the **engine** (`packages/engine-ts`), exposed
     through `DocumentEngine`.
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
- **Named exports only.** Allowed default exports (Electron/Vite entry files, React Native `index.js`/`App` entry, lazy route modules) are the only exceptions.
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
This applies to every `.ts`/`.tsx` file in packages and apps and to every tool script (`.mjs`).

**Enforcement (not optional).** The rule applies to every implementation, code change, PR and new file, including
tests, `.tsx` components, `apps/*` and `tools/*.mjs`.

- **Checker:** `tools/check-comments.mjs` (`pnpm check:comments`, part of `pnpm check`) parses every `.ts`/`.tsx` file
  under `packages/*/{src,test}`, `apps/*/{src,scripts,e2e,test}` and every `tools/**/*.mjs` with the TypeScript
  compiler.
- **Threshold (the checker's rule):** every function whose body spans **6 or more lines** has at least
  `floor(lines / 10) + 1` inline comment lines inside it. Tests count; a header JSDoc does not.
- **No baseline:** the whole code base passes, so every violation is new and must be fixed, not allowed.
- **Where it runs:**
  1. **Claude Code:** a PostToolUse hook (`.claude/settings.json` → `tools/comment-hook.mjs --hook`) checks each
     edited file and feeds violations back.
  2. **Commit:** `.githooks/pre-commit` (`tools/comment-hook.mjs --staged`, installed by `pnpm i` via `prepare`)
     checks the staged files.
  3. **`pnpm check`:** includes `check:comments` across the whole repo.
  4. **CI / PR:** not set up yet — there is no CI workflow or PR template.

The checker is a floor. Guards, argv choices, formulas and workarounds still need their comment by the table below,
even in a function short enough to pass.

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
| Adapter | `<Tech><Interface>` | `TsDocumentEngine`, `NodeFileSource`, `NodeKeyValueStore` |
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
| Engine folders | one folder per foundation area or document kind, kebab-case | `engine-ts/src/word/`, `engine-ts/src/raster/` |
| Engine readers | `read<Format>` returning a model; `create<Kind>Handle` building the handle | `readDocx`, `readXlsb`, `createSlidesHandle` |
| Tests | `test/<mirror path>.test.ts` in packages; `test/` or colocated in apps | `core/test/formats/detect-kind.test.ts` |
| Contract suite | `<capability>.contract.ts` | `document-engine.contract.ts` |
| Test ids | `data-testid` kebab-case `<area>-<thing>` | `page-frame`, `sheet-cell-layer`, `slide-show-next` |

---

## 10. Errors

- Typed errors live in `@viewdocs/core/errors`: `UnsupportedFormatError` (kind or extension), `NeedsPasswordError`,
  `WrongPasswordError`, `CorruptDocumentError` (redacted reason), `LimitError` (which limit), `TimeoutError`,
  `OutOfMemoryError`, `EngineError` (engine crashed or panicked; the document is lost, the app is not),
  `EngineUnavailableError` (the engine host could not start), `NotFoundError`, `PermissionError` (file access),
  `ValidationError`, `StorageError`, `CancelledError`.
- Always attach the cause: `new StorageError("could not write settings", { cause: err })`.
- **Not found → `undefined`; failure → a typed error.**
- No silent catches. A deliberate swallow has a comment explaining why.
- User-facing text comes from `describeError(err) → { key, params }`, which the app translates. Messages are
  plain-English with a remediation ("This file needs a password", "The file is larger than this device can open
  (limit 50 MB)").
- Cancellation always surfaces as `CancelledError`; the UI treats it as "no error" (e.g. scrolling away from a page
  that was rendering).
- Errors are classified by **typed fields**, never by parsing English text. The engine throws only the typed errors
  of `@viewdocs/core/errors` (for example `NeedsPasswordError` / `WrongPasswordError`, where the reference returns
  the strings `PASSWORD_REQUIRED` / `WRONG_PASSWORD`); anything else that escapes is wrapped as `EngineError` by the
  host.
- Errors never contain document text, passwords or full paths.

---

## 11. Engine & OS access rules

### 11.1 The engine boundary **[engine]**

- Office files are parsed, laid out and rasterised **only** in `@viewdocs/engine-ts`. Everything else receives
  bitmaps, text runs, geometry and plain data.
- The `DocumentEngine` interface is the Contract. Adding an operation needs an ADR, an `engineApiVersion` bump, the
  engine implementation, the fake and a contract test, in that order.
- Callers pass **bytes**, not paths. The engine has no file-system, network or process access on any runtime.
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

- Only adapters spawn processes, load binaries or open sockets, and they live in `@viewdocs/node` or an app
  composition root (including the engine host). They never use `shell: true`, pass argv as an **array**, and kill the process tree on
  abort or timeout.
- Heavy work never runs on Electron's main thread or the UI thread: engine → utility process / Worker / background
  runtime.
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

### 11.6 Engine coding rules **[engine]**

These rules carry the reference engines' own `AGENTS.md` rules over to TypeScript and apply to everything under
`packages/engine-ts`:

1. **Only typed errors leave the engine.** Readers throw `CorruptDocumentError`, `LimitError`,
   `UnsupportedFormatError`, `NeedsPasswordError`/`WrongPasswordError` or `CancelledError`; a bare `Error` is a bug.
   Optional parts that fail to parse are skipped and counted as a warning instead of failing the open.
2. **Input-derived numbers are hostile:** never index with an unchecked value (`noUncheckedIndexedAccess` stays on;
   use `?? fallback`), clamp counts and sizes, check a size against its limit **before** allocating, and guard
   arithmetic that feeds an allocation (`Number.isFinite`, upper bounds).
3. **Bound every walk.** Recursion over document structure has an explicit depth limit (XML depth, nested tables,
   composite glyphs, formula nesting, style chains with a `seen` set); loops over records have a count cap; sector
   and style chains detect cycles.
4. **No dynamic code:** no `eval`, `new Function`, dynamic `import()` of data or `RegExp` built from document text
   without escaping.
5. **No I/O, no globals:** no file system, network, timers or clock reads (time and limits are passed in); no
   platform globals beyond `src/ambient.d.ts`; no mutable module-level state.
6. **Prove it:** every crash or hang fix lands with a crafted file (or generator) in the hostile tests; every ported
   feature lands with a test named with its plan id (`[F-WORD-14] …`).
7. **Layering:** foundation folders (`package`, `crypto`, `image`, `fonts`, `raster`, `scene`) never import the
   kind folders (`word`, `slides`, `sheet`, `chart`, `formats`); dependency-cruiser enforces it. No circular imports.
8. **Port, don't invent.** Each module names the reference it follows (`// Engine: $DECKCRAFT render::fill`). Where
   the port deliberately differs (a simpler rule, a missing case), the comment says so.
9. **View-only:** no write paths, editor sessions, commands, MCP, UI or media codecs are ported. The contract suite
   asserts the engine exposes no write method.
10. **Performance is measured:** hot paths (rasteriser, layout, XML, decoders) use typed arrays and avoid per-item
    allocation in inner loops; a change that slows the spike T2 benchmarks beyond the recorded budget needs a note in
    the plan.

### 11.7 Assets and fonts

- Every file in `@viewdocs/fonts`, any data asset of the engine and app resources has a row in `ATTRIBUTION.md`:
  author, source, licence, SHA-256. CI (`pnpm check:assets`) fails otherwise.
- Allowed licences: OFL, Apache-2.0, MIT, CC0/public domain, CC-BY (with attribution). Never Microsoft, Adobe or other
  proprietary fonts, icons, images, templates or sounds.
- Documents asking for a proprietary font are rendered with the metric-compatible substitute (Carlito for Calibri,
  Caladea for Cambria, Liberation for Arial/Times New Roman/Courier New) or another open font; this mapping is data
  in the engine (`fonts/font-db.ts`) and mirrored in `@viewdocs/fonts/manifest.json`.
- UI icons are drawn in code or come from an open icon set recorded in `ATTRIBUTION.md`.

---

## 12. Interfaces, adapters & contract tests

- Platform and engine capabilities are **interfaces in `@viewdocs/core/interfaces`** (architect §4.4).
  Implementations (**adapters**) live in the adapter package or app that needs them.
- Adapters **translate** a platform/engine API into the interface. Validation and decisions are core functions that
  adapters call.
- Every interface has a **contract suite** in `@viewdocs/core/testing`, and every adapter runs it.
  `document-engine.contract.ts` runs the **same corpus** against `engine-ts` on every runtime it ships on (Node,
  browser worker, Hermes) and asserts: detection results, page/slide/sheet counts, bitmap size for a given scale, text content equality,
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
- **Goldens come from `engine-ts` at a pinned commit**, generated by `tools/golden-generator`. They are a regression
  oracle, not a claim of identity with Microsoft Office. Fidelity is checked against **reference renders** (Office or
  LibreOffice, when the document may be redistributed) with a tolerance per fixture recorded in the manifest.
- Readers accept every known version; writers emit the current version. Unknown keys are preserved.
- Changing a contract needs an ADR plus fixtures for old and new.
- Cross-runtime rule: the same corpus rendered on Node, a browser worker and Hermes (and, if ADR 0018's draw lists
  land, by the software rasteriser and the platform painters) must agree within tolerance; a difference is a bug,
  not a reason to keep two sets of goldens.

---

## 15. Testing

| Target | Runner | Location | Required |
|---|---|---|---|
| `core` pure layers (`domain`, `formats`, `features`) | Vitest on **Node**, **browser** mode, and **Hermes** (compat job) | `packages/core/test/` | Every exported function: happy path plus edge/error cases; geometry has property-style tests (prefix sums, visible ranges) |
| Detection | Vitest + corpus | `packages/core/test/formats/` | Every supported extension; renamed-extension files; truncated and empty files |
| `core` services | Vitest with fakes | `packages/core/test/services/` | Every method, state transition and §11.4 policy (password loop, large file, warnings, link confirm) |
| Engine | Vitest on Node, browser mode and Hermes (compat job), on ubuntu/macOS/Windows | `packages/engine-ts/test/` | `document-engine.contract.ts` on the corpus and the **hostile corpus**; a test per feature id; a regression test per crash fix |
| Golden images | `compareImages` | `packages/engine-ts/test/golden/` | Every corpus document: first page/slide/window within tolerance; cross-runtime agreement |
| `react`, `ui-dom`, `ui-native` | Vitest + Testing Library (jsdom; browser mode for canvas) | `packages/*/test/` | Components render every state (opening, ready, failed, needs password, warnings) |
| Painters | Vitest browser mode + pixel compare | `packages/ui-dom/test/painters/` | Grid painter output vs goldens for a fixed window |
| Desktop E2E | Playwright `_electron` against the **built** app | `apps/desktop/e2e/` | Open each kind, scroll, zoom, search, outline, slide show, password flow, corrupt file, link confirm |
| Web E2E | Playwright | `apps/web/e2e/` | Same, within web limits |
| `ui-native` | Jest (React Native preset) + Testing Library | `packages/ui-native/test/` | Components render every state |
| Mobile E2E | **Detox** (iOS simulator and Android emulator; ADR 0028) | `apps/mobile/e2e/` | Open each kind, scroll, zoom, search, dialogs, restart, memory warning, engine crash |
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
  capability interface, a new engine runtime dependency, moving to a new reference revision of the Rust engines (or
  changing that policy), any deviation from a convention.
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
  `selection`, `outline`, `slide-show`, `fonts`, `engine`, `word`, `slides`, `sheet`, `protocol`, `react`, `ui`,
  `node`, `tokens`, `i18n`, `desktop`, `web`, `mobile`, `cli`, `ci`, `docs`, `plan`.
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

- **Definition of done:** typecheck, lint (including §8 and the comments check), boundaries, trace and assets checks,
  and the relevant unit, contract, golden and E2E tests pass; new logic has inline step comments
  (§7.1); docs updated when structure or decisions changed; the migration map in `architect.md` §13 updated when a
  feature lands; the plan card's row updated.

---

## 18. What NOT to do (repo-wide)

- **Do not** render with inline conditions (§8).
- **Do not** parse Office files outside `@viewdocs/engine-ts` (core's `formats/detect` routing sniff is the only
  exception).
- **Do not** add a write, save, export-over-source or file-lock API anywhere.
- **Do not** pass file paths to the engine, or give it file-system, network or process access.
- **Do not** execute or fetch anything a document references (macros, OLE, external links/relationships).
- **Do not** open an external link without the policy check.
- **Do not** log or store document content, file paths or passwords.
- **Do not** load whole sheets, render unbounded scales or skip a limit check on a size that came from a document.
- **Do not** call engine functions on the UI thread, or import the engine outside an app's composition root, tools
  or tests.
- **Do not** put render planning, caching, link policy or safety rules in an app, adapter or component.
- **Do not** branch shared code on the platform. Use capability data.
- **Do not** import platform APIs in `core`, or Electron/Node/WASM in `react`/`ui-*`.
- **Do not** create `apps/web`, `apps/cli` before their phase (`apps/mobile` started with Phase 6).
- **Do not** add Expo or any `expo-*` package to `apps/mobile` or `ui-native`: mobile is bare React Native
  (native projects are committed; native setup is done in Xcode/Gradle files, not config plugins).
- **Do not** add a dependency to `core` without a row in `packages/core/DEPENDENCIES.md` (reason + Node/browser/Hermes
  compatibility), or to the engine without an ADR and a row in `packages/engine-ts/DEPENDENCIES.md` (pure, ESM,
  runs on Node, browsers and Hermes, compatible licence).
- **Do not** keep mutable module-level state.
- **Do not** use `console.*`.
- **Do not** return or store `null`; use `undefined`.
- **Do not** bundle proprietary fonts or assets (§11.7).
- **Do not** edit `docs/research/<engine>/`; port the behaviour into `packages/engine-ts` and cite it.
- **Do not** let a bare `Error` escape the engine, or recurse over document structure without a depth limit (§11.6).
- **Do not** change a contract (§14) without an ADR and fixtures.
- **Do not** use path aliases, default exports (outside allowed entry files) or TS `enum`.
- **Do not** leave non-trivial logic explained only by a header JSDoc.

---

## 19. Recipes (repo-wide)

**Port an engine capability into the viewer**
1. Find it in the research doc for that engine and in the reference source (crate, type or function name).
2. Port it into the matching `packages/engine-ts/src/<area>/` module with a `// Engine:` reference, bounded inputs
   (§11.6) and a test named with its feature id.
3. If the viewer needs a new operation, add it to `DocumentEngine` (types in `core/domain`, interface in
   `core/interfaces`), bump `engineApiVersion`, update the engine, the contract suite and the fake.
4. Put the pure planning/geometry parts in `core/features`, the orchestration in `core/services` with `// Engine:`
   comments and the §11.4 policies.
5. Expose it in `@viewdocs/protocol`, then add a hook in `@viewdocs/react`.
6. Build the UI in `ui-dom` / `ui-native` following §8, with capability-driven visibility.
7. Add corpus files, goldens and an E2E scenario; update `architect.md` §13.

**Add support for a file format the engine already reads**
1. Add the extension to `core/formats/support` (kind, flags) and the detection rule if the signature is new.
2. Add corpus files (redistributable) and a manifest row; add the golden.
3. Run the contract suite on every runtime; update the platform scope table if the format is reduced anywhere.

**Add a document-kind feature (for example "show comments")**
1. Check the engine exposes it (`WordView`, `CellView`, `SheetObjects` fields); if not, see "Port an engine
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

**Move to a newer reference revision**
1. Update the checkout under `docs/research/<engine>/` (outside any other change) and the row in
   `docs/research/UPSTREAM.md`.
2. Diff the reference areas the port cites (`grep -r "// Engine: \$WORDCRAFT"`) and list what changed upstream.
3. Port the changes that matter to a viewer, each with its feature-id test; re-run the contract suite and goldens.

**Change a data format or the protocol**
1. Write an ADR with the migration and compatibility plan.
2. Update the codec, the readers for all versions and the fixtures (§14). For the protocol, bump `protocolVersion`;
   for the engine interface, `engineApiVersion`.

**Start a future app** (web, mobile, cli)
1. Confirm the phase gate in `plan/`.
2. Add the platform's rules as the next numbered section at the end of this file (§23, §24, …), from the platform README
   and this file. Do not create a separate convention file.
3. Write ADRs for the platform's open decisions (for mobile: the result of spike T1), then create the folder.

---

## 20. Desktop app (`apps/desktop`)

Status: **Active.** Adds to §0 to §19; it may not relax them. Process model: [ADR 0020](adr/0020-desktop-process-model.md).

### 20.1 Processes and folders

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `src/main` | Electron main | `electron`, Node, `@viewdocs/core/formats` | parse documents, read document bytes, keep services |
| `src/engine` | Electron **utility process** | `core`, `engine-ts`, `node`, `protocol` | import `electron` at runtime (type imports only), touch windows or dialogs |
| `src/preload` | sandboxed preload | `electron` (ipcRenderer, contextBridge, webUtils) | expose more than the bridge in `shared/messages.ts` |
| `src/renderer` | sandboxed renderer | `ui-dom`, `react`, `protocol`, `tokens`, `i18n` | import Node, Electron, the engine or the Node adapters |
| `src/shared` | all of the above | types and constants only | hold logic |

Boundaries are enforced by dependency-cruiser (`renderer-no-node`, `renderer-no-electron`, `desktop-engine-only-in-host`).

### 20.2 Rules

1. The window has `contextIsolation`, `sandbox`, no `nodeIntegration`; navigation, new windows, webviews and every
   permission request are denied. The page has a strict CSP (`default-src 'none'`, scripts and styles from the bundle only,
   images from `data:`/`blob:`, no network).
2. The renderer receives **one** `MessagePort` to the engine process (`viewdocs:connect` → `viewdocs:port`) and three bridge
   functions: full screen, and the files of a drop. It never receives a path: file ids in snapshots are per-session tokens.
3. Paths enter only through main: the open dialog, launch arguments, `open-file` and drops (read by the preload with
   `webUtils`, then filtered by main: absolute, supported extension, at most 64).
4. The engine process may use Node (it reads files read-only and the settings file) but never opens a window, a socket or a child.
5. Settings live in `settings.json` in the app data folder, written by core through `NodeKeyValueStore`. No telemetry, no network.
6. UI state that is a preference (theme, sidebar, status bar, layout, markup, paper) goes through `updateView`; state that
   belongs to one open document (zoom, current page, selection) stays in the renderer.

### 20.3 Build, run, test

```bash
pnpm install
pnpm --filter @viewdocs/desktop build      # tsc -b of the packages, esbuild (main, engine, preload), vite (renderer), fonts, engine code cache
pnpm desktop                               # build and start
pnpm e2e                                   # build, then drive the app with Playwright (screenshots in apps/desktop/e2e/screenshots)
cd apps/desktop && node e2e/run.mjs --spec=02 --grep=search   # one spec file, tests whose name contains "search" (does NOT rebuild)
cd apps/desktop && node e2e/run.mjs --spec=08 --update-baselines   # rewrite the pixel baselines of this platform
node apps/desktop/e2e/perf.mjs             # timings on a 177-page document and a 200,000-row sheet (after a build)
```

The engine process starts from `dist/engine/boot.cjs`, a few hundred bytes that load `host.cjs` (the engine bundle) with the V8 code
cache `host.cjs.cache`. The build makes that cache with this repo's Electron binary (`scripts/make-code-cache.mjs`); it is never
written at run time (`issue/desktop-performance.md` §8). Node-side bundles are minified for whitespace and syntax only: identifiers
keep their names, so error names in logs stay readable and no `keepNames` wrappers slow the hot paths. One copy of each
`name@version` is bundled, whatever the install layout.

### 20.4 Packaging

```bash
pnpm dist                   # installers for this machine's platform and architecture (build first), into apps/desktop/release/<version>/
pnpm dist:mac | dist:win | dist:linux     # one platform (macOS: DMG + zip; Windows: NSIS; Linux: AppImage + deb)
pnpm dist:all               # every platform: macOS arm64 + x64, Windows x64, Linux x64
pnpm build:full             # pnpm check, pnpm test, then dist:all
cd apps/desktop && node scripts/package.mjs --dir --skip-build   # unpacked app folder only, from the existing dist/ (quick check)
```

`scripts/package.mjs` stages `dist/` without source maps and with a dependency-free `package.json` per target, so the asar holds only
the bundles and the font pack (~12 MB). The code cache ships only in the target that matches the build machine (another V8 build
would refuse it). File associations come from core's format table (office formats only: plain text, web pages and CSV keep
their own default apps). Fuses: no `ELECTRON_RUN_AS_NODE`, no `NODE_OPTIONS`, no `--inspect`, app code from the asar only.
macOS and Windows builds are signed only when electron-builder finds a certificate (`CSC_LINK` or the keychain); otherwise they are
unsigned and macOS shows the Gatekeeper warning. Building Windows on macOS does not edit the `.exe` resources (that needs Windows);
there is no app icon yet (Electron's default is used).

### 20.5 Performance probes

These probes are not part of the pass/fail suite; they print numbers, and `issue/desktop-performance.md` says how to read them.
Every `pnpm bench*` script below rebuilds the desktop app first, so the numbers always belong to the current sources; a number after the
script name is passed on to the probe:

```bash
pnpm bench                  # startup + calls + perf + engine in one go, one build
pnpm bench:startup [runs]   # cold launches: window, first paint, home screen; click to first pixels of Word, Slides, Sheet
pnpm bench:calls            # every viewer call with its wait and bytes, and the main thread's paint cost
pnpm bench:calls:retina     # the same at a device scale factor of 2 (19 MiB pages); waits 1.5 s before opening (CALLS_SETTLE_MS=0 for the first moments of the app)
pnpm bench:perf             # 177-page Word document and the 200,000-row sheet: first page, scrolling, jump to the end
pnpm bench:engine [runs]    # engine phases in plain Node: fonts, open, layout, render, thumbnail
pnpm bench:digest a.json    # SHA-256 of every fixture's pages, text runs and sheet windows: an optimisation must not change it
pnpm bench:images [runs]    # image micro-benchmarks on the sources: drawImage, reduceBox, JPEG and PNG decoding, a scanned PDF page
pnpm bench:photos           # bench:engine plus 12 MP photo documents: a Word report, a deck with a photo on its master, a scanned PDF (BENCH_REDUCED_JPEG=0 turns reduced-size decoding off, for an A/B run)
pnpm bench:soak [--hide=N]  # a long session in the built app: opens the photo documents, scrolls, closes, hides; memory per process and the app's own cache sizes
pnpm bench:show [runs]      # frames drawn during a one-second fade of the slide show at a retina scale (cold and warm)
pnpm bench:interact         # fast scroll (renders run or cancelled) and a zoom while search indexing runs; --app=<folder> measures another build
node apps/desktop/e2e/startup.mjs 5 --cold   # cold launches after `sudo -n purge` (only where that is allowed without a password)
```

Budgets (a warning in the build log, never a failure): the engine bundle `host.cjs` 2.2 MB and the renderer scripts 450 KB. The build prints
both sizes, so growth is seen when it happens.

The CPU profiles are run by hand (`NODE_OPTIONS="--cpu-prof --cpu-prof-dir=prof" npx vite-node apps/desktop/e2e/profile-open.mjs`;
`profile-sheet.mjs <file.xlsx>` for a big sheet) and read in the Chrome DevTools performance panel.

### 20.6 End-to-end suite

`apps/desktop/e2e/` has one spec file per area, run in file-name order, each with its own app instance (fresh settings folder):

| Spec | Covers |
|---|---|
| `01-shell` | home screen, drag and drop, formats, recents, window title, crash recovery, file changed on disk, full screen, application menu, settings across restarts, launch arguments, size limits |
| `02-word` | pages, thumbnails, go to, search, zoom and tiles, outline, links, copy, review markup, paper, layouts, properties |
| `03-sheet` | grid, selection, keys, tabs, sheet list, zoom, gridlines, search, links, notes, copy, frozen header, recalculation, charts, 200,000 rows |
| `04-slides` | thumbnails, navigation, notes, slide grid, search, zoom, links, slide show (keys, clicks, timing) |
| `05-dialogs` | password, size questions, font notice, shortcut list, properties, toasts, banner, failed open, progress |
| `06-layout` | every window size per format, resizing, colour, spacing, radius, size and type tokens in both themes, the first-launch theme, focus ring, reduced motion |
| `07-keyboard` | every shortcut per format, typing in fields, tooltips, accessible names and roles, tab order, popovers |
| `08-visual` | pixel baselines (light and dark) of screens, menus, dialogs, tablet and phone layouts |
| `09-performance` | time budgets and bounded memory for a long Word document |

Rules for writing a test: name it `[F-DESK-nn] …` with an id from the plan; wait for the state a user would see (a selector, a
page box value, pixels), never for a fixed time, except where the behaviour is a delay (tooltips, toasts); read pixels from the
canvas with `pixelAt` / `canvasColour`; keep the mouse parked (`visual` does) so no hover state leaks into a picture; stub the
OS-level effects (`shell.openExternal`, full screen) in the main process instead of performing them. After changing the app, run
`pnpm e2e` (or `node scripts/build.mjs` first): `node e2e/run.mjs` alone tests whatever was built last.

Visual baselines live in `apps/desktop/e2e/visual/baselines/<platform>/`. UI text depends on the system font, so each platform
has its own folder; a missing baseline fails the run until `--update-baselines` is used and the new images are reviewed by eye.

Test hooks (convention §15), read only in `main.ts` and only when started with `--e2e`:
`VIEWDOCS_DATA_DIR=<dir>` (settings folder) and `VIEWDOCS_E2E_PICK=<path;path>` (answers the open dialog).

---

## 21. Mobile app (`apps/mobile`, `packages/ui-native`)

Status: **Active.** Adds to §0 to §19; it may not relax them. Decisions: [ADR 0011](adr/0011-mobile-platform.md)
(platform, runtime, host), [ADR 0028](adr/0028-detox-mobile-e2e.md) (Detox). Plan: [`../plan/mobile-app-plan.md`](plan/mobile-app-plan.md).

Mobile is **bare React Native 0.88, new architecture, Hermes**. No Expo. The native projects (`ios/`, `android/`) are committed and
configured in Xcode and Gradle files.

### 21.1 Processes and folders

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `apps/mobile/src/engine` | the engine host (today the UI's JavaScript thread, behind a `Transport`) | `core`, `engine-ts`, `protocol`, `engine/host-io` | touch a native module, the file system, the clipboard or the network (it receives them as `HostIo`) |
| `apps/mobile/src/runtime` | UI runtime | `core`, `protocol`, `engine/host` (to start it) | decide anything about documents |
| `apps/mobile/src/adapters` | UI runtime | React Native, native modules, `core` types | hold viewer logic; log document content |
| `apps/mobile/src/e2e` | UI runtime, **E2E build only** | anything above | be reachable from a shipping bundle |
| `apps/mobile/src/App.tsx`, `index.js` | UI runtime | `ui-native`, `react`, `core`, adapters | import `engine-ts` |
| `packages/ui-native` | UI runtime | `core` (types and pure layers), `react`, `tokens`, `i18n`, RN libraries | import the engine, a transport, `ui-dom` or Node |

Boundaries are enforced by dependency-cruiser (`ui-native-allowed-deps`, `ui-dom-not-native`, `mobile-ui-not-engine`,
`mobile-no-desktop-ui`) and `pnpm check:mobile` (no Expo anywhere).

### 21.2 Rules

1. **View only.** No write, save, export, share-out or print path. Files come in (picker, "Open in", Android VIEW intents); nothing
   goes out except a confirmed external link and copied text. `saveDocuments` of the picker library is never imported.
2. **The UI never sees a path.** File ids in snapshots are per-session tokens (`engine/masked-viewer.ts`); the host resolves them.
   Picked files are copied into the cache first; the host reads that copy, read-only.
3. **No network in a shipping build.** The release manifests carry no `INTERNET` permission and no usage descriptions; Metro and Detox
   need the network only in debug. Nothing in a document is fetched.
4. **No document content, paths or passwords in logs.** Logging goes through core's `Log` to `adapters/native-log-sink.ts`, the one
   file allowed to call `console` (ADR 0011 §9).
5. **No Expo.** Every native dependency is a row of [`apps/mobile/DEPENDENCIES.md`](../apps/mobile/DEPENDENCIES.md): purpose, iOS Pod,
   Android Gradle, new-architecture support, 16 KB page-size support, licence. A React Native upgrade is an ADR.
6. **Heavy work is the host's.** The UI runtime never calls `engine-ts` or core services. It uses the viewer proxy
   (`createRemoteViewer`) through `@viewdocs/react` hooks. A call into the host is bounded; the supervisor proves it is alive.
7. **Pixels are 1:1.** A page is requested at its on-screen device pixels (`PixelRatio`) and drawn 1:1 (desktop F-DESK-180). The
   layout plan (`layoutPages` with `devicePixelRatio`) and the bitmap request use the same `planBitmap`.
8. **Touch targets are 44 pt**; icon buttons carry a label (it is the accessible name and the test label).
9. **Rendering rule §8 applies** to every `.tsx` here (ESLint). **Inline step comments §7.1 apply** to everything, including Detox specs.
10. **Test hooks exist only in the E2E build** (`VIEWDOCS_E2E=1`). `scripts/verify-no-e2e.mjs` bundles with and without the flag and fails
    if the release bundle contains a seam sentinel.

### 21.3 Build and run

```text
pnpm install
pnpm typecheck                      # builds packages/*/dist: Metro consumes the built packages
pnpm --filter @viewdocs/mobile ios  # development build in the simulator (Metro on :8081)
pnpm --filter @viewdocs/mobile start:e2e   # Metro for the E2E debug build (VIEWDOCS_E2E=1, cache reset)
```

- **Metro resolves workspace packages to their built `dist/`.** After changing a package under `packages/`, run `pnpm typecheck` (or
  `tsc -b`) before reloading the app, or the app runs the old code.
- Hoisted install (`node-linker=hoisted`): `metro.config.js` watches the repo root and resolves `.js` relative imports to `.ts`/`.tsx`.
- Native changes (a new native dependency): `cd apps/mobile/ios && pod install`, then rebuild. The iOS font and fixture resources are
  copied by the `Copy ViewDocs resources` run-script phase (`scripts/copy-resources.mjs`).
- Node for Xcode script phases comes from `ios/.xcode.env` and the machine-local `ios/.xcode.env.local`.

### 21.4 End-to-end suite

Run from `apps/mobile`. iOS simulator (iPhone 17 on iOS 26.5 by default; `DETOX_IOS_DEVICE`, `DETOX_IOS_OS` override):

```text
pnpm e2e:ios:debug         # build the E2E app (Debug, needs `pnpm start:e2e` running) and run every spec
pnpm e2e:ios               # the same against a Release build: the JS bundle is embedded, no Metro needed
pnpm e2e:ios:tablet        # iPad Air 11-inch (M4)
pnpm e2e:real:ios          # shipping build, no seam: e2e/real
```

Android emulator (the AVD is `Pixel_5_API_35`; `DETOX_AVD` overrides). Needs `ANDROID_HOME`, an emulator that is already booted
(give it 3 GB: `emulator -avd Pixel_5_API_35 -memory 3072`, the AVD's own 1.5 GB is too small for the large fixtures) and `pnpm start:e2e`
running. The debug build is the only Android configuration run so far:

```text
DETOX_ANDROID_ABIS=arm64-v8a pnpm e2e:android:debug    # arm64 only: the emulator on Apple silicon; halves the native build
```

What differs on Android (each is handled in the suite; do not undo it):

- **Resources are APK assets, not files.** `copyViewdocsResources` (`android/app/build.gradle`) runs `scripts/copy-resources.mjs` into the
  APK's assets; the host reads fonts and fixtures through `src/adapters/bundle-assets.ts` (`MainBundlePath` does not exist on Android).
- **A dialog is a separate window.** Detox searches only the top window, so with a dialog up it cannot see `e2e-result`. The overlay also
  writes each answer to `cache/e2e-result.txt` and the driver reads it with `adb run-as` (debug builds only).
- **`toExist` fails on an ambiguous matcher** ("matches 4 views"): use `existsId` / `byIdAt`, which take the first match.
- **Detox has no pinch gesture on Android**, so `[F-MOB-29]` runs on iOS only and is reported as skipped on Android.
- **Idle limits are long in debug** (`DetoxTest.java`): the engine runs on the UI JS thread and opening the 200,000-row fixture holds it for
  about 90 s on the emulator.

| Spec | Covers | Ids |
|---|---|---|
| `01-home` | home, picker, recents, relaunch | F-MOB-20…23 |
| `02-word` | first page, scrolling, go-to, thumbnails, outline, pinch, More sheet, properties, links | F-MOB-24…32 |
| `03-sheet` | grid, selection, go-to, formula bar, tabs, far rows, CSV, gridlines | F-MOB-33…40 |
| `04-slides` | pager, grid, notes, slide show | F-MOB-41…45 |
| `05-other-kinds` | PDF, vector, design, text formats, renamed files | F-MOB-46…50 |
| `06-dialogs` | password, large file, hard limit, failed opens, warnings | F-MOB-51…56 |
| `07-search` | find bar, no results, cell hits | F-MOB-57…59 |
| `08-layout` | rotation keeps the place, theme, top bar below the status bar | F-MOB-60…62 |
| `09-lifecycle` | background and return, memory warning, engine crash, give-up and Restart, liveness probe | F-MOB-64…68 |
| `real/00-boot` | the shipping build with no seam: cold starts, background | F-MOB-80, 81 |

Test-writing rules:

- Names are `[F-MOB-nn] behaviour sentence`; `pnpm check:trace` reads them.
- Open documents with `openFixture(name)` (desktop's fixtures); a dialog the open raises is answered through `pickFixture` + the
  "Open file" button (the app awaits the open; the `open` command would wait for the dialog).
- Containers (`screen-*`) are asserted with `toExist`; leaves with `toBeVisible`. **Skia canvases are neither visible nor readable to Detox:**
  use `seeDrawnPage()`, which also checks that a bitmap reached the UI cache.
- New interactive elements get a unique `testID` (`<area>-<thing>`, kebab-case) and an accessibility label.
- The seam's commands (`reset`, `open`, `pick`, `limits`, `crash`, `probe`, `memwarn`, `read`) are in `src/e2e/commands.ts`.

### 21.5 Manual release checklist (not automatable, MOB-36)

Detox cannot drive these: the **system document picker** (Files, iCloud, Drive), **"Open in"** from Files and from another app, a
**physical iPhone and iPad**, and **low-memory devices**. Before a release: pick each kind from Files; open from Mail and Files;
check the picker's cancel; run the app on the oldest supported iPhone and a 3 GB Android phone and open the large fixtures.

### 21.6 Packaging (MOB-38, partly done)

What the repository holds is in `apps/mobile/store/README.md` (status, permission audit, owner-only steps) with a kit per store.

Done:

- **App icon and launch screen** on both platforms, from the project's own artwork (no third-party asset). iOS: `scripts/gen-ios-assets.mjs`
  writes the 1024 px opaque icon and the launch logo; Android: adaptive icon plus the Android 12+ splash (`values-v31`).
- **Release manifests without network or storage permission.** `INTERNET` and the localhost cleartext rule are in `src/debug` only; the Android
  build type `e2eRelease` (release code, debug key) reads that folder so Detox can drive a release-style build. It is never uploaded.
  iOS: no usage description in `Info.plist`.
- **Signing from files outside the repo.** Android: the upload key comes from `~/.gradle/gradle.properties`; the release build never uses the
  debug key unless `-PviewdocsDebugSigning=true` is passed (local checks only), and `bundleRelease` stops without a key. iOS: automatic
  signing with the team chosen in Xcode.
- **Hermes bytecode** in release (`hermesCommand` points at the `hermes-compiler` package: the React Native default path does not exist in
  this monorepo).
- **R8 (minify, obfuscate, shrink resources)** in release (`enableProguardInReleaseBuilds = true`). Google Play flags an app whose DEX code is
  under 25% obfuscated. 79% of the classes are renamed now (3078 of 3870 in the mapping file). `app/proguard-rules.pro` keeps only the Java side of
  JNI bindings that the libraries do not keep themselves (Skia, Reanimated, Worklets, screens' `NativeProxy`); a missing rule does not fail the
  build, the app crashes at the first call from native code, so after adding a native library run `pnpm e2e:real:android` and the Android
  release E2E (`e2eRelease` is `initWith release`, so it is minified too; it also reads `app/proguard-e2e-rules.pro`, the classes Detox
  reflects into by name, which the shipping bundle never reads). The obfuscation map is inside the `.aab`
  (`BUNDLE-METADATA/com.android.tools.build.obfuscation/proguard.map`) and Play Console picks it up from there.
- **Edge-to-edge deprecations (Android 15)**: the app's own code, theme and manifest use none of the deprecated window APIs. R8 removed the
  copies in Material Components and `androidx.activity` (unreferenced code is dropped). What is left sits in libraries and cannot be removed
  from this repo: React Native `WindowUtilKt` (`setStatusBarColor`, `setNavigationBarColor`, `layoutInDisplayCutoutMode`, needed to make the
  bars transparent on Android 7 to 14) and react-native-screens `FormSheetDialog`. React Native 0.88.1 and screens 4.30.1 were the latest
  releases on 2026-11-17 and still contain them. Do not strip the calls with `-assumenosideeffects`: on Android 7 to 14 the status bar would
  turn opaque.
- **Versions**: `pnpm --filter @viewdocs/mobile version:set <name> [build]` writes Android, iOS and `src/app-version.ts` (the version the
  settings sheet shows) together; `version:check` (part of `pnpm check:mobile`) fails when they differ.
- **Privacy manifest** (`PrivacyInfo.xcprivacy`) and the Android **16 KB** check (`scripts/check-16kb.mjs <file.apk|file.aab>`).
- **Store texts**: `scripts/check-store-text.mjs` (part of `pnpm check:mobile`) enforces the store limits and fails on a listing that
  promises "Open with" or another feature the app does not have.

Not done: iOS screenshots, a physical-device run, the first upload to the Play internal track and TestFlight. Open in / "Open with" (MOB-30, MOB-31) is a missing feature, not packaging, and no listing mentions it.

Building the Release configuration of the iOS app on a Mac with a Finder window open on `ios/Pods` can stop on `ENOTEMPTY`; see
`apps/mobile/store/ios/README.md`, "Building the Release configuration here".

---

## 22. VS Code extension (`apps/vscode`)

Status: **Active.** Adds to §0 to §19; it may not relax them. Decision: [ADR 0029](adr/0029-vscode-extension.md).
Plan: [`../plan/vscode-extension-plan.md`](plan/vscode-extension-plan.md). Release checks: [`../review/vscode-checklist.md`](review/vscode-checklist.md).

The extension is **Doc View** (extension id `DocView`, publisher `DocViewer`, full id `DocViewer.DocView`; commands, settings, view types and context keys keep the prefix `docViewer` from the first name, because renaming them would silently break saved settings and keybindings).
It shows Word, Excel, PowerPoint, PDF, VectorCraft and design files in an editor tab. **It never writes a document file.**

### 22.1 Processes and folders

Three places run code, and a folder belongs to exactly one of them:

| Folder | Runs in | May import | Must not |
|---|---|---|---|
| `src/extension.ts`, `src/host/**` | the extension host (Node, the thread every extension shares) | `vscode`, `core`, `protocol` (types), `src/shared` | parse a document or import `engine-ts` / `node`; decode a protocol frame; import `react` or `ui-dom` |
| `src/engine/**` | the engine worker (`worker_threads`, one per window) | `core`, `engine-ts`, `node`, `protocol`, `src/shared` | import `vscode`, `ui-dom`, `react`, the host or the webview; open a socket or a child process |
| `src/webview/**` | the webview (a sandboxed iframe, Chromium) | `ui-dom`, `react`, `core` (types and pure layers), `protocol`, `tokens`, `i18n`, `src/shared` | import Node built-ins, `vscode`, the host or the engine; know a path or URI |
| `src/shared/**` | any of the three | `core` types, `protocol` types | import Node built-ins, `vscode` or `react`; hold behaviour that belongs to one side |

Boundaries are enforced by dependency-cruiser (`vscode-api-only-in-host`, `vscode-host-never-parses`, `vscode-webview-no-node`,
`vscode-webview-no-node-builtins`, `vscode-shared-is-plain`, `vscode-shared-no-node-builtins`, `vscode-engine-no-ui`,
plus the repo's `apps-are-independent`). `pnpm check:boundaries` fails the build when one is crossed.

### 22.2 Rules

1. **View only.** No write, save, export, rename or delete path to a document, anywhere. The host reads with `workspace.fs.readFile` and
   `stat`; nothing else on `workspace.fs` is called. The editor is a `CustomReadonlyEditorProvider`, so VS Code offers no save and no dirty state.
2. **Hostile bytes never run on the extension host thread.** The host passes bytes to the worker; only the worker parses (convention §0.4).
   A hang costs the worker (the watchdog terminates it), not the other extensions. The worker has a heap cap (`docViewer.engine.memoryLimitMb`).
3. **The webview never sees a path or URI.** File ids that cross are per-session tokens (`src/engine/masked-viewer.ts`); the host keeps the
   token table per session and resolves a token only for the session it was issued to.
4. **One channel, only protocol frames.** The host relays frames between the webview and the worker's `MessagePort` without decoding them
   (`relay.ts`); control messages (`ready`, `theme`, `command`, …) are a separate, closed set (`src/shared/messages.ts`). A foreign
   message is ignored, never forwarded. The worker's `serveViewer` validates every request with zod, as on desktop.
5. **No network, no fetching.** The extension contacts nothing and sends no telemetry. The webview's CSP is
   `default-src 'none'; script-src 'nonce-…'; style-src ${cspSource}; img-src ${cspSource} data: blob:; media-src blob:; font-src ${cspSource};
   connect-src 'none'; base-uri 'none'; form-action 'none'`. A link in a document goes through core's policy and the user's confirmation,
   then `env.openExternal`.
6. **No document content, path, file name or password in logs.** Logs go through core's `Log` (redacting) to the "Doc View" output
   channel; nothing in `src` calls `console` (ESLint `no-console`).
7. **Limits are core's.** `limitsFor("desktop")` and the large-file, password and warning dialogs come from core and ui-dom unchanged.
   The host checks the hard limit **before** it reads the whole file.
8. **Commands are the API.** Every action reachable from a menu, a keybinding or the palette is a `docViewer.*` command routed to the active
   editor's webview, so it behaves the same everywhere. Menus use `when` clauses on `activeCustomEditorId =~ /^docViewer\./` and the context
   keys `docViewer.active`, `docViewer.kind`, `docViewer.engineStopped`.
9. **Keys act exactly once.** A key VS Code forwards from the webview is claimed in the capture phase by the viewer, so VS Code's binding
   does not also act. The shortcuts the host owns (open, close tab, next and previous tab, search all) are listed in `package.json`
   `contributes.keybindings` and are tested by `test/e2e/specs/09-keys.spec.mjs`.
10. **Settings:** view preferences stay in core's `SettingsService` (`context.globalStorageUri`). `contributes.configuration` holds shell
    behaviour only (`docViewer.theme`, `docViewer.engine.*`). Nothing is stored in two places.
11. **JSON loses `undefined`.** A webview message is serialised as JSON: an `undefined` in an array arrives as `null`. ViewDocs has no `null`
    (§7), so `restoreUndefinedArguments` (`src/shared/post-message-transport.ts`) turns it back at the worker's edge. Any new message
    field must survive JSON (no `NaN`, `Infinity`, `Map`, class instance).
12. **House rules unchanged:** no `null`, no `any`, no `console.*`, no TS `enum`, named exports, `.js` relative imports, JSDoc on exports,
    inline step comments (§7.1, `pnpm check:comments`, which also reads `.mjs` here), no inline conditions in JSX (§8).
13. **Ported code carries its source.** A desktop helper the extension needs is copied, never imported (`apps-are-independent`), with the
    header `// Ported from apps/desktop/src/<path> @ <commit>; keep behaviour in step.` and tests of its own.
14. **Shared packages change only additively** and only for a card marked SHARED in the plan (the embedded shell of `ui-dom`, the
    cross-tab merge in `core/features/search`). Desktop and mobile behaviour, tests and baselines stay as they were.
15. **Test hooks are inert unless `DOCVIEWER_E2E=1`.** The control channel, the test API returned from `activate`, the engine break
    switches and the limit overrides exist only in a run started for tests; the packaged extension never sets the variable.

### 22.3 Build, run, test

```text
pnpm install
pnpm vscode:build                 # tsc -b of the packages, then the host, worker and webview bundles and the font pack (apps/vscode/dist)
pnpm vscode:watch                 # rebuild on change; then F5 in apps/vscode ("Run Doc View") opens the fixture workspace
pnpm test                         # unit and webview tests (root vitest; `vscode` is aliased to test/support/vscode-fake.ts)
pnpm vscode:test:integration      # the real VS Code (the installed one, or downloaded once), extension loaded from source
pnpm vscode:e2e                   # Playwright (_electron) over the real VS Code; --spec=<n>, --grep=<text>, --update-baselines
pnpm vscode:perf                  # scripts/perf.mjs: activation, worker boot, first page, scroll, sheet, memory after hiding
pnpm vscode:package               # apps/vscode/DocView-<version>.vsix (production build, installs into a clean profile)
code --install-extension apps/vscode/DocView-<version>.vsix
```

- **Build before you test.** The integration and E2E suites run the built `dist/`; a stale `dist/` tests the old code. `pnpm vscode:e2e` and
  `pnpm vscode:test:integration` build first unless given `--no-build`.
- **Package build artefacts** (`dist/`, the VSIX) are git-ignored. A VSIX under 20 MB ships only `dist/**`, `media/`, the manifest, the
  README, the CHANGELOG and the LICENSE (`.vscodeignore`); `package.mjs` checks the list and the size.
- **The font pack ships brotli-compressed** (the fonts are 80 % of the VSIX). `scripts/pack-fonts.mjs` writes `dist/fonts/files/<name>.ttf.br` next to the
  unchanged manifest (3.7 MB where the zip's deflate needs 4.5 MB; `dist` is 6 MB instead of 12 MB on disk); a compressed font is cached by content in
  `.tsbuild/fonts-br`, so only the first build pays for the slow quality (about 20 s). The worker's `src/engine/font-pack.ts` decodes the files in parallel
  and uses a font only if its decoded SHA-256 equals the manifest's, as `readFontPack` does for plain files; decoding adds about 20 ms to an engine start.
  **No font is subset or re-encoded:** Carlito and Liberation are under the OFL with a Reserved Font Name, so a modified font could not keep its name, and
  the pack's hashes (convention §11.7) stay those of the original files. The Node bundles stay as they are: identifier minification saves 44 KB deflated and
  needs `keepNames`, which slowed desktop opening by up to 20 % (desktop-performance §8, S-4). `build.mjs` warns when the pack passes 4 MB.
- **VS Code found:** `DOCVIEWER_VSCODE_PATH` (the executable) wins, then a VS Code installed in the usual place, then a download to `.vscode-test/`.
- `apps/vscode/.vscode/launch.json` has "Run Doc View" (the fixture workspace with only this extension) and "Run Doc View (empty window)".

### 22.4 Test layers

| Layer | Where | Runs in | Covers |
|---|---|---|---|
| Unit | `test/unit` | vitest (node), `vscode` faked | supervisor, restart policy, watchdog, memory policy, relay, gateway, sessions, transport, messages, manifest equals core's formats, nls keys |
| Webview | `test/webview` | vitest (jsdom) | host bridge, theme bridge, view state, the embedded shell around the real `ui-dom` |
| Integration | `test/integration` | the real VS Code extension host (`@vscode/test-cli`) | activation under 100 ms, editors open, context keys, commands, config, the worker lifecycle |
| End to end | `test/e2e/specs` | the real VS Code window driven by Playwright | every kind on screen, dialogs, keys, themes, lifecycle, hostile corpus, remote-style file systems, the installed VSIX, visual baselines |

Test-writing rules:

- Test names are `[F-VSC-nn] behaviour sentence`; `pnpm check:trace` reads them against the plan's §11.2.
- The E2E harness (`test/e2e/lib/harness.mjs`) writes its own profile (`user-data-dir`, `extensions-dir`) in a short temp folder (a socket path may
  not exceed about 100 characters on macOS). It talks to the extension through `DOCVIEWER_E2E_CONTROL=<dir>` (`in.json`, `out.json`):
  `state`, `break` (exit, hang, oom), `openWith`, `explorerOpen`, `command`.
- A webview ignores Playwright's `click()` (its pointer overlay needs the move first): use the harness `click` / `clickId`.
- Other hooks: `DOCVIEWER_E2E_LIMITS` (open limits as JSON), `DOCVIEWER_E2E_ENGINE_CRASH=boot`, `DOCVIEWER_E2E_RELEASE_MS` (memory release
  delay), `DOCVIEWER_MEMFS_ROOT` (the virtual file system test extension).
- **Visual baselines** are per platform in `test/e2e/visual/<platform>/` (UI text depends on the system font). Dark, Light and High Contrast
  for each kind, plus the password dialog and a failed open. `--update-baselines` rewrites them: **look at the images before committing**, and
  never refresh a baseline to make a failing run pass without knowing why it moved.

### 22.5 What a person must check (not automatable)

Restricted Mode (a development host and a command-line folder are trusted, so it cannot be forced), screen readers (VoiceOver, NVDA), the
Windows and Linux runs, a Dev Container / SSH / WSL window, and publishing to the Marketplace and Open VSX are in
[`../review/vscode-checklist.md`](review/vscode-checklist.md). Ticking a row means a person did it on that system.
