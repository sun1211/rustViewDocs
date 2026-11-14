// A read-only virtual file system for the Doc Viewer tests (plan VS4-01, VS4-02): the files of the folder named by DOCVIEWER_MEMFS_ROOT, served
// under the `docviewer-memfs` scheme the way a remote or virtual workspace serves its files. It never writes: every write throws NoPermissions.
const vscode = require("vscode");
const fs = require("node:fs");
const path = require("node:path");

/** The folder served, read when the extension starts. */
const root = process.env.DOCVIEWER_MEMFS_ROOT;

/** The path of a URI inside the served folder (never outside it). */
function realPath(uri) {
  // 1. Resolve against the root and refuse anything that climbs out of it
  const full = path.join(root ?? "", decodeURIComponent(uri.path));
  if (!full.startsWith(root ?? "\0")) throw vscode.FileSystemError.NoPermissions(uri);
  return full;
}

/** The provider. */
class MemFs {
  constructor() {
    this._emitter = new vscode.EventEmitter();
    this.onDidChangeFile = this._emitter.event;
  }
  watch() { return new vscode.Disposable(() => undefined); }
  stat(uri) {
    try {
      const s = fs.statSync(realPath(uri));
      return { type: s.isDirectory() ? vscode.FileType.Directory : vscode.FileType.File, ctime: s.ctimeMs, mtime: s.mtimeMs, size: s.size };
    } catch (error) {
      if (error instanceof vscode.FileSystemError) throw error;
      throw vscode.FileSystemError.FileNotFound(uri);
    }
  }
  readDirectory(uri) {
    return fs.readdirSync(realPath(uri), { withFileTypes: true }).map((e) => [e.name, e.isDirectory() ? vscode.FileType.Directory : vscode.FileType.File]);
  }
  readFile(uri) {
    try { return new Uint8Array(fs.readFileSync(realPath(uri))); } catch (error) {
      if (error instanceof vscode.FileSystemError) throw error;
      throw vscode.FileSystemError.FileNotFound(uri);
    }
  }
  createDirectory(uri) { throw vscode.FileSystemError.NoPermissions(uri); }
  writeFile(uri) { throw vscode.FileSystemError.NoPermissions(uri); }
  delete(uri) { throw vscode.FileSystemError.NoPermissions(uri); }
  rename(uri) { throw vscode.FileSystemError.NoPermissions(uri); }
}

/** Registers the file system. */
function activate(context) {
  context.subscriptions.push(vscode.workspace.registerFileSystemProvider("docviewer-memfs", new MemFs(), { isCaseSensitive: true, isReadonly: true }));
}

module.exports = { activate };
