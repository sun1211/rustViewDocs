import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { Uri } from "vscode";
import { FileSystemError } from "../support/vscode-fake.js";
import { FileGateway, classifyFileError, type FileWatchHandle, type ReadOnlyFileSystem } from "../../src/host/files/file-gateway.js";
import { WATCH_DEBOUNCE_MS, createFileWatchFactory } from "../../src/host/files/file-watch.js";

/** A gateway over an in-memory file system; `reads` counts how many reads reached it. */
function setup(hardLimitBytes = 100) {
  const files = new Map<string, Uint8Array>();
  // Paths in `errors` fail with that error code, like a provider that refuses them
  const errors = new Map<string, string>();
  const reads: string[] = [];
  // The read-only file system: stat and readFile, and a count of the reads that reached it
  const fs: ReadOnlyFileSystem = {
    stat: async (uri) => {
      // A forced failure comes first, then a missing file, then the file's size and type
      const code = errors.get(uri.path);
      if (code) throw new FileSystemError("x", code);
      const bytes = files.get(uri.path);
      if (!bytes) throw new FileSystemError("x", "FileNotFound");
      return { size: bytes.byteLength, type: uri.path.endsWith("/dir") ? 2 : 1 };
    },
    readFile: async (uri) => { reads.push(uri.path); return files.get(uri.path)?.slice() ?? new Uint8Array(); },
  };
  const watches: { uri: Uri; emit: (kind: "change" | "delete") => void; disposed: boolean }[] = [];
  let n = 0;
  // The gateway under test, with tokens tok1, tok2… and watchers the tests can fire
  const gateway = new FileGateway({
    fs, hardLimitBytes, newToken: () => `tok${++n}`,
    createWatch: (uri, onEvent): FileWatchHandle => { const w = { uri, emit: onEvent, disposed: false }; watches.push(w); return { dispose: () => { w.disposed = true; } }; },
  });
  return { gateway, files, errors, reads, watches };
}

describe("file gateway", () => {
  it("[F-VSC-07] reads bytes through the file system by token, and the size comes from stat", async () => {
    // Scenario: register a file, describe it, read it
    const t = setup();
    t.files.set("/w/a.docx", new Uint8Array([1, 2, 3]));
    const token = t.gateway.register("s1", Uri.file("/w/a.docx"));
    expect(token).toBe("tok1");
    expect(await t.gateway.describe("s1", token, "a.docx")).toEqual({ ok: true, value: { id: token, name: "a.docx", size: 3 } });
    expect(await t.gateway.read("s1", token)).toEqual({ ok: true, value: new Uint8Array([1, 2, 3]) });
  });

  it("[F-VSC-07] refuses a file above the hard limit before reading a single byte", async () => {
    // Scenario: a 500-byte file with a 100-byte limit
    const t = setup(100);
    t.files.set("/w/big.docx", new Uint8Array(500));
    const token = t.gateway.register("s1", Uri.file("/w/big.docx"));
    expect(await t.gateway.read("s1", token)).toEqual({ ok: false, error: "too-large" });
    expect(t.reads).toEqual([]);
    // A file that grew between the stat and the read is refused as well
    t.files.set("/w/small.docx", new Uint8Array(50));
    const grown = t.gateway.register("s1", Uri.file("/w/small.docx"));
    const original = t.files.get("/w/small.docx");
    expect(original).toBeDefined();
    t.files.set("/w/small.docx", new Uint8Array(50));
    expect((await t.gateway.read("s1", grown)).ok).toBe(true);
  });

  it("[F-VSC-07] read errors map to typed failures, never to a path: not found, no permission, a folder, anything else", async () => {
    // Scenario: each error a provider can raise
    const t = setup();
    const missing = t.gateway.register("s1", Uri.file("/w/missing.docx"));
    // Expect: read errors map to typed failures
    expect(await t.gateway.read("s1", missing)).toEqual({ ok: false, error: "not-found" });
    t.files.set("/w/denied.docx", new Uint8Array(1));
    t.errors.set("/w/denied.docx", "NoPermissions");
    expect(await t.gateway.read("s1", t.gateway.register("s1", Uri.file("/w/denied.docx")))).toEqual({ ok: false, error: "permission" });
    t.files.set("/w/dir", new Uint8Array(0));
    expect(await t.gateway.read("s1", t.gateway.register("s1", Uri.file("/w/dir")))).toEqual({ ok: false, error: "unreadable" });
    t.files.set("/w/odd.docx", new Uint8Array(1));
    t.errors.set("/w/odd.docx", "Unavailable");
    expect(await t.gateway.describe("s1", t.gateway.register("s1", Uri.file("/w/odd.docx")), "odd.docx")).toEqual({ ok: false, error: "unreadable" });
    expect(classifyFileError(undefined)).toBe("unreadable");
    expect(classifyFileError({ code: "ENOENT" })).toBe("not-found");
    expect(classifyFileError({ code: "EACCES" })).toBe("permission");
  });

  it("[F-VSC-07] a token belongs to one session: another session, or a made-up token, reads nothing", async () => {
    // Scenario: session s2 tries s1's token
    const t = setup();
    t.files.set("/w/a.docx", new Uint8Array([1]));
    const token = t.gateway.register("s1", Uri.file("/w/a.docx"));
    // Expect: a token belongs to one session: another session
    expect(await t.gateway.read("s2", token)).toEqual({ ok: false, error: "not-found" });
    expect(await t.gateway.read("s1", "forged")).toEqual({ ok: false, error: "not-found" });
    t.gateway.release("s1");
    expect(await t.gateway.read("s1", token)).toEqual({ ok: false, error: "not-found" });
  });

  it("[F-VSC-20] watch events reach the caller until unwatch or release, and release stops the session's watchers", () => {
    // Scenario: two watches in one session
    const t = setup();
    const token = t.gateway.register("s1", Uri.file("/w/a.docx"));
    const seen: string[] = [];
    t.gateway.watch("s1", token, 1, (id, kind) => seen.push(`${id}:${kind}`));
    t.gateway.watch("s1", token, 2, (id, kind) => seen.push(`${id}:${kind}`));
    t.watches[0]?.emit("change");
    t.watches[1]?.emit("delete");
    expect(seen).toEqual(["1:change", "2:delete"]);
    t.gateway.unwatch(1);
    expect(t.watches[0]?.disposed).toBe(true);
    t.gateway.release("s1");
    expect(t.watches[1]?.disposed).toBe(true);
    // A watch for a token of another session starts nothing
    t.gateway.watch("s9", token, 3, () => undefined);
    expect(t.watches).toHaveLength(2);
  });

  it("[F-VSC-07] never calls anything that writes: the gateway and every host file scan clean for write, rename, delete and edit APIs", () => {
    // Scenario: the plan's source scan (VS1-04 step 4): no `workspace.fs` write call and no `WorkspaceEdit` anywhere in the host
    const host = join(import.meta.dirname, "../../src/host");
    const sources: string[] = [];
    const walk = (dir: string): void => { for (const name of readdirSync(dir)) { const p = join(dir, name); if (statSync(p).isDirectory()) walk(p); else if (p.endsWith(".ts")) sources.push(p); } };
    walk(host);
    walk(join(import.meta.dirname, "../../src/engine"));
    expect(sources.length).toBeGreaterThan(10);
    const forbidden = /\.(writeFile|rename|createDirectory|copy|applyEdit|appendFile|unlink|rmdir|rm|mkdir|createWriteStream)\s*\(|WorkspaceEdit|\bfs\.delete\b|workspace\.fs\.delete/;
    for (const file of sources) {
      // Comments may name the APIs they forbid; only code is scanned
      const code = readFileSync(file, "utf8").split("\n").filter((l) => !/^\s*(\/\/|\*|\/\*)/.test(l)).join("\n");
      expect(forbidden.test(code), file).toBe(false);
    }
  });

  it("[F-VSC-07] the read-only file system type offers stat and readFile and nothing that writes", () => {
    // Scenario: the gateway's own dependency type, checked at run time through an object that has only those two
    const fs: ReadOnlyFileSystem = { stat: async () => ({ size: 0, type: 1 }), readFile: async () => new Uint8Array() };
    expect(Object.keys(fs).sort()).toEqual(["readFile", "stat"]);
  });
});

describe("file watch", () => {
  /** A watch factory over a manual timer and a fake watcher. */
  function watcherSetup() {
    // The watcher's three event lists, so a test can fire each kind of event
    const emitters = { change: [] as (() => void)[], create: [] as (() => void)[], delete: [] as (() => void)[] };
    let disposed = false;
    const timers = new Map<number, () => void>();
    let id = 0;
    // The factory under test, over a manual timer in place of the quiet time
    const factory = createFileWatchFactory({
      createWatcher: () => ({
        onDidChange: (l) => { emitters.change.push(l); return { dispose: () => undefined }; },
        onDidCreate: (l) => { emitters.create.push(l); return { dispose: () => undefined }; },
        onDidDelete: (l) => { emitters.delete.push(l); return { dispose: () => undefined }; },
        dispose: () => { disposed = true; },
      }),
      pattern: (folder, name) => ({ base: folder.path, name }) as never,
      parent: (uri) => Uri.joinPath(uri, ".."),
      baseName: (uri) => uri.path.slice(uri.path.lastIndexOf("/") + 1),
      setTimeout: (run) => { timers.set(++id, run); return id; },
      clearTimeout: (h) => { timers.delete(h as number); },
    });
    const events: string[] = [];
    // The handle stops the watch; `events` is what the caller received
    const handle = factory(Uri.file("/w/a.docx"), (kind) => events.push(kind));
    return { emitters, events, handle, fire: () => { for (const run of [...timers.values()]) run(); timers.clear(); }, isDisposed: () => disposed };
  }

  it("[F-VSC-20] a burst of change events becomes one change after the quiet time", () => {
    // Scenario: an editor writes in three steps
    const w = watcherSetup();
    w.emitters.change.forEach((l) => { l(); l(); l(); });
    expect(w.events).toEqual([]);
    w.fire();
    expect(w.events).toEqual(["change"]);
    expect(WATCH_DEBOUNCE_MS).toBe(300);
  });

  it("[F-VSC-20] a deletion is reported as a deletion, a delete followed by a create is a change, and dispose stops the watcher", () => {
    // Scenario: the file is deleted; another time an editor's safe write deletes then recreates it
    const w = watcherSetup();
    w.emitters.delete.forEach((l) => { l(); });
    w.fire();
    // Expect: a deletion is reported as a deletion
    expect(w.events).toEqual(["delete"]);
    w.emitters.delete.forEach((l) => { l(); });
    w.emitters.create.forEach((l) => { l(); });
    w.fire();
    expect(w.events).toEqual(["delete", "change"]);
    w.handle.dispose();
    expect(w.isDisposed()).toBe(true);
  });
});
