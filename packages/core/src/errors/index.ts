// Typed errors (convention §10). Classified by class and typed fields, never by message text. Messages are for
// developers; users see `describeError(err)` → { key, params }, translated by the app through @viewdocs/i18n.

/** Common base so callers can recognise every ViewDocs error with one `instanceof`. */
export class ViewDocsError extends Error {
  /** Stable machine-readable kind, also the i18n key suffix. */
  readonly kind: string;
  constructor(kind: string, message: string, options?: { cause?: unknown }) {
    super(message, options);
    this.name = new.target.name;
    this.kind = kind;
  }
}

/** The file is not a format the engine can read (or the kind is not available). */
export class UnsupportedFormatError extends ViewDocsError {
  readonly format: string;
  /** True when the format is a known legacy/binary variant (".ppt") rather than unknown bytes. */
  readonly legacy: boolean;
  constructor(format: string, legacy = false, options?: { cause?: unknown }) {
    super("unsupported-format", `unsupported format: ${format}`, options);
    this.format = format;
    this.legacy = legacy;
  }
}
/** The document is encrypted and no password was given. */
export class NeedsPasswordError extends ViewDocsError { constructor() { super("needs-password", "password required"); } }
/** The given password did not decrypt the document. */
export class WrongPasswordError extends ViewDocsError { constructor() { super("wrong-password", "wrong password"); } }
/** The bytes are damaged or not a valid package; `reason` is redacted (no content). */
export class CorruptDocumentError extends ViewDocsError {
  readonly reason: string;
  constructor(reason: string, options?: { cause?: unknown }) { super("corrupt", `corrupt document: ${reason}`, options); this.reason = reason; }
}
/** A named limit (convention §11.2) was exceeded. */
export class LimitError extends ViewDocsError {
  readonly limit: string;
  readonly value?: number;
  readonly max?: number;
  constructor(limit: string, value?: number, max?: number) {
    // The message names only the limit; observed and allowed values are optional fields
    super("limit", `limit exceeded: ${limit}`);
    this.limit = limit;
    if (value !== undefined) this.value = value;
    if (max !== undefined) this.max = max;
  }
}
/** An operation ran past its deadline. */
export class TimeoutError extends ViewDocsError { constructor(readonly operation: string) { super("timeout", `timed out: ${operation}`); } }
/** The engine ran out of memory for this document. */
export class OutOfMemoryError extends ViewDocsError { constructor() { super("out-of-memory", "out of memory"); } }
/** The engine crashed or hit an internal bug; the document is lost, the app is not. */
export class EngineError extends ViewDocsError { constructor(message: string, options?: { cause?: unknown }) { super("engine", message, options); } }
/** The engine binary is missing for this platform. */
export class EngineUnavailableError extends ViewDocsError { constructor(readonly engineKind: string) { super("engine-unavailable", `engine unavailable: ${engineKind}`); } }
/** A feature is not available on this platform (reported through capabilities). */
export class UnsupportedOnPlatformError extends ViewDocsError { constructor(readonly feature: string) { super("unsupported-on-platform", `unsupported here: ${feature}`); } }
/** Something referenced does not exist (a closed document, a missing file). */
export class NotFoundError extends ViewDocsError { constructor(readonly what: string) { super("not-found", `not found: ${what}`); } }
/** The OS refused access to a file. */
export class PermissionError extends ViewDocsError { constructor(options?: { cause?: unknown }) { super("permission", "permission denied", options); } }
/** Input failed validation (settings, protocol frames, indexes from outside core). */
export class ValidationError extends ViewDocsError { constructor(readonly field: string) { super("validation", `invalid: ${field}`); } }
/** Persistent storage failed. */
export class StorageError extends ViewDocsError { constructor(message: string, options?: { cause?: unknown }) { super("storage", message, options); } }
/** The operation was cancelled; the UI treats this as "no error". */
export class CancelledError extends ViewDocsError { constructor() { super("cancelled", "cancelled"); } }

/** A translatable description of an error: an i18n key plus parameters (never document content). */
export interface ErrorDescription { readonly key: string; readonly params: Readonly<Record<string, string | number>> }

/** Maps any thrown value to a user-presentable description. Unknown errors map to a generic key. */
export function describeError(err: unknown): ErrorDescription {
  // Limits carry which limit and its maximum so the message can say "limit 50 MB"
  if (err instanceof LimitError) return { key: "error.limit", params: { limit: err.limit, max: err.max ?? 0 } };
  // Unsupported formats say whether converting a legacy file would help
  if (err instanceof UnsupportedFormatError) return { key: err.legacy ? "error.legacy-format" : "error.unsupported-format", params: { format: err.format } };
  // Every other typed error has a fixed key derived from its kind
  if (err instanceof ViewDocsError) return { key: `error.${err.kind}`, params: {} };
  // Anything else is a bug or a platform error: never echo its text (it may contain paths)
  return { key: "error.unknown", params: {} };
}

/** True when the error is a cancellation (UI shows nothing). */
export function isCancelled(err: unknown): boolean {
  return err instanceof CancelledError;
}

/** Throws CancelledError when the signal is aborted; call between steps of long operations. */
export function throwIfAborted(signal: AbortSignal | undefined): void {
  // A missing signal means the caller cannot cancel
  if (signal?.aborted) throw new CancelledError();
}
