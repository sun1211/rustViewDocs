// Globals the protocol relies on at every runtime (Node, browsers/Workers, Electron utility process). The package
// compiles with lib ES2022 and no @types (convention §5.1 style), so each global is declared here, one entry per need.

/** Cancellation of long calls (convention §7). */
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
/** Delivery of in-process frames after the sender returns. */
declare function queueMicrotask(callback: () => void): void;
/** Deep copy with the same rules as a real message port; the in-process transport uses it to catch non-cloneable data. */
declare function structuredClone<T>(value: T): T;
