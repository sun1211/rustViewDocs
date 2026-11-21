# VS Code: resource use of Doc View over a long run

Status: measured (2026-11-21); no code change needed, one owner decision open (§4). Scope: `apps/vscode`.
Machine: Apple M1, 16 GB, macOS 27.2, VS Code (stable, `/Applications`), the extension from source, `--disable-gpu`
(the E2E harness's defaults).

## 1. What can go wrong, and what to do

The engine worker is a thread of VS Code's extension host, which every extension of the window shares. What it leaves
behind, the whole window keeps.

- **The worker gives its memory back when it stops.** Five minutes after the last editor closes it stops
  (`engine.idleStopSeconds`):
  - **JS heap:** the extension host's heap is unchanged by all the work, 41 MB at start and 42 MB after 18 documents
    (read through the inspector after a forced GC). The extension's host code keeps nothing.
  - **Footprint:** it comes back to 96 MB after a short session (87 at start), but only to 148 MB after the 1-hour soak
    (91 at start). That +57 MB is memory the shared process's allocator kept after the worker freed it, not anything
    the extension holds. Only running the engine outside the extension host would avoid it (§4).
- **The memory policy works:**
  - **Sizes:** decoded pictures and bitmaps follow the documents.
  - **Growth:** none over 30 minutes of opening, scrolling and closing the six heaviest fixtures, or over 10 minutes of
    the same back to back.
  - **Speed:** the first page after the run takes what it took before (1.0–1.6 s for the 12 MP photo report, with a
    cold worker start included where it was stopped).
- **VS Code keeps one webview renderer after every Doc View editor is closed** and reuses it for the next one: the same
  pid served the next document. It holds 115–290 MB of high-water from the documents it drew. This is VS Code's (and
  Chromium's) process management: no Doc View web contents or frame is alive, and the extension cannot end that process.
- **VS Code's own main process grows by 30–40 MB** over the session, the same as with its built-in image preview of the
  same 12 MP pictures. That growth is not the extension's.
- **Peak while reading:** one 6-photo Word file takes the extension host to about 610 MB while it is open (decoding 12 MP
  pictures). It is bounded by the picture budget and given back as above, but it is the shared process's peak: worth
  knowing for users with many extensions.
- **Idle is quiet:** 0.44 % CPU for the whole window, 0.16 % of it in the extension host.

## 2. How it was measured

`apps/vscode/scripts/long-soak.mjs` (`node apps/vscode/scripts/long-soak.mjs`, after `node apps/vscode/scripts/build.mjs`;
`SMOKE=1` for ~8 minutes) drives the real VS Code through the E2E harness, at the default settings:

- **idle:** 20 minutes, the extension active and nothing open.
- **wake:** the window loses focus for 70 s, longer than the policy's minute, then regains it; the photo report opened
  cold (the worker starts) and warm.
- **running:** 30 minutes, one round every 20 s. The next of six fixtures is opened: a Word report with six 12 MP JPEG
  pictures, a 12-page scanned PDF, a 70-slide photo deck, a Word report with two 12 MP PNG pictures, the 177-page report
  and the 200,000-row sheet. It is scrolled through, then closed. Every 6th round the document first stays behind
  another tab for 40 s, past the policy's hidden release.
- **load:** 10 minutes of the same, back to back.
- **recover:** every editor closed, 20 minutes (the worker's own idle stop happens in it), then the photo report again.

Every 15 s the soak reads the window's process tree (CPU) and the process kinds from `getAppMetrics`. Every 4th sample
it also reads the macOS footprint of each process (renderers one by one) and the extension's state: whether the worker
runs, and how often it started.

Follow-up probes, kept out of the repository:

- 30 Doc View documents against 32 opens of VS Code's image preview on the same pictures;
- the extension host's JS heap through `--inspect-extensions`;
- the renderer pids around a re-open.

Not measured: Windows and Linux, a remote window, a retina display, and other extensions sharing the host.

## 3. Results

Footprint in MB. Recovery is read after 19 minutes with nothing open and the worker stopped.

| Phase | Total | Extension host | Renderers | VS Code main | Worker |
|---|---:|---:|---:|---:|---|
| Idle (20 min) | 513 | 91 | 232 (the workbench) | 79 | idle |
| Running (30 min; host peak 669) | 1,068 | 394 | 445 (2 processes) | – | running |
| Load (10 min; total peak 1,790) | 1,760 | 610 | 784 (2 processes) | – | running |
| **Recover (20 min, nothing open)** | **989** | **148** | **526** (workbench 234 + kept webview process 292) | **193** | idle (stopped after 5 min) |

| CPU, mean | Idle | Running | Load | Recover |
|---|---:|---:|---:|---:|
| Whole window | 0.44 % | 20 % | 105 % | 1.1 % (the last open included) |
| Extension host | 0.16 % | 9.1 % | 46 % | 0.6 % |

Follow-up probes:

| State | Extension host: JS heap / footprint | Webview renderer kept | VS Code main |
|---|---|---|---|
| Empty window, 1 minute old | 41 / 87 MB | – | 75 |
| 18 documents opened and closed, worker running | 42 / 360 MB | 195 MB | 82 |
| The same, worker stopped | 42 / 96 MB | 160 MB | 83 |
| 30 Doc View documents, worker stopped | – / 156 MB | 236 MB | 107 |
| 32 image previews (VS Code's own), same pictures | – / 99 MB | none (they ran in the workbench renderer, 779 → 290 MB) | 116 (from 77) |
| A Doc View document opened again | – | the same pid: 115 → 300 → 123 MB after closing | – |

Open to the first page (median): photo report 1.0 s (running) and 1.08 s (load); 70-slide deck 1.03 s; sheet 0.97 s.

## 4. Open: the engine outside the extension host (owner decision)

What remains in the extension host after the worker stops (up to +57 MB after an hour) is memory the shared process's
allocator kept, as is the 610 MB peak while a photo document is decoded. The only way to give both back to every other
extension of the window is to run the engine in a child process (`child_process.fork` or a utility process) instead of
a `Worker`, so that stopping it ends the process. That reverses plan D2, which chose a worker for its `resourceLimits`
heap cap and for `terminate()` on a hang. It also changes how bytes reach the engine: a copy through IPC instead of a
transfer. It was not done.

## 5. Re-running

```
node apps/vscode/scripts/build.mjs
node apps/vscode/scripts/long-soak.mjs [--label=x]   # SMOKE=1: ~8 minutes
```

The report goes to `apps/vscode/perf-results/soak/<run>/report.md` (git-ignored). The run takes the keyboard focus of a
real VS Code window for about 85 minutes; run nothing memory-heavy beside it.
