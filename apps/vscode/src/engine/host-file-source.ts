// A read-only `FileSource` whose bytes come from the extension host (plan §5.4 "Open"). The worker never opens a path: the host
// reads through VS Code's file system and answers by token. There is deliberately no write method (convention §0.3).
import { CancelledError, LimitError, NotFoundError, PermissionError } from "@viewdocs/core/errors";
import type { FileSource, OpenedFile, Unsubscribe } from "@viewdocs/core/interfaces";
import type { HostFileErrorKind, HostFileResult } from "../shared/messages.js";

/** What the file source asks of the host; the session manager implements it over the worker's channel. */
export interface HostRequester {
  /** Asks the host for the bytes behind a token. */
  read(sessionId: string, token: string): Promise<HostFileResult<Uint8Array>>;
  /** Asks the host for the name and current size behind a token. */
  describe(sessionId: string, token: string): Promise<HostFileResult<OpenedFile>>;
  /** Asks the host to watch the file behind a token; `listener` runs on each change or deletion. Returns how to stop. */
  watch(sessionId: string, token: string, listener: () => void): Unsubscribe;
}

/** The typed error for a failure the host reported (no path or file name in any of them, convention §10). */
export function errorForHostFailure(kind: HostFileErrorKind): Error {
  // Each kind the host reports has one typed error; the message never names the file
  switch (kind) {
    // Access refused, a file over the limits, or a file that is missing or unreadable: each has its own typed error
    case "permission": return new PermissionError();
    case "too-large": return new LimitError("maxFileBytes");
    case "not-found":
    case "unreadable":
      return new NotFoundError("file");
  }
}

/** Reads a session's file through the host, by token. */
export class HostFileSource implements FileSource {
  constructor(private readonly sessionId: string, private readonly host: HostRequester) {}

  /** The webview has no open button and VS Code opens files itself: there is nothing to pick. */
  async pick(): Promise<readonly OpenedFile[] | undefined> {
    return undefined;
  }

  /** Describes a token (name and current size), so the limits apply before any byte is read. */
  async describe(id: string): Promise<OpenedFile> {
    // The host stats the file; a failure comes back as a kind, never a path
    const result = await this.host.describe(this.sessionId, id);
    if (!result.ok) throw errorForHostFailure(result.error);
    return result.value;
  }

  /** Reads the whole file. A cancelled read answers `CancelledError` and drops the host's late answer. */
  async read(file: OpenedFile, signal?: AbortSignal): Promise<Uint8Array> {
    // 1. A read that was cancelled before it started never reaches the host
    if (signal?.aborted) throw new CancelledError();
    // 2. The host answers by request id; an abort wins the race and the late answer is ignored
    const pending = this.host.read(this.sessionId, file.id);
    const result = await raceAbort(pending, signal);
    if (!result.ok) throw errorForHostFailure(result.error);
    return result.value;
  }

  /** Watches the file through the host's workspace watcher. */
  watch(file: OpenedFile, listener: () => void): Unsubscribe {
    return this.host.watch(this.sessionId, file.id, listener);
  }
}

/** Resolves with `promise`, or rejects with `CancelledError` as soon as `signal` aborts. */
function raceAbort<T>(promise: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
  // Without a signal there is nothing to race
  if (!signal) return promise;
  return new Promise<T>((resolve, reject) => {
    // The abort listener rejects once; the settled promise removes it so nothing leaks per read
    const onAbort = (): void => { reject(new CancelledError()); };
    signal.addEventListener("abort", onAbort, { once: true });
    promise.then(
      (value) => { signal.removeEventListener("abort", onAbort); resolve(value); },
      (error: unknown) => { signal.removeEventListener("abort", onAbort); reject(error); },
    );
  });
}
