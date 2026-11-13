// A pair of connected transports for a host that runs on the same JavaScript thread as the UI (plan MOB-01 candidate C). Unlike the
// protocol's in-process pair it does not clone frames: a bitmap would be copied for nothing, and Hermes has no `structuredClone`.
// Frames are delivered in a later turn, like a real channel, and are never mutated by either side.
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { Transport } from "@viewdocs/protocol";

/** Two transports: what one sends, the other receives, one turn of the event loop later. */
export function createDirectPair(): readonly [Transport, Transport] {
  // Each side owns a handler set; `send` queues delivery to the other side's handlers
  const handlers: [Set<(frame: unknown) => void>, Set<(frame: unknown) => void>] = [new Set(), new Set()];
  let closed = false;
  const side = (self: 0 | 1): Transport => ({
    send(frame) {
      // Dropped after close, like a real port
      if (closed) return;
      // Deliver after the sender returns, as a port does; the other side's handler list is read at delivery time
      queueMicrotask(() => {
        for (const h of [...handlers[self === 0 ? 1 : 0]]) h(frame);
      });
    },
    onMessage(handler): Unsubscribe {
      handlers[self].add(handler);
      return () => { handlers[self].delete(handler); };
    },
    close() { closed = true; },
  });
  return [side(0), side(1)];
}
