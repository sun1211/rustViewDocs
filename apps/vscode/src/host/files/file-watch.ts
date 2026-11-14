// A watcher for one file, built on VS Code's `createFileSystemWatcher` (plan VS1-04 step 5): a pattern on the file's folder and name,
// so it works for local, remote and virtual file systems. Bursts of events (an editor writes in several steps) become one.
import type { GlobPattern, Uri } from "vscode";
import type { CreateFileWatch, FileWatchHandle } from "./file-gateway.js";

/** The part of `vscode.FileSystemWatcher` used here. */
export interface WatcherLike {
  onDidChange(listener: () => void): { dispose(): void };
  onDidDelete(listener: () => void): { dispose(): void };
  onDidCreate(listener: () => void): { dispose(): void };
  dispose(): void;
}

/** What the watch needs from `vscode` and the clock. */
export interface FileWatchDeps {
  /** `workspace.createFileSystemWatcher`. */
  readonly createWatcher: (pattern: GlobPattern) => WatcherLike;
  /** `new RelativePattern(folder, name)`. */
  readonly pattern: (folder: Uri, name: string) => GlobPattern;
  /** `Uri.joinPath(uri, "..")`. */
  readonly parent: (uri: Uri) => Uri;
  /** The last path segment of a URI. */
  readonly baseName: (uri: Uri) => string;
  readonly setTimeout: (run: () => void, ms: number) => unknown;
  readonly clearTimeout: (handle: unknown) => void;
}

/** Quiet time after the last event before one notice is raised (ms); the same as the desktop's file source. */
export const WATCH_DEBOUNCE_MS = 300;

/** Builds the `CreateFileWatch` the gateway uses. */
export function createFileWatchFactory(deps: FileWatchDeps): CreateFileWatch {
  return (uri, onEvent) => {
    // 1. A watcher on this one file (its folder and its name)
    const watcher = deps.createWatcher(deps.pattern(deps.parent(uri), deps.baseName(uri)));
    // 2. Events within the quiet time fold into one; the last one wins (a delete then a create is an editor's safe write: a change)
    let timer: unknown;
    let pending: "change" | "delete" | undefined;
    const raise = (kind: "change" | "delete"): void => {
      // The newest event wins (see above)
      pending = kind;
      if (timer !== undefined) deps.clearTimeout(timer);
      // (Re)start the quiet time: only the last event of a burst reports
      timer = deps.setTimeout(() => {
        // The burst ended: one notice, with what happened to the file last
        const kindNow = pending ?? "change";
        pending = undefined;
        timer = undefined;
        onEvent(kindNow);
      }, WATCH_DEBOUNCE_MS);
    };
    // 3. A file written again after a delete (an editor's "safe write") comes back as a creation: a change
    const subscriptions = [watcher.onDidChange(() => { raise("change"); }), watcher.onDidCreate(() => { raise("change"); }), watcher.onDidDelete(() => { raise("delete"); })];
    const handle: FileWatchHandle = {
      dispose: () => {
        if (timer !== undefined) deps.clearTimeout(timer);
        for (const s of subscriptions) s.dispose();
        watcher.dispose();
      },
    };
    return handle;
  };
}
