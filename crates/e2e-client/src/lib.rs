//! Test: client of the control channel (ARCHITECTURE §17.4). It starts the built app, drives its window and runs the
//! suites; the helpers have the names of the v1.0 harness, so that its specs can be carried over line by line.
// Ported: $SRC apps/desktop/e2e/lib/harness.mjs

mod app;
mod connection;
mod fixtures;
mod grep;
mod helpers;
mod node;
mod runner;

pub use app::{App, Launch};
pub use fixtures::Fixtures;
pub use grep::texts_of;
pub use node::Node;
pub use runner::{Case, Runner, Session, Suite};

/// A test says why it failed in words; the runner keeps going.
pub type Result<T = ()> = std::result::Result<T, String>;

/// Fails the test unless the condition holds.
pub fn check(condition: bool, message: impl Into<String>) -> Result {
    condition.then_some(()).ok_or_else(|| message.into())
}

/// Fails the test unless both are the same, and says what they were.
pub fn check_eq<T: PartialEq + std::fmt::Debug>(actual: &T, expected: &T, what: &str) -> Result {
    check(actual == expected, format!("{what}: {actual:?}, expected {expected:?}"))
}

/// True when two colours are within `tolerance` on every channel.
#[must_use]
pub fn near(a: [u8; 3], b: [u8; 3], tolerance: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
}
