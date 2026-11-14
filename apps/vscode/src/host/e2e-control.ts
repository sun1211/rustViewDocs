// A file-based control channel for end-to-end runs (convention §15 "test hooks are designed in"). A test driver that cannot call the
// extension API (Playwright drives VS Code from outside) writes a request to `<dir>/in.json` and reads the answer from `<dir>/out.json`.
// It exists only when the run sets DOCVIEWER_E2E=1 and DOCVIEWER_E2E_CONTROL to a folder; otherwise nothing is created or watched.
import * as vscode from "vscode";
import { existsSync, readFileSync, renameSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { DocViewerTestApi } from "./test-api.js";

/** A request from the driver: an id (so the answer can be matched), an action and its arguments. */
interface Request {
  readonly id: number;
  readonly action: string;
  readonly args?: Readonly<Record<string, unknown>>;
}

/** How often the folder is looked at (ms). */
const POLL_MS = 100;

/** Runs one action and returns its JSON-able result. */
async function run(api: DocViewerTestApi, request: Request): Promise<unknown> {
  const args = request.args ?? {};
  switch (request.action) {
    // The state the driver cannot see from outside: sessions, engine state, worker statistics, the output channel's recent lines
    case "state":
      // The worker's statistics wait for the worker: a hung one must not hold the answer back (the host answering is what some tests check)
      return { engine: api.engineState(), sessions: api.sessions(), starts: api.workerStartCount(), activationMs: api.activationMs(), bootMs: api.workerBootMs(), stats: await Promise.race([api.stats(), new Promise((resolve) => { setTimeout(() => { resolve(undefined); }, 500); })]), log: api.logLines(), openedUrls: api.openedUrls(), config: api.engineConfig(), trusted: vscode.workspace.isTrusted };
    // Breaks the worker on purpose: exit, hang or oom
    case "break":
      api.breakWorker(args.how === "hang" ? "hang" : args.how === "oom" ? "oom" : "exit");
      return true;
    // Opens a path in an editor type (`vscode.openWith`), as "Open With…" would
    case "openWith": {
      // (a `uri` names a file of another file system, such as the test's virtual one; a `path` is a local file)
      const target = typeof args.uri === "string" ? vscode.Uri.parse(args.uri) : vscode.Uri.file(String(args.path));
      await vscode.commands.executeCommand("vscode.openWith", target, String(args.viewType));
      return true;
    }
    // The call the explorer's "Open with Doc Viewer" menu makes: the clicked file first, then every selected file (the context menu is native on macOS,
    // which a driver cannot click, so the menu's command is run with the arguments the menu passes)
    case "explorerOpen": {
      const uris = (Array.isArray(args.paths) ? args.paths : []).map((p) => vscode.Uri.file(String(p)));
      await vscode.commands.executeCommand("docViewer.openInViewer", uris[0], uris);
      return true;
    }
    // Any command by id (palette commands, `workbench.action.*`)
    case "command":
      return (await vscode.commands.executeCommand(String(args.id), ...(Array.isArray(args.args) ? args.args : []))) ?? true;
    default:
      return { error: "unknown action" };
  }
}

/** Starts watching the control folder; returns how to stop (undefined when the run did not ask for the channel). */
export function startE2EControl(api: DocViewerTestApi | undefined): vscode.Disposable | undefined {
  // 1. Inert unless the run is an end-to-end run with a control folder
  const dir = process.env.DOCVIEWER_E2E_CONTROL;
  if (!api || !dir) return undefined;
  const inFile = join(dir, "in.json");
  const outFile = join(dir, "out.json");
  let busy = false;
  // 2. Poll for a request, run it, answer by writing out.json atomically (write then rename), and delete the request
  const timer = setInterval(() => {
    // 1. One request at a time, and only when the driver has left one
    if (busy || !existsSync(inFile)) return;
    busy = true;
    let request: Request;
    try {
      request = JSON.parse(readFileSync(inFile, "utf8")) as Request;
      unlinkSync(inFile);
    } catch {
      // A half-written request is read again on the next poll
      busy = false;
      return;
    }
    // 2. Run it, then write the answer atomically (rename), so the driver never reads half a file
    void run(api, request).then((result) => ({ id: request.id, result }), (error: unknown) => ({ id: request.id, error: error instanceof Error ? error.name : "error" })).then((answer) => {
      writeFileSync(`${outFile}.tmp`, JSON.stringify(answer));
      renameSync(`${outFile}.tmp`, outFile);
      busy = false;
    });
  }, POLL_MS);
  return new vscode.Disposable(() => { clearInterval(timer); });
}
