# Spike B (P0-03): pixel-exact textures, scrolling, tiles

Machine: Apple M1, macOS, 1× displays; 1.5× and 2× are `set_pixels_per_point`.
Command: `cargo run --release --manifest-path spikes/b-pixels/Cargo.toml -- --measure --scale <1|1.5|2>`.
Log: `target/vd/P0-03-r3-final.log` (3 runs × 3 scales).

| Row | Result |
|---|---|
| Checkerboard and 1 px lines, read back | 0 differing pixels, 9 of 9 |
| Scroll work per frame (CPU + GPU) p95 | 0.44–0.54 ms, limit 16.7 |
| 4× tiles over a stretched base | 0 differing pixels, 9 of 9 |
| Untouched window, 10 s | 0 frames, 9 of 9 |

## What the code must do
- Upload with `NEAREST` and no mipmaps; turn `dithering` off.
- Snap the corner in device pixels, then divide by `pixels_per_point`; size = pixels ÷ `pixels_per_point`.

## Frame time
Owner's definition (2026-12-22): the app's CPU and GPU work, without the wait for the display. It is measured by painting
the same scroll frames offscreen and waiting for each. The window's frame interval is only reported: its p95 was 5–17 ms
and mostly shows the wait for the 60 Hz display.

## Idle frames
Judged: frames the app asked for. A frame with no repaint cause (macOS asking for a redraw) and frames within 0.5 s of
input are not the app drawing; system redraws are printed separately (0 in the final nine runs).

## Not covered
Windows, Linux, a real HiDPI screen, dropped frames with vsync on (check in P5-04).
