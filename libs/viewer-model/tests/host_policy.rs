//! The restart and yield policies of an engine host.

use std::cell::{Cell, RefCell};
use vd_viewer_model::host_policy::*;

const UP: fn(u64) -> RestartDecision = |delay_ms| RestartDecision::Restart { delay_ms };

// Ported: core/test/features/host-policy.test.ts "[F-MOB-05] the first three exits within a minute restart the host after 0, 500 and 2000 ms, and the fourth gives up"
#[test]
fn f_mob_05_three_exits_within_a_minute_restart_after_0_500_2000_ms_and_the_fourth_gives_up() {
    // Each exit joins the history before the next decision
    let mut history = Vec::new();
    let decisions: Vec<_> = [10_000, 12_000, 14_000, 16_000]
        .into_iter()
        .map(|now| {
            let d = next_restart(&history, now);
            history.push(now);
            d
        })
        .collect();
    assert_eq!(decisions, [UP(0), UP(500), UP(2000), RestartDecision::GiveUp]);
    // The documented table
    assert_eq!(RESTART_DELAYS_MS, [0, 500, 2000]);
    assert_eq!(RESTART_WINDOW_MS, 60_000);
}

// Ported: core/test/features/host-policy.test.ts "[F-MOB-05] only exits within the last minute count: an old crash starts the count again"
#[test]
fn f_mob_05_only_exits_within_the_last_minute_count() {
    // Three exits in a burst, then later decisions
    let burst = [1_000, 2_000, 3_000];
    assert_eq!(next_restart(&burst, 33_000), RestartDecision::GiveUp);
    // The first one drops out, then the second
    assert_eq!(next_restart(&burst, 61_500), UP(2000));
    assert_eq!(next_restart(&burst, 62_500), UP(500));
    assert_eq!(next_restart(&burst, 500_000), UP(0));
}

// Ported: core/test/features/host-policy.test.ts "[F-MOB-05] an exit exactly one window earlier no longer counts, and an empty history is the first exit"
#[test]
fn f_mob_05_an_exit_exactly_one_window_earlier_no_longer_counts() {
    // The boundary, both sides
    assert_eq!(next_restart(&[0], RESTART_WINDOW_MS), UP(0));
    assert_eq!(next_restart(&[0], RESTART_WINDOW_MS - 1), UP(500));
    assert_eq!(next_restart(&[], 5), UP(0));
}

/// The waits a yield asks for.
fn waits_of(foreground: impl Fn(&[u64]) -> usize) -> Vec<u64> {
    let waits = RefCell::new(Vec::new());
    // The closure sees what was waited so far
    yield_to_host(|| foreground(&waits.borrow()), |ms| waits.borrow_mut().push(ms));
    waits.into_inner()
}

// Ported: core/test/features/host-policy.test.ts "[F-MOB-08] with nothing pending the indexer waits one turn of the event loop and goes on"
#[test]
fn f_mob_08_with_nothing_pending_the_indexer_waits_one_turn() {
    assert_eq!(waits_of(|_| 0), [0]);
}

// Ported: core/test/features/host-policy.test.ts "[F-MOB-08] while a foreground request is pending it waits in small steps, and stops as soon as the request ends"
#[test]
fn f_mob_08_it_waits_in_small_steps_until_the_request_ends() {
    // Zero first, then three steps
    // The request ends after the third step
    let pending = Cell::new(1);
    let waits = waits_of(|waited| {
        if waited.iter().filter(|&&w| w > 0).count() == 3 {
            pending.set(0);
        }
        pending.get()
    });
    assert_eq!(waits, [0, YIELD_STEP_MS, YIELD_STEP_MS, YIELD_STEP_MS]);
}

// Ported: core/test/features/host-policy.test.ts "[F-MOB-08] a request that never ends holds indexing back for at most the cap per slice, so indexing still finishes"
#[test]
fn f_mob_08_a_request_that_never_ends_holds_indexing_back_at_most_the_cap() {
    // Always busy: 63 steps of 4 ms reach 252 ms, and no step more
    let waits = waits_of(|_| 3);
    let total: u64 = waits.iter().sum();
    assert!((MAX_YIELD_WAIT_MS..=MAX_YIELD_WAIT_MS + YIELD_STEP_MS).contains(&total));
    assert_eq!((waits.len(), total), (64, 252));
}
