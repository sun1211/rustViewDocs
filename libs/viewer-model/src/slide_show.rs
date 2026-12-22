//! Timing decisions of a running show (`$SRC` `slide-show/timing.ts`).

use vd_contracts::ShowStep;

/// When the show advances by itself after a step started; `None` waits for a click.
#[must_use]
pub fn auto_advance_delay_ms(step: &ShowStep, use_timings: bool) -> Option<f64> {
    todo!()
}

/// Animation progress 0..1 at `elapsed_ms`; a step without length is complete.
#[must_use]
pub fn step_progress(elapsed_ms: f64, duration_ms: f64) -> f64 {
    todo!()
}
