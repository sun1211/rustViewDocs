# Spike D · control channel (card P0-05)

Run on `mac-primary`, 2026-12-22: `cargo test --manifest-path spikes/d-control/Cargo.toml --features e2e`

**Works:** loopback TCP with `auth`; AccessKit `author_id` as the `$SRC` test id; inspect, click, key, text, drag over /
leave / drop, `pixelAt`, screenshot, a command (`openFile`), settled. 6 tests, 20 of 20 loops, no sleep.

**For P4 (`crates/control`):**
- Inject through an egui `Plugin`: `input_hook` adds events, `output_hook` keeps the tree and signals a condvar.
- A screenshot arrives in a *later* frame: keep drawing until it does, or it is lost.
- "Settled" must be waited for without asking for frames (`ui.waitSettled`); asking unsettles the app.
- AccessKit bounds are physical pixels; egui events are points.
- Drop `ViewportCommand::Focus` and report the window focused, or a test run steals the keyboard.
- The window is clamped to the display: on the 1080-wide screen the content is 1080, not `$SRC`'s 1280.

**Not covered:** the UI is a fake; input is injected into egui, so the OS drag-and-drop and keyboard paths are not
exercised; a non-file drag is only an empty path list; only `openFile` exists as a command; `resize`, `setScale`,
`wheel`, `drag`, `hover` are not built; Windows and Linux not run.
