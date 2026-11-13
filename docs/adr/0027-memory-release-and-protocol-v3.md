# ADR 0027: Memory release, ordered requests and `PROTOCOL_VERSION` 3

- **Status:** Accepted (2026-11-13)
- **Deciders:** project (performance round 3, plan §7, items N-7, N-10b, O-6, N-13; decisions D-6 to D-8)
- **Supersedes:** nothing. Extends `ViewerApi` and the protocol (convention §14, §17); builds on ADR 0020 (process model) and
  ADR 0025 (search, `PROTOCOL_VERSION` 2).

## Context

The soak runs of round 3 showed memory that grew with use and was never given back: decoded pictures lived as long as their
document, the host's bitmap cache held 256 MiB on desktop, the UI kept every bitmap it had made, and a window that stayed hidden
for hours held all of it. Separately, cancelling a request that had not started yet was not possible (the server started every
request at once), and search indexing took the engine's thread from the page being read.

## Decision

1. **`ViewerApi.releaseMemory(level)`**, `level` is `"background"` or `"suspend"`. `background` (window hidden or minimised for
   30 s, or the system idle for 5 min) drops the host's bitmap cache, the engine's decoded pictures and the media bytes its open packages kept; `suspend` (system
   sleep, screen lock) also drops the sheet cell bands. Open documents and the search index are kept. Nothing visible changes:
   what is needed again is made again. The UI keeps the pages on screen (pinned) and drops the rest of its bitmaps.
2. **The protocol gains the method `releaseMemory`** (one argument, validated against the two fixed words: anything else is a
   validation error that never reaches core). `PROTOCOL_VERSION` 2 → 3.
3. **The server queues requests and starts one per turn of the event loop**, in arrival order, so a `cancel` frame that arrives
   while a long request runs is read before the next one starts. A cancel applied to a request that has not started removes it,
   and that request still gets exactly one answer (`cancelled`). `MAX_IN_FLIGHT` bounds waiting and running requests together.
4. **`serveViewer` takes `ServeOptions`**: `onLoad(n)` reports the number of foreground requests (search and indexing calls do
   not count) and `defer` replaces the turn scheduler in tests. The desktop host uses `onLoad` so that search indexing waits,
   in slices of at most 8 ms and at most 250 ms in all, while a page is being asked for.
5. **Budgets**: desktop host bitmap cache 64 MiB (web 32, mobile 16); decoded pictures and their reduced copies 256 MiB
   (`OpenLimits.maxDecodedImageBytes`; web 128, mobile 64), one byte-budgeted cache for all open documents, released per
   document on close.
6. **Snapshots carry `lateWarnings`**: warnings that were not known when the open dialog listed them (a Word document learns it
   truncated its pages only once it is laid out) reach the user once, in a notification.

## Consequences

- A host that talks to an older engine (or the reverse) is refused by the version check; both ship together on desktop.
- Releasing costs the next scroll a render and a decode (measured by E2E `16-memory`); coming back to a window costs nothing.
- Requests are no longer concurrent inside the engine: a render that runs to the end is not interrupted, only its successors
  are reordered or dropped. This matches the single-threaded engine (ADR 0026 records why it stays that way).

## Compliance

- Tests `[F-PERF-14]`, `[F-PROTO-09]`, `[F-PERF-17]`, `[F-PERF-18]`, `[F-VIEWER-16]`; E2E `[F-DESK-192]`.
- `docs/architect.md` §14.1 lists this ADR.
