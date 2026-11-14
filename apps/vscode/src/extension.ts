// Entry of the extension: `activate` and `deactivate` only (plan §5.3). Everything is built in `ExtensionHost`.
import type * as vscode from "vscode";
import { ExtensionHost } from "./host/extension-host.js";
import type { DocViewerTestApi } from "./host/test-api.js";

/** The running composition root, kept so `deactivate` can end it (VS Code also disposes `context.subscriptions`). */
let running: ExtensionHost | undefined;
/** When the bundle started to load, so the activation time covers loading it as well as building the services. */
const loadedAt = performance.now();

/** Called by VS Code when the first ViewDocs editor or command is needed. Returns the test API only in end-to-end runs. */
export function activate(context: vscode.ExtensionContext): DocViewerTestApi | undefined {
  // The host owns every disposable; VS Code disposes it with the extension
  running = new ExtensionHost(context);
  context.subscriptions.push(running);
  // The time from the bundle starting to load until here is what the activation budget (under 100 ms) measures
  running.activationMs = performance.now() - loadedAt;
  return running.api;
}

/** Called by VS Code when the extension ends: sessions close and the worker thread is terminated. */
export function deactivate(): void {
  running?.dispose();
  running = undefined;
}
