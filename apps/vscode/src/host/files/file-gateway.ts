// The only code that touches the user's files (plan VS1-04, D5): reads bytes through VS Code's file system (local, remote and
// virtual alike), size-checked first, and never writes. Tokens stand for URIs; a URI never leaves the host (G6).
import type { Uri } from "vscode";
import type { OpenedFile } from "@viewdocs/core/interfaces";
import type { HostFileErrorKind, HostFileResult } from "../../shared/messages.js";

/** The read-only part of `vscode.workspace.fs` the gateway uses. Nothing that writes, renames or deletes is listed. */
export interface ReadOnlyFileSystem {
  stat(uri: Uri): PromiseLike<{ readonly size: number; readonly type: number }>;
  readFile(uri: Uri): PromiseLike<Uint8Array>;
}

/** A file watcher as the gateway needs it. */
export interface FileWatchHandle {
  /** Stops watching. */
  dispose(): void;
}

/** Creates a watcher for one file; `onEvent` runs for each change or deletion. */
export type CreateFileWatch = (uri: Uri, onEvent: (kind: "change" | "delete") => void) => FileWatchHandle;

/** What the gateway needs from its host. */
export interface FileGatewayDeps {
  readonly fs: ReadOnlyFileSystem;
  readonly createWatch: CreateFileWatch;
  /** The hard limit (`maxFileBytes`): a bigger file is refused before a byte is read (core checks too; this is depth of defence). */
  readonly hardLimitBytes: number;
  /** Returns a random token (injected so tests are predictable). */
  readonly newToken: () => string;
}

/** `vscode.FileType.Directory`, as a number so this module needs no runtime `vscode` import. */
const FILE_TYPE_DIRECTORY = 2;

/** The kind of failure a VS Code file system error is, from its `code` (`FileNotFound`, `NoPermissions`, …). Never the message: it names the path. */
export function classifyFileError(error: unknown): HostFileErrorKind {
  // 1. VS Code's FileSystemError carries a stable code; other providers throw plain errors with Node-style codes
  const code = typeof error === "object" && Boolean(error) ? String((error as { code?: unknown }).code ?? "") : "";
  // 2. Map the codes that mean the same thing; everything else is "unreadable"
  if (/FileNotFound|EntryNotFound|ENOENT|ENOTDIR/i.test(code)) return "not-found";
  if (/NoPermissions|EACCES|EPERM/i.test(code)) return "permission";
  return "unreadable";
}

/** One session's token table. */
interface SessionFiles {
  /** token → URI */
  readonly uris: Map<string, Uri>;
  /** watch ids of this session's watchers */
  readonly watches: Set<number>;
}

/** Hands out tokens for URIs and answers the worker's read, describe and watch requests by token, per session. */
export class FileGateway {
  private readonly sessions = new Map<string, SessionFiles>();
  private readonly watchers = new Map<number, FileWatchHandle>();

  constructor(private readonly deps: FileGatewayDeps) {}

  /** Registers a URI for a session and returns its token. The token is the only name the worker and the webview ever see. */
  register(sessionId: string, uri: Uri): string {
    // One table per session; a token is meaningless to any other session
    const files = this.sessions.get(sessionId) ?? { uris: new Map<string, Uri>(), watches: new Set<number>() };
    this.sessions.set(sessionId, files);
    const token = this.deps.newToken();
    files.uris.set(token, uri);
    return token;
  }

  /** Forgets a session: its tokens and its watchers go. */
  release(sessionId: string): void {
    const files = this.sessions.get(sessionId);
    if (!files) return;
    // Stop every watcher of the session before the table goes, so no event arrives for a closed tab
    for (const watchId of files.watches) this.unwatch(watchId);
    this.sessions.delete(sessionId);
  }

  /** The name and current size behind a token, from `stat`. */
  async describe(sessionId: string, token: string, name: string): Promise<HostFileResult<OpenedFile>> {
    // 1. A token of another session, or none, is not a file
    const uri = this.sessions.get(sessionId)?.uris.get(token);
    if (!uri) return { ok: false, error: "not-found" };
    // 2. Stat gives the size up front so the limits apply before reading
    try {
      const stat = await this.deps.fs.stat(uri);
      if (stat.type === FILE_TYPE_DIRECTORY) return { ok: false, error: "unreadable" };
      return { ok: true, value: { id: token, name, size: stat.size } };
    } catch (error) {
      return { ok: false, error: classifyFileError(error) };
    }
  }

  /** The bytes behind a token: stat first (the hard limit), then a read through VS Code's file system. */
  async read(sessionId: string, token: string): Promise<HostFileResult<Uint8Array>> {
    // 1. A token of another session, or none, is not a file
    const uri = this.sessions.get(sessionId)?.uris.get(token);
    if (!uri) return { ok: false, error: "not-found" };
    try {
      // 2. Refuse above the hard limit before reading (the file may have grown since it was described)
      const stat = await this.deps.fs.stat(uri);
      if (stat.type === FILE_TYPE_DIRECTORY) return { ok: false, error: "unreadable" };
      if (stat.size > this.deps.hardLimitBytes) return { ok: false, error: "too-large" };
      // 3. Read; a file that grew between the stat and the read is refused as well
      const bytes = await this.deps.fs.readFile(uri);
      if (bytes.byteLength > this.deps.hardLimitBytes) return { ok: false, error: "too-large" };
      return { ok: true, value: bytes };
    } catch (error) {
      return { ok: false, error: classifyFileError(error) };
    }
  }

  /** Starts watching a token's file; `notify` runs for each change or deletion until `unwatch` or `release`. */
  watch(sessionId: string, token: string, watchId: number, notify: (watchId: number, kind: "change" | "delete") => void): void {
    // 1. Only a token of this session can be watched
    const files = this.sessions.get(sessionId);
    const uri = files?.uris.get(token);
    if (!files || !uri) return;
    // 2. One watcher per watch id; replacing an id first stops the old one
    this.unwatch(watchId);
    files.watches.add(watchId);
    this.watchers.set(watchId, this.deps.createWatch(uri, (kind) => { notify(watchId, kind); }));
  }

  /** Stops one watcher. */
  unwatch(watchId: number): void {
    this.watchers.get(watchId)?.dispose();
    this.watchers.delete(watchId);
    for (const files of this.sessions.values()) files.watches.delete(watchId);
  }

  /** Stops everything (the extension is deactivating). */
  dispose(): void {
    for (const id of [...this.sessions.keys()]) this.release(id);
  }
}
