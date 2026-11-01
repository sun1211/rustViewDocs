// Read-only FileSource over the local file system (convention §5.6). There is deliberately no write method.

import { open, stat, watch as fsWatch } from "node:fs/promises";
import { basename } from "node:path";
import { CancelledError, NotFoundError, PermissionError, type FileSource, type OpenedFile, type PickRequest, type Unsubscribe } from "@viewdocs/core";

/** Files are identified by path; the id never leaves the process (logs redact it). */
export class NodeFileSource implements FileSource {
  /** Argv-style picking: the composition root supplies paths (dialogs belong to the desktop app). */
  constructor(private readonly picker: (req: PickRequest) => Promise<readonly string[] | undefined> = async () => undefined) {}

  /** Describes a path (size from stat, so limits apply before reading). */
  async describe(path: string): Promise<OpenedFile> {
    // Only regular files are documents; errors are mapped to typed errors without the path
    try {
      const s = await stat(path);
      // Directories, devices and sockets are never opened
      if (!s.isFile()) throw new NotFoundError("file");
      return { id: path, name: basename(path), size: s.size };
    } catch (e) {
      if (e instanceof NotFoundError) throw e;
      throw mapFsError(e);
    }
  }

  /** Asks the picker for paths and describes them. */
  async pick(req: PickRequest, signal?: AbortSignal): Promise<readonly OpenedFile[] | undefined> {
    const paths = await this.picker(req);
    if (signal?.aborted) throw new CancelledError();
    return paths ? Promise.all(paths.map((p) => this.describe(p))) : undefined;
  }

  /** Reads the whole file through a read-only handle. */
  async read(file: OpenedFile, signal?: AbortSignal): Promise<Uint8Array> {
    if (signal?.aborted) throw new CancelledError();
    let fh;
    try {
      // Open read-only ("r"): no write path exists in this class
      fh = await open(file.id, "r");
      const buf = await fh.readFile(signal ? { signal } : {});
      // View the Buffer as a Uint8Array without copying
      return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
    } catch (e) {
      if (signal?.aborted) throw new CancelledError();
      throw mapFsError(e);
    } finally {
      // Always release the handle, even when reading failed
      await fh?.close();
    }
  }

  /** Watches for changes ("file changed, reload?"); the listener is debounced to one call per burst. */
  watch(file: OpenedFile, listener: () => void): Unsubscribe {
    // fs.watch until unsubscribed; bursts of change events are debounced into one callback
    const ac = new AbortController();
    let timer: NodeJS.Timeout | undefined;
    // Editors write in several steps: wait 300 ms after the last event
    void (async () => {
      try { for await (const _ of fsWatch(file.id, { signal: ac.signal })) { clearTimeout(timer); timer = setTimeout(listener, 300); } }
      catch { /* aborting the watcher or a removed file ends the loop quietly */ }
    })();
    return () => { clearTimeout(timer); ac.abort(); };
  }
}

/** Maps Node errors to typed errors without paths (convention §10). */
function mapFsError(e: unknown): Error {
  // Map Node error codes onto typed errors; never include the path
  const code = (e as { code?: string }).code;
  if (code === "ENOENT" || code === "ENOTDIR") return new NotFoundError("file");
  if (code === "EACCES" || code === "EPERM") return new PermissionError({ cause: e });
  return new NotFoundError("file");
}
