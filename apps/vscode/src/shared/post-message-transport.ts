// The protocol's `Transport` over a postMessage-style channel (a webview, a worker port). Only protocol frames pass through it;
// control messages and anything foreign are ignored, so a stray message can never reach the viewer API (F-VSC-01).
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { Transport } from "@viewdocs/protocol";
import type { FromWebview, ToWebview } from "./messages.js";

/** The two ends of a postMessage-style channel as plain functions, so the same transport runs over a webview, a port or a test pair. */
export interface PostMessageEndpoint {
  /** Sends a value; `transfer` lists buffers to move instead of copy (a channel may ignore it). */
  readonly post: (message: unknown, transfer?: readonly unknown[]) => void;
  /** Subscribes to incoming values; returns how to stop. */
  readonly listen: (handler: (message: unknown) => void) => Unsubscribe;
}

/** The `t` values of protocol frames (`RequestFrame` and `ResponseFrame`). */
const FRAME_TYPES: ReadonlySet<string> = new Set(["req", "cancel", "res", "evt"]);

/** True for an object (not an array). */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  // `typeof null` is "object": the truthiness check keeps it out without writing the literal (convention §7)
  return typeof value === "object" && Boolean(value) && !Array.isArray(value);
}

/** True when `value` has the envelope of a protocol frame: a known `t` and no `control`. The server validates the rest with zod. */
export function isFrame(value: unknown): boolean {
  // 1. Frames are objects with a known type tag; the control channel's discriminant is never on a frame
  if (!isRecord(value)) return false;
  if ("control" in value) return false;
  // 2. Only the four frame kinds of the protocol are relayed
  return typeof value.t === "string" && FRAME_TYPES.has(value.t);
}

/** The `control` values of messages from the webview. */
const FROM_WEBVIEW: ReadonlySet<string> = new Set(["ready", "fullscreen", "reopen-as-text", "restart-engine", "kind", "opening"]);
/** The `control` values of messages to the webview. */
const TO_WEBVIEW: ReadonlySet<string> = new Set(["command", "theme", "engine", "find-hit"]);

/** True when `value` is a control message of the webview channel (either direction): a known `control` and no `t`. */
export function isControl(value: unknown): value is FromWebview | ToWebview {
  // 1. Control messages carry `control`; a frame's `t` never appears on them
  if (!isRecord(value)) return false;
  if ("t" in value) return false;
  // 2. Unknown control names are foreign messages
  return typeof value.control === "string" && (FROM_WEBVIEW.has(value.control) || TO_WEBVIEW.has(value.control));
}

/** True when `value` is a control message the webview may send to the host, with the fields it needs. */
export function isFromWebview(value: unknown): value is FromWebview {
  // 1. The envelope first, then the fields each message needs (the webview is untrusted: it cannot name anything else)
  if (!isControl(value) || !FROM_WEBVIEW.has(value.control)) return false;
  const message = value as unknown as Readonly<Record<string, unknown>>;
  // 2. Each message with a payload must carry it with the right type
  switch (message.control) {
    case "fullscreen": return typeof message.on === "boolean";
    case "kind": return message.kind === undefined || typeof message.kind === "string";
    case "opening": return typeof message.opening === "boolean";
    default: return true;
  }
}

/** Builds a `Transport` over an endpoint: frames go out as they are, and only frames come in. `close` drops later sends and stops listening. */
export function createPostMessageTransport(endpoint: PostMessageEndpoint): Transport {
  // The state of the channel: closed channels drop sends, like a real port
  let closed = false;
  const stops = new Set<Unsubscribe>();
  return {
    send: (frame) => {
      // A frame sent after close is dropped (the protocol relies on that)
      if (closed) return;
      endpoint.post(frame);
    },
    onMessage: (handler) => {
      // Foreign messages (control, strangers) are filtered out before the protocol sees them
      const stop = endpoint.listen((message) => { if (!closed && isFrame(message)) handler(message); });
      stops.add(stop);
      return () => { stop(); stops.delete(stop); };
    },
    close: () => {
      // Stop every listener, then refuse further sends
      closed = true;
      for (const stop of stops) stop();
      stops.clear();
    },
  };
}

/**
 * VS Code carries webview messages as JSON: an `undefined` inside an array becomes `null` on the way (`[id, undefined]` arrives as `[id, null]`).
 * ViewDocs never uses `null` (convention §7: it exists only at JSON boundaries and is converted there), so the arguments of a request frame
 * get their `null`s back as `undefined`. Other frames, and anything that is not a request, pass through as they are.
 */
export function restoreUndefinedArguments(frame: unknown): unknown {
  // 1. Only request frames carry arguments, and only an array holding a `null` can have lost an `undefined`
  if (!isRecord(frame) || frame.t !== "req" || !Array.isArray(frame.args)) return frame;
  // (`typeof null` is "object": a falsy object is the null, without writing the literal)
  const isNullValue = (arg: unknown): boolean => !arg && typeof arg === "object";
  if (!frame.args.some(isNullValue)) return frame;
  // 2. The same frame with each `null` argument turned into `undefined` (typed arrays and objects are left alone)
  return { ...frame, args: frame.args.map((arg: unknown) => (isNullValue(arg) ? undefined : arg)) };
}
