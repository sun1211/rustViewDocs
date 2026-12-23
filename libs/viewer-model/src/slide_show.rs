//! Timing decisions of a running show (`$SRC` `slide-show/timing.ts`).

use vd_contracts::ShowStep;

/// When the show advances by itself after a step started; `None` waits for a click.
#[must_use]
pub fn auto_advance_delay_ms(step: &ShowStep, use_timings: bool) -> Option<f64> {
    // Timings apply only when the user did not turn them off
    let after = step.auto_advance_ms.filter(|_| use_timings)?;
    // Never before the step's animations have finished; NaN stays NaN, as `Math.max` does
    if after.is_nan() || step.duration_ms.is_nan() {
        return Some(f64::NAN);
    }
    Some(after.max(step.duration_ms))
}

/// Animation progress 0..1 at `elapsed_ms`; a step without length is complete.
#[must_use]
pub fn step_progress(elapsed_ms: f64, duration_ms: f64) -> f64 {
    // Also guards the division
    if duration_ms <= 0.0 {
        return 1.0;
    }
    (elapsed_ms / duration_ms).clamp(0.0, 1.0)
}
