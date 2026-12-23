//! Timers on the platform's clock.

use std::time::Duration;

use vd_contracts::Origin;
use vd_kernel::CommandRequest;

use crate::common::{add, kernel, notes, script};

const MS: Duration = Duration::from_millis(1);

fn after(key: &'static str, delay: Duration, text: &'static str) -> CommandRequest {
    // A timer whose command writes a note
    script(move |ctx| {
        ctx.schedule(key, delay, add(text));
        Ok(())
    })
}

#[test]
fn a_timer_runs_at_its_moment_and_not_before() {
    let mut k = kernel();
    k.run(after("a", 90 * MS, "due")).unwrap();
    // The app is told when to wake up; the fake clock starts at zero
    assert_eq!(k.kernel.next_timer(), Some(90 * MS));
    k.advance(89 * MS).unwrap();
    assert!(notes(&k).is_empty());
    k.advance(MS).unwrap();
    assert_eq!((notes(&k), k.kernel.next_timer()), (vec!["due@Timer".to_owned()], None));
    // It runs once
    k.advance(200 * MS).unwrap();
    assert_eq!(notes(&k).len(), 1);
}

#[test]
fn setting_a_timer_again_restarts_it_and_cancelling_removes_it() {
    let mut k = kernel();
    k.run(after("a", 50 * MS, "old")).unwrap();
    k.advance(40 * MS).unwrap();
    k.run(after("a", 50 * MS, "new")).unwrap();
    // The first one would have been due here
    k.advance(49 * MS).unwrap();
    assert!(notes(&k).is_empty());
    // The second one, 50 ms after it was set
    k.advance(MS).unwrap();
    assert_eq!(notes(&k), ["new@Timer"]);
    // Set and cancelled before its moment
    k.run(after("b", MS, "never")).unwrap();
    k.run(script(|ctx| {
        ctx.cancel_timer("b");
        Ok(())
    }))
    .unwrap();
    k.advance(MS).unwrap();
    assert_eq!(notes(&k).len(), 1);
}

#[test]
fn timers_that_are_due_together_run_in_the_order_of_their_moments_then_of_setting() {
    let mut k = kernel();
    k.run(after("late", 20 * MS, "9")).unwrap();
    // Eight at one moment: an order by chance would hardly be this one
    for (key, text) in [("h", "1"), ("a", "2"), ("g", "3"), ("b", "4"), ("f", "5"), ("c", "6"), ("e", "7"), ("d", "8")]
    {
        k.run(after(key, 10 * MS, text)).unwrap();
    }
    // The app slept past all of them
    k.advance(Duration::from_secs(1)).unwrap();
    assert_eq!(notes(&k), (1..=9).map(|n| format!("{n}@Timer")).collect::<Vec<_>>());
}

#[test]
fn a_timer_too_far_away_never_runs_and_a_waiting_timer_does_not_keep_the_app_busy() {
    let mut k = kernel();
    k.platform.clock.advance(MS);
    k.kernel.dispatch(after("a", Duration::MAX, "never"), Origin::Ui).unwrap();
    // Settled although a timer waits: an idle app draws no frames (I13)
    k.kernel.pump();
    assert!(k.kernel.is_settled());
    assert_eq!(k.kernel.next_timer(), Some(Duration::MAX));
    // A due timer is work
    k.kernel.dispatch(after("b", Duration::ZERO, "now"), Origin::Ui).unwrap();
    assert!(!k.kernel.is_settled());
    k.settle().unwrap();
    assert_eq!(notes(&k), ["now@Timer"]);
}

#[test]
fn a_paused_timer_keeps_the_time_it_has_left() {
    let mut k = kernel();
    k.run(after("a", 50 * MS, "a")).unwrap();
    // Ten milliseconds are left
    k.advance(40 * MS).unwrap();
    let pause = || {
        script(|ctx| {
            ctx.pause_timer("a");
            ctx.pause_timer("unknown");
            Ok(())
        })
    };
    // A second pause changes nothing, and a paused timer never wakes the app
    k.run(pause()).unwrap();
    k.advance(100 * MS).unwrap();
    k.run(pause()).unwrap();
    assert_eq!((notes(&k).len(), k.kernel.next_timer()), (0, None));
    let resume = || {
        script(|ctx| {
            ctx.resume_timer("a");
            ctx.resume_timer("unknown");
            Ok(())
        })
    };
    // Ten were left; resuming a running timer does not start them again
    k.run(resume()).unwrap();
    k.advance(5 * MS).unwrap();
    k.run(resume()).unwrap();
    k.advance(4 * MS).unwrap();
    assert!(notes(&k).is_empty());
    // The tenth millisecond
    k.advance(MS).unwrap();
    assert_eq!(notes(&k), ["a@Timer"]);
}
