// A call can lose the race with a closing document: the host then answers "not found" or the call is cancelled.
// That is not a problem to show or to log; real failures must still surface.
import { ViewDocsError, isCancelled } from "@viewdocs/core/errors";

/** True when the error only means "the document or request is gone" (closed while the call was in flight). */
export function isGone(err: unknown): boolean {
  // Remote errors keep their kind, so `not-found` survives the trip over the protocol
  return isCancelled(err) || (err instanceof ViewDocsError && err.kind === "not-found");
}

/** A rejection handler for fire-and-forget calls: ignores "gone", rethrows everything else so it is still reported. */
export function ignoreGone(err: unknown): void {
  // Rethrowing inside a handler turns the rejection into an unhandled one, the same as having no handler for real errors
  if (!isGone(err)) throw err;
}
