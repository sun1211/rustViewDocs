// Typed event emitter used by every service (`on<Event>(listener): Unsubscribe`).

import type { Unsubscribe } from "../interfaces/platform.js";

/** Minimal synchronous emitter; listeners may unsubscribe while being notified. */
export class Emitter<E> {
  private readonly listeners = new Set<(e: E) => void>();
  /** Adds a listener. */
  on(listener: (e: E) => void): Unsubscribe {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }
  /** Delivers an event to a snapshot of the listeners. */
  emit(e: E): void {
    // Iterate over a copy so unsubscribing inside a listener is safe
    for (const l of [...this.listeners]) l(e);
  }
}
