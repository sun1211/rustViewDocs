// Adapts a DOM message port (from the preload's window message) to the protocol's `Transport`.
import type { Transport } from "@viewdocs/protocol";

/** Wraps `port`; frames are structured-cloned by the browser, typed arrays included. */
export function createPortTransport(port: MessagePort): Transport {
  // start() is required before a port delivers messages
  const handlers = new Set<(frame: unknown) => void>();
  // One listener on the port fans out to every subscriber
  port.onmessage = (event) => { for (const h of [...handlers]) h(event.data); };
  port.start();
  return {
    send: (frame) => { port.postMessage(frame); },
    onMessage: (handler) => {
      handlers.add(handler);
      return () => { handlers.delete(handler); };
    },
    close: () => { port.close(); },
  };
}
