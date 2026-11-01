// Pure timing decisions for a running show (DeckCraft `anim::ShowState` auto-advance rules).

import type { ShowStep } from "../../domain/slides.js";

/** When the show should advance by itself after a step started, or undefined to wait for a click. */
export function autoAdvanceDelayMs(step: ShowStep, useTimings: boolean): number | undefined {
  // Rehearsed timings / "advance after" only apply when the user did not turn timings off
  if (!useTimings || step.autoAdvanceMs === undefined) return undefined;
  // Never advance before the step's own animations have finished
  return Math.max(step.autoAdvanceMs, step.durationMs);
}

/** Animation progress 0..1 at `elapsedMs` for a step lasting `durationMs` (0-length steps are complete). */
export function stepProgress(elapsedMs: number, durationMs: number): number {
  if (durationMs <= 0) return 1;
  return Math.min(1, Math.max(0, elapsedMs / durationMs));
}
