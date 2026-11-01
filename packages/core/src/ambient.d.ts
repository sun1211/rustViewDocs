// Globals core may use on every runtime (Node, browsers/Workers, Hermes). Core compiles with lib ES2022 and no
// @types packages (convention §5.1), so each global it relies on is declared here, one entry per need.

/** Text decoding for package parts (UTF-8/UTF-16/latin1); present in Node, browsers and Hermes. */
declare class TextDecoder {
  constructor(label?: string, options?: { fatal?: boolean });
  decode(input?: Uint8Array): string;
}
/** UTF-8 encoding of strings (tests, fixtures, comparisons). */
declare class TextEncoder {
  encode(input?: string): Uint8Array;
}
/** Cancellation of open/render/find/recalc (convention §7). */
interface AbortSignal {
  readonly aborted: boolean;
  readonly reason: unknown;
  addEventListener(type: "abort", listener: () => void, options?: { once?: boolean }): void;
  removeEventListener(type: "abort", listener: () => void): void;
}
declare class AbortController {
  readonly signal: AbortSignal;
  abort(reason?: unknown): void;
}
/** Timers for auto-advance and deadlines; handles are opaque. */
declare function setTimeout(handler: () => void, timeoutMs?: number): unknown;
declare function clearTimeout(handle: unknown): void;
/** Microtask scheduling for event delivery after state changes. */
declare function queueMicrotask(callback: () => void): void;
