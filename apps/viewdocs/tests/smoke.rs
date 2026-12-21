//! The built app opens its window and exits cleanly.

use std::process::Command;

#[test]
fn smoke_exit_opens_the_window_and_exits_0() {
    let status = Command::new(env!("CARGO_BIN_EXE_viewdocs")).arg("--smoke-exit").status().unwrap();
    assert_eq!(status.code(), Some(0));
}
