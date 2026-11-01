// KeyValueStore backed by one JSON file with atomic writes (temp + rename, convention §11.4 "settings write").

import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { StorageError, type KeyValueStore } from "@viewdocs/core";

/** A JSON object of string values stored in `file`. */
export class NodeKeyValueStore implements KeyValueStore {
  private data: Record<string, string> = {};

  constructor(private readonly file: string) {
    // A missing or corrupt file starts empty (startup must not be blocked)
    try {
      const parsed: unknown = JSON.parse(readFileSync(file, "utf8"));
      if (parsed && typeof parsed === "object") for (const [k, v] of Object.entries(parsed)) if (typeof v === "string") this.data[k] = v;
    } catch { this.data = {}; }
  }

  get(key: string): string | undefined { return this.data[key]; }
  set(key: string, value: string): void { this.data[key] = value; this.flush(); }
  delete(key: string): void { delete this.data[key]; this.flush(); }

  /** Writes a temp file then renames it over the target, so a crash never leaves half a file. */
  private flush(): void {
    // Write to a per-process temp file, then rename over the target (atomic on one volume)
    const tmp = `${this.file}.${process.pid}.tmp`;
    try {
      mkdirSync(dirname(this.file), { recursive: true });
      writeFileSync(tmp, JSON.stringify(this.data, undefined, 2));
      renameSync(tmp, this.file);
    // Any filesystem failure becomes a typed StorageError
    } catch (e) {
      throw new StorageError("could not write settings", { cause: e });
    }
  }
}
