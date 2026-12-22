# Spike E (P0-08): look and footprint of an egui shell

Machine: Apple M1, macOS, 2560 × 1440 at 1×. Command: `cargo run --release --manifest-path spikes/e-shell/Cargo.toml -- --measure`.
Log: `target/vd/P0-08/eval-r2.log`. Stripped release binary: 10.8 MiB (v1.0 app: 263 MiB; this one has no engine).

## Footprint per variant (MB, median of 3 runs, min-max in brackets)

| Variant | Font | Idle | 20 textures of 13 MiB | 30 s after dropping them | Idle frames in 10 s | First frame ms |
|---|---|---|---|---|---|---|
| wgpu | system | 66 (66-66) | 343 | 75 (75-76) | 0 | 271 |
| wgpu | Inter | 66 (66-67) | 343 | 81 (75-81) | 0 | 203 |
| wgpu-rs7 | system | 66 (62-67) | 343 | 81 (79-81) | 0 | 193 |
| wgpu-rs7 | Inter | 67 (66-67) | 343 | 81 (80-81) | 0 | 206 |
| glow | system (10 runs) | 87 (79-93) | 364 | 98 (93-107) | **2** | 208 |
| glow | Inter | 79 (79-90) | 365 | **103** (94-103) | 0 | 178 |

Limits: idle ≤ 92 (131 MB less v1.0's 39 MB engine), after the drop ≤ idle + 20, no idle frame.
Controls: keeping the textures leaves 343 MB after 30 s; a running spinner counts 275-480 frames in 10 s.
"Idle frames" are frames with no input behind them: the user's mouse and focus changes are excluded.

## Choice

- **Backend: `wgpu`.** It meets all three limits and uses 13-21 MB less than `glow`.
- **RS7 values:** low-power adapter and `MemoryUsage` hints. They made **no measurable difference** to memory here.
  Frame latency: keep RS7's 1. Spike B (P0-03) now counts only the app's work per frame, which latency does not
  change; P5-04 checks for dropped frames.
- **UI font:** bundled Inter (`assets/`, OFL), matching v1.0's text. Memory is the same as with the system font.
  README Q3 is still the owner's to answer.

## §21.3 rows

| Row | Result | Evidence |
|---|---|---|
| Floating panels (radius, hairline, two-layer shadow, inset) | met | screenshots, side by side |
| Brand gradient on the active tab and loading bar | met | screenshots; own mesh with a feathered edge |
| 1 px hairlines at 1×, 1.5×, 2× | met | status bar edge is 1, 1, 2 device px, light and dark |
| 2 px focus ring with offset | met at 1× | accent 22-24 px from the centre of a 40 px control; 1.5× and 2× not measured |
| Type 13/500, 24/400 at -0.01 em | met | Inter Medium face; `extra_letter_spacing` |
| Tabular numbers | met | fixed digit cells: "11" and "88" are both 15.50 pt |
| Ellipsis with the full name in the tooltip | met | tooltip opens (12,114 pixels change); `tooltip.light.png` |
| 100-150 ms transition | met for hover on one button | 9 frames while fading, then 0 |
| Spinner, shake, reduced motion | met | shake 11 frames then 0; reduced motion draws the end state |
| UI font | as expected | chrome text is close to v1.0, not pixel for pixel (D8 uses a threshold) |

"Scripted" rows: 10 of 10 repeats passed. The frame limits are tight and mouse activity can push them over.

## Side by side with `word-single.{light,dark}.png`

`target/vd/P0-08/side-by-side.{light,dark}.png`. Differences seen:

- The `Thumbs` / `Outline` switch has no icons here.
- v1.0 shows scrollbars on the sidebar and the page; the spike draws none and does not scroll.
- The document, file name and focus ring differ on purpose.
- The layout is fixed at 1280 × 828: at 1.5× and 2× the top bar overlaps (no narrow layout in the spike).

## Not covered

Windows and Linux; a real retina screen (1.5× and 2× were simulated by zoom); the engine's memory; scrolling.
