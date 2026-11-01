// Typed errors. Messages are plain English with a remediation hint.

export type ErrorCode =
  | "UNSUPPORTED_FORMAT" | "LEGACY_FORMAT" | "NEEDS_PASSWORD" | "WRONG_PASSWORD" | "TOO_LARGE"
  | "CORRUPT" | "LIMIT_EXCEEDED" | "READ_FAILED" | "NOT_FOUND" | "CANCELLED" | "OUT_OF_RANGE" | "UNAVAILABLE";

export class ViewDocsError extends Error {
  readonly code: ErrorCode;
  constructor(code: ErrorCode, message: string, options?: { cause?: unknown }) {
    super(message, options);
    this.name = "ViewDocsError";
    this.code = code;
  }
}

export const unsupportedFormat = (what: string) =>
  new ViewDocsError("UNSUPPORTED_FORMAT", `This file type is not supported (${what}). Open a .docx, .xlsx or .pptx file.`);
export const legacyFormat = (what: string) =>
  new ViewDocsError("LEGACY_FORMAT", `${what} is an old binary format. Save it as .docx, .xlsx or .pptx and open that file.`);
export const needsPassword = () => new ViewDocsError("NEEDS_PASSWORD", "This file is password protected. Enter the password to open it.");
export const wrongPassword = () => new ViewDocsError("WRONG_PASSWORD", "The password is incorrect. Try again.");
export const tooLarge = (bytes: number, max: number) =>
  new ViewDocsError("TOO_LARGE", `The file is ${bytes} bytes, above the ${max} byte limit.`);
export const corrupt = (detail: string, cause?: unknown) =>
  new ViewDocsError("CORRUPT", `The file is damaged or not a valid Office file (${detail}).`, { cause });
export const limitExceeded = (what: string) =>
  new ViewDocsError("LIMIT_EXCEEDED", `The file exceeds a safety limit (${what}) and was not opened.`);
export const outOfRange = (what: string, i: number) => new ViewDocsError("OUT_OF_RANGE", `${what} ${i} does not exist.`);

export function isViewDocsError(e: unknown): e is ViewDocsError {
  return e instanceof ViewDocsError;
}

/** A user-presentable string for any thrown value. Never includes stack traces or file contents. */
export function describeError(e: unknown): string {
  if (isViewDocsError(e)) return e.message;
  return "Something went wrong while opening the file.";
}
