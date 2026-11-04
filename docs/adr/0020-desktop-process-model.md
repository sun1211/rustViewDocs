# ADR 0020: Desktop process model, UI packages and their dependencies

- **Status:** Accepted (2026-11-04)
- **Deciders:** project (implementation of Phase 3 of the roadmap)
- **Supersedes:** the diagram in architect §6.1 (services in the main process); nothing else

## Context

Phase 3 builds the desktop app. Architect §6.1 drew the core services in Electron's main process and the engine in a
utility process. That cannot work as drawn: the engine handles are objects with **synchronous** methods
(`pageSize`, `hitTest`, `textRuns`, `outline`, `selectionRects`…) and every core service takes a handle as an argument.
A handle cannot be proxied across a process boundary without turning those methods asynchronous (an
`engineApiVersion` change that would ripple through the engine, the fake and every contract test) or caching so much
that the proxy becomes a second engine.

## Decision

1. **Core services and the engine run together in the engine utility process.** Main keeps only what needs Electron:
   windows, the menu, native dialogs, the clipboard, the OS browser, file associations and launch arguments. The
   engine process talks to main for those through a small message set (`apps/desktop/src/shared/messages.ts`).
2. **The renderer talks to the services through `@viewdocs/protocol`** over a `MessagePort` that main wires between the
   renderer and the engine process. Frames are structured-cloned (bitmaps stay typed arrays). The UI process is
   untrusted: every request is validated with zod against the method table before core sees it, in-flight requests are
   bounded, and malformed frames get no answer.
3. **A new facade in core**, `ViewerApi` / `ViewerService` (`core/services`), is the only thing a UI calls. It is addressed
   by document id and returns plain data, so it can be called in process or over the protocol with the same code. The
   protocol contains no logic: its method table is checked at compile time against `ViewerApi`.
4. **The renderer never sees a file path.** The engine process swaps real file ids (paths) for per-session random tokens
   on the way out and back on the way in (`engine/masked-viewer.ts`); launch and drop paths are validated in main.
5. **Engine crash recovery:** main restarts the utility process and reloads the window; documents held by the dead
   process are gone, the app and other windows stay up.
6. **New packages** `@viewdocs/protocol`, `@viewdocs/react`, `@viewdocs/ui-dom` (convention §3 reserved them) and the app
   `apps/desktop` (Phase 3), with boundary rules in `.dependency-cruiser.cjs`.
7. **Contract changes (small, backward compatible):**
   - `settings.json` view preferences gain `showSidebar` and `showStatusBar`; readers default them, so older files
     still decode (regression test `[F-VIEWER-10]`). No `version` bump.
   - `FileSource` gains an optional `describe(id)` so a recent file's size is known before it is read (`[F-VIEWER-12]`).
   - `PlatformCapabilities` is unchanged; the desktop declaration lives in `apps/desktop/src/engine/platform.ts`.

## New dependencies (convention §17: a new shared-package dependency needs an ADR)

| Dependency | Where | Why | Licence |
|---|---|---|---|
| `react`, `react-dom` 19 | `react`, `ui-dom`, `apps/desktop` | UI (architect §4.1) | MIT |
| `zod` 4 | `protocol` | validate every request from the UI process | MIT |
| `zustand` 5 | `react` | the renderer-side store over snapshots (already a core dependency) | MIT |
| `electron` 45 | `apps/desktop` | the desktop shell (architect §1) | MIT |
| `vite`, `@vitejs/plugin-react`, `esbuild` | `apps/desktop` (build only) | bundle the renderer and the Node-side files | MIT |
| `playwright-core` | `apps/desktop` (tests only) | drive the built Electron app (convention §15) | Apache-2.0 |
| `pixelmatch`, `pngjs` | `apps/desktop` (tests only) | compare screenshots with stored pixel baselines (convention §15 "Visual") | ISC, MIT |
| `jsdom` | workspace root (tests only) | component and integration tests | MIT |

`core` and `engine-ts` gain no dependency. Fonts for the UI are not bundled: the design system uses Inter when installed and
the system font otherwise.

## Consequences

- One process boundary to reason about (renderer ↔ engine process), with the protocol as its only language.
- Main stays small and never touches document bytes.
- The in-process pair used in tests exercises the same protocol code as the real app.
- Web (Phase 5) can reuse `ui-dom`, `react` and `protocol` unchanged, with a Worker in place of the utility process.
- A hung or crashing document costs the engine process, not the UI; the price is that all documents share that process
  (architect §6.1 already allowed a second process later).
