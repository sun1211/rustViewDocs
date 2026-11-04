// Errors that cross the wire. The host maps any thrown value to a `WireError`; the client turns it back into a typed
// error so UI code keeps using `instanceof`/`describeError`-style handling (convention §10).
import { CancelledError, ViewDocsError, describeError, type ErrorDescription } from "@viewdocs/core/errors";
import type { WireError } from "./frames.js";

/** An error that happened on the other side of the transport. Carries the translatable description. */
export class RemoteError extends ViewDocsError {
  readonly description: ErrorDescription;
  constructor(kind: string, description: ErrorDescription) {
    // The message is the kind only: the real text may describe documents and never leaves the host
    super(kind, `remote error: ${kind}`);
    this.description = description;
  }
}

/** Host side: any thrown value to a wire error. Untyped errors are reported as "unknown" without their text. */
export function toWireError(err: unknown): WireError {
  const kind = err instanceof ViewDocsError ? err.kind : "unknown";
  return { kind, description: describeError(err) };
}

/** Client side: a wire error back to a typed error (cancellation stays `CancelledError`). */
export function fromWireError(wire: WireError): Error {
  return wire.kind === "cancelled" ? new CancelledError() : new RemoteError(wire.kind, wire.description);
}

/** The description to show for any error, remote or local. */
export function describeAny(err: unknown): ErrorDescription {
  return err instanceof RemoteError ? err.description : describeError(err);
}
