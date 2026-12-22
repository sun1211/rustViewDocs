//! Restarting a dead engine host (`$SRC` `host-policy/restart-policy.ts`) and letting indexing give way to reading
//! (`yield-policy.ts`). Times are passed in.

/// Exits further apart than this are not one crash loop.
pub const RESTART_WINDOW_MS: i64 = 60_000;
/// Waits before the first, second and third restart within the window.
pub const RESTART_DELAYS_MS: [u64; 3] = [0, 500, 2000];
/// Longest wait of the indexer between two slices.
pub const MAX_YIELD_WAIT_MS: u64 = 250;
/// How often it looks again while it waits.
pub const YIELD_STEP_MS: u64 = 4;

/// What to do after an exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestartDecision {
    Restart { delay_ms: u64 },
    GiveUp,
}

/// Decides after an exit at `now_ms`; `history` holds the times of the exits before it.
#[must_use]
pub fn next_restart(history: &[i64], now_ms: i64) -> RestartDecision {
    todo!()
}

/// One yield of the indexer: one turn (`wait(0)`), then short waits while the reader is waiting, up to the cap.
pub fn yield_to_host(foreground: impl Fn() -> usize, mut wait: impl FnMut(u64)) {
    todo!()
}
