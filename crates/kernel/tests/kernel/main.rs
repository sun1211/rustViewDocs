//! The kernel through its public API, with the fake platform and a fake engine.

// Helpers outside #[test] functions unwrap and panic too: a failure there is a failing test
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod commands;
mod common;
mod effects;
mod invariants;
mod jobs;
mod timers;
