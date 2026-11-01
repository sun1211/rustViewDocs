// Read-only FileSource over the local file system. There is deliberately no write method.

import { open, stat } from "node:fs/promises";
import { basename } from "node:path";
import { ViewDocsError, type FileSource } from "@viewdocs/core";

export class NodeFileSource implements FileSource {
  async size(id: string): Promise<number> {
    try {
      const s = await stat(id);
      if (!s.isFile()) throw new ViewDocsError("READ_FAILED", "That path is not a regular file.");
      return s.size;
    } catch (e) {
      if (e instanceof ViewDocsError) throw e;
      throw new ViewDocsError("NOT_FOUND", "The file could not be found or read.", { cause: e });
    }
  }

  async read(id: string): Promise<Uint8Array> {
    let fh;
    try {
      fh = await open(id, "r");
      const buf = await fh.readFile();
      return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
    } catch (e) {
      throw new ViewDocsError("READ_FAILED", "The file could not be read.", { cause: e });
    } finally {
      await fh?.close();
    }
  }

  name(id: string): string { return basename(id); }
}
