# Desktop: resource use at start, idle, wake, load and over a long run

Status: measured (2026-11-21); no code change needed, one owner decision open (§4). Scope: `apps/desktop`.
Machine: Apple M1, 16 GB, macOS 27.2, Electron 45, built app, display scale 1.

## 1. What can go wrong, and what to do

- **Nothing grows over a long run.** Over 30 minutes of opening, scrolling and closing the six heaviest fixtures, and 10
  minutes of the same back to back, nothing accumulates:
  - every document closed gives its memory back;
  - threads and open files return to their level;
  - the open time of a document after the run is what it was before it.
- **The engine process gives back everything once the documents are closed**: 45 MB after the run, 39 MB at start. This
  happens within 90 s of the last close, by itself. It needs no power event and no idle check, and it also happens while
  the user is active in other apps (measured with the system idle time held at 0). The decoded pictures (up to 250 MB
  with six photo documents open) drop to 0 within 3 minutes even while the documents stay open.
- **What stays: about 140 MB in the window's renderer and the GPU process** once every document is closed (renderer
  27 → 87 MB, GPU 23 → 93 MB). It is native high-water of those processes: reloading the page frees nothing, and only a new
  window gives it back (§4). Making that automatic is an owner decision, because a window replaced while hidden or
  minimized has edges a user can see.
- **Idle is quiet:** 0.07 % CPU on the home screen. The 60-second idle check in main is the only timer, and it is unref'd.
  The 10 s after a simulated resume and unlock use 0.1–0.9 % CPU.

## 2. How it was measured

`apps/desktop/e2e/long-soak.mjs` (`pnpm bench:build && node apps/desktop/e2e/long-soak.mjs`; `SMOKE=1` for ~6 minutes)
drives the built app:

- **start:** 5 cold starts to the home screen.
- **idle:** 30 minutes on the home screen.
- **wake:** 3 simulated suspend/resume and lock/unlock cycles; the photo report opened cold and warm.
- **running:** 30 minutes, one round every 20 s. The next of six fixtures is opened: a Word report with six 12 MP JPEG
  pictures, a 12-page scanned PDF, a 70-slide photo deck, a Word report with two 12 MP PNG pictures, the 177-page report
  and the 200,000-row sheet. A third of it and its thumbnails are scrolled through, and at most two stay open.
- **load:** 10 minutes of the same, back to back, every document and its thumbnails scrolled through, up to four open.
- **recover:** every document closed, 20 minutes on the home screen, a snapshot of what is still held, then the photo
  report opened again.

A sampler reads, every 15 s: the process tree from `ps` (CPU), the process types from `getAppMetrics`, and the app's own
cache statistics through the e2e hook. Every 4th sample it also reads the macOS footprint per process, threads and open
files.

Short probes, kept out of the repository, answered the follow-up questions:

- after closing everything, with and without a power event, and with the system idle time held at 0;
- with documents open and the user active elsewhere;
- a page reload against a new window.

Not measured: Windows and Linux, a retina display (`--force-device-scale-factor=2` doubles the bitmaps), and a real sleep
of the machine; the power events are simulated.

## 3. Results

Footprint per process (MB) at the end of each phase. Recovery is the snapshot after 20 minutes, read before the last open.

| Phase | Total | Engine | Renderer | GPU | Main |
|---|---:|---:|---:|---:|---:|
| Idle (30 min) | 131 | 39 | 27 | 23 | 42 |
| Running (30 min, at most two documents open) | 346 | 98 | 113 | 93 | 42 |
| Load (10 min, up to four open; peak 1,143) | 964 | 574 | 147 | 200 | 43 |
| **Recover (20 min, nothing open)** | **268** | **45** | **87** | **93** | **43** |

The engine's own counters at the end of recovery are all at their resting level: pictures 0, host bitmaps 0, UI bitmaps
0, heap 12 MB and RSS 55 MB.

| CPU, mean | Idle | Running | Load | Recover |
|---|---:|---:|---:|---:|
| All processes | 0.07 % | 16.6 % | 71 % | 1.4 % (the last open included) |

Open to the first page (median):

| Document | Running | Load | After the whole run |
|---|---:|---:|---:|
| Word report with six 12 MP photos | 0.95 s | 1.23 s | 1.32 s |
| 70-slide photo deck | 0.82 s | 0.81 s | – |
| 200,000-row sheet | 0.75 s | 1.63 s | – |

The first two rows are slower under load because four documents are open. Before the run, the photo report opened in
1.04 s cold and 0.92 s warm.

Start: 0.42 s to the home screen, 1.0 s of CPU and 156 MB footprint 15 s after the spawn.

Follow-up probes (six documents opened and scrolled, then closed; footprint in MB):

| State | Engine | Renderer | GPU |
|---|---:|---:|---:|
| Home screen, just started | 58 | 32 | 25 |
| Six documents open | 682 | 285 | 88 |
| All closed, 90 s later, system never idle, no power event | 45 | 71 | 43 |
| All closed, then a `suspend` release | 45 | 71 | 43 (no further gain) |
| Six open, user elsewhere for 3 minutes (pictures already dropped) | 567 | 267 | 51 |
| The same, then the hidden-window `background` release | 566 | 266 | 51 |
| All closed for 2 minutes, then the page reloaded | 46 | 67 | 44 |
| All closed for 2 minutes, then a **new window** | 45 | **33** | **31** |

With documents open the engine holds their models (the six fixtures: about 520 MB), by design. No release level gives
more back while they stay open.

## 4. Open: a fresh window when nothing is open (owner decision)

A new window gives the renderer's and the GPU process's high-water back: 28 + 16 MB in the probe, about 110 MB after the
long run. Reloading the page in the same renderer frees nothing. The release could be made automatic: when no document
is open and the window has been hidden or minimized for a couple of minutes, main makes a new window in the same state and
destroys the old one.

It was not built, because the edges are visible to the user:

- **App hidden (Cmd-H):** a window created while the app is hidden must come back when the app is shown, which a
  `show: false` window does not do.
- **Minimized window:** a replacement must be minimized without flashing on screen.
- **Visible window:** it can never be replaced without a visible flicker.

If wanted, it needs those three cases handled and tested (and a new `documents` message from the engine, since main does
not know whether anything is open).

## 5. Re-running

```
pnpm bench:build
node apps/desktop/e2e/long-soak.mjs [--label=x] [--app=<a frozen dist folder>]   # SMOKE=1: ~6 minutes
```

The report goes to `apps/desktop/perf-results/soak/<run>/report.md` (git-ignored). For an A/B, copy `dist` before the
change and run two soaks at once with `--app=<copy>`. Only a same-time comparison counts, because the macOS working set
drifts with memory pressure.
