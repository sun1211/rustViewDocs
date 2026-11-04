// The transport abstraction (architect §4.1): one bidirectional channel of frames. Electron message ports, Web Worker
// ports and the in-process pair below all implement it; the protocol never knows which one it runs on.
import type { Unsubscribe } from "@viewdocs/core/interfaces";

/** A bidirectional channel. `send` never throws for a closed peer: frames to a closed channel are dropped. */
export interface Transport {
  /** Sends one frame (a structured-cloneable value). */
  send(frame: unknown): void;
  /** Subscribes to incoming frames; returns the unsubscribe function. */
  onMessage(handler: (frame: unknown) => void): Unsubscribe;
  /** Closes the channel; later sends are dropped. */
  close(): void;
}

/** Two connected transports: what one sends, the other receives. */
export function createInProcessPair(): readonly [Transport, Transport] {
  // Each side owns a handler list; `deliver` pushes a copy of the frame to the other side's handlers
  const handlers: [Set<(frame: unknown) => void>, Set<(frame: unknown) => void>] = [new Set(), new Set()];
  let closed = false;
  const side = (self: 0 | 1): Transport => ({
    send(frame) {
      // Dropped after close, like a real port
      if (closed) return;
      // Deep copy catches data a real port could not carry, and keeps the sides from sharing mutable objects
      const copy = structuredClone(frame);
      // Deliver after the sender returns, as a port does
      queueMicrotask(() => {
        for (const h of [...handlers[self === 0 ? 1 : 0]]) h(copy);
      });
    },
    onMessage(handler) {
      handlers[self].add(handler);
      return () => { handlers[self].delete(handler); };
    },
    close() { closed = true; },
  });
  return [side(0), side(1)];
}
