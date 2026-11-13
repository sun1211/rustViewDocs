// Read-only FileSource over the app sandbox (convention §5.6 spirit, plan MOB-12). Picked files were copied into the
// sandbox by the UI side before the host sees them; there is deliberately no write method here.
import { CancelledError, NotFoundError, PermissionError, type FileSource, type OpenedFile, type PickRequest } from "@viewdocs/core";
import type { HostIo } from "./host-io.js";

/** Files are identified by their sandbox path; the id never leaves the host (the masked viewer swaps it for a token). */
export class MobileFileSource implements FileSource {
  /** Creates a file source that reads through `io`. */
  constructor(private readonly io: HostIo) {}

  /** Describes a path: name and current size, so the hard limit applies before any byte is read. */
  async describe(path: string): Promise<OpenedFile> {
    // Errors become typed errors without the path (convention §10)
    try {
      const stat = await this.io.stat(path);
      return { id: path, name: stat.name, size: stat.size };
    } catch (e) {
      throw mapIoError(e);
    }
  }

  /** Asks the UI side for files (the system picker) and describes what came back. */
  async pick(req: PickRequest, signal?: AbortSignal): Promise<readonly OpenedFile[] | undefined> {
    const paths = await this.io.pick(req.multiple);
    // The user may have left the screen while the picker was up
    if (signal?.aborted) throw new CancelledError();
    if (!paths) return undefined;
    return Promise.all(paths.map((p) => this.describe(p)));
  }

  /** Reads the whole file; the bytes go to the engine, never to disk again. */
  async read(file: OpenedFile, signal?: AbortSignal): Promise<Uint8Array> {
    // An abort that arrives while the bytes are being read is reported as a cancel, not as a read error
    if (signal?.aborted) throw new CancelledError();
    try {
      return await this.io.read(file.id);
    } catch (e) {
      // An abort that landed while reading wins over the read error
      if (signal?.aborted) throw new CancelledError();
      throw mapIoError(e);
    }
  }
}

/** Maps a native error onto a typed error without the path. */
function mapIoError(e: unknown): Error {
  // Typed errors pass through; native errors carry a code or a message such as "ENOENT" or "Permission denied"
  if (e instanceof NotFoundError || e instanceof PermissionError || e instanceof CancelledError) return e;
  const text = e instanceof Error ? e.message : "";
  if (/EACCES|EPERM|permission/i.test(text)) return new PermissionError({ cause: e });
  return new NotFoundError("file");
}
