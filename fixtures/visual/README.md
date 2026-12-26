# Pictures of v1.0

`src/darwin/` holds the 85 pictures that v1.0 (`7ee47e8`) compared itself with, copied from
`apps/desktop/e2e/visual/baselines/darwin/`: macOS, 1 pixel per point, `<state>.<theme>.png`.
`src/windows/` holds the same 85 pictures, taken with the same v1.0 on Windows 11 (P9-05): its specs `08-visual` and `15`,
started with `--force-device-scale-factor=1 --update-baselines`. Each system is compared with its own pictures, because the
letters, the scroll bars and the fallback fonts differ.
`src/linux/` holds them too, taken with the same v1.0 on Ubuntu under X11 (P9-05), in software:
`node apps/desktop/e2e/run.mjs --spec=08-visual --update-baselines`, then `--spec=15-search`.
`cargo xtask visual` takes the folder of the system it runs on.
`states.toml` names the states the Rust app can reach so far; a step that adds a screen adds its states.
`cargo xtask visual [--state <id>]` draws them and writes `target/visual/sheet.html`.
