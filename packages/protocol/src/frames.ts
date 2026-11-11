// Wire frames (architect §4.1 `protocol`): JSON-shaped objects plus typed arrays, sent as-is over a message port.
// Bitmaps and sheet geometry travel as `Uint8Array` / `Float32Array` inside frames, never as base64 or number arrays.
import { z } from "zod";
import type { ErrorDescription } from "@viewdocs/core/errors";
import type { ViewerSnapshot } from "@viewdocs/core/services";

/** Version of the frame format and method table; bump when either changes incompatibly. */
export const PROTOCOL_VERSION = 2;

/** Limits on what a peer may send in one request (hostile-input rule: the UI process is untrusted). */
export const MAX_METHOD_NAME = 64;
/** Most arguments any method takes. */
export const MAX_ARGS = 8;
/** Most requests waiting for an answer per connection. */
export const MAX_IN_FLIGHT = 256;

/** An error as it crosses the wire: a stable kind plus the translatable description (never a stack or a path). */
export interface WireError {
  readonly kind: string;
  readonly description: ErrorDescription;
}

/** Frames sent from the UI side to the host. */
export type RequestFrame =
  | { readonly t: "req"; readonly id: number; readonly method: string; readonly args: readonly unknown[] }
  | { readonly t: "cancel"; readonly id: number };

/** Frames sent from the host to the UI side. */
export type ResponseFrame =
  | { readonly t: "res"; readonly id: number; readonly ok: true; readonly value: unknown }
  | { readonly t: "res"; readonly id: number; readonly ok: false; readonly error: WireError }
  | { readonly t: "evt"; readonly name: "snapshot"; readonly data: ViewerSnapshot };

/** Any frame. */
export type Frame = RequestFrame | ResponseFrame;

/** Shape check for incoming requests; arguments are validated per method afterwards. */
export const requestFrameSchema = z.discriminatedUnion("t", [
  z.object({ t: z.literal("req"), id: z.number().int().nonnegative(), method: z.string().min(1).max(MAX_METHOD_NAME), args: z.array(z.unknown()).max(MAX_ARGS) }),
  z.object({ t: z.literal("cancel"), id: z.number().int().nonnegative() }),
]);
