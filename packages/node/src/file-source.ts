// Read-only FileSource over the local file system. There is deliberately no write method.

import { open, stat } from "node:fs/promises";
import { basename } from "node:path";
import { ViewDocsError, type FileSource } from "@viewdocs/core";

export class NodeFileSource implements FileSource {
  async size(id: string): Promise<number> {
    try {
      // Stat first: the service checks the size before any bytes are read
      const s = await stat(id);
      // Directories, devices and sockets are never opened
      if (!s.isFile()) throw new ViewDocsError("READ_FAILED", "That path is not a regular file.");
      return s.size;
    } catch (e) {
      if (e instanceof ViewDocsError) throw e;
      // Missing or unreadable file: a typed error without the path
      throw new ViewDocsError("NOT_FOUND", "The file could not be found or read.", { cause: e });
    }
  }

  async read(id: string): Promise<Uint8Array> {
    let fh;
    try {
      // Open read-only; there is no write path in this class
      fh = await open(id, "r");
      const buf = await fh.readFile();
      // View the Node Buffer as a Uint8Array without copying
      return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
    } catch (e) {
      throw new ViewDocsError("READ_FAILED", "The file could not be read.", { cause: e });
    } finally {
      // Always close the handle, even when reading failed
      await fh?.close();
    }
  }

  name(id: string): string { return basename(id); }
}
