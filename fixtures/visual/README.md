# Pictures of v1.0

`src/darwin/` holds the 85 pictures that v1.0 (`7ee47e8`) compared itself with, copied from
`apps/desktop/e2e/visual/baselines/darwin/`: macOS, 1 pixel per point, `<state>.<theme>.png`.
`states.toml` names the states the Rust app can reach so far; a step that adds a screen adds its states.
`cargo xtask visual [--state <id>]` draws them and writes `target/visual/sheet.html`.
