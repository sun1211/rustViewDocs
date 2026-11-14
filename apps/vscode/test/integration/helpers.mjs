// Helpers of the integration suite: the running extension's test API, a wait that polls a condition, and the fixture URIs.
// The tests run inside VS Code's extension host, where `vscode` is reached through `require` (an ES import of it is not intercepted).
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const vscode = createRequire(import.meta.url)("vscode");
/** The extension's own folder (where package.json is): the workspace copy is in a temp folder, so the manifest is read from here. */
export const extensionRoot = join(dirname(fileURLToPath(import.meta.url)), "..", "..");

/** The extension's full id: publisher and name (VS Code compares ids without regard to case). */
export const EXTENSION_ID = "viewdocs.DocViewer";

/** The temporary copy of the fixture workspace this run opened. */
export const workspacePath = () => process.env.DOCVIEWER_TEST_WORKSPACE;

/** The URI of a fixture file. */
export const fixture = (name) => vscode.Uri.file(join(workspacePath(), name));

/** Activates the extension and returns its test API (present because the run sets DOCVIEWER_E2E). */
export async function activate() {
  const extension = vscode.extensions.getExtension(EXTENSION_ID);
  if (!extension) throw new Error("the extension under test is not installed");
  return extension.isActive ? extension.exports : await extension.activate();
}

/** Polls `condition` until it returns something truthy, or fails with `what` after `timeoutMs`. */
export async function until(condition, what, timeoutMs = 30_000) {
  // Every 50 ms: the host answers through promises and webview messages, never synchronously
  const started = Date.now();
  // The deadline is checked after each look, so a condition that is true at once never waits
  for (;;) {
    const value = await condition();
    if (value) return value;
    if (Date.now() - started > timeoutMs) throw new Error(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** Opens a fixture in the ViewDocs editor (the default editor of binary formats; `viewType` picks another). */
export async function openFixture(name, viewType = "docViewer.document") {
  await vscode.commands.executeCommand("vscode.openWith", fixture(name), viewType);
}

/** Closes every editor (each test starts from an empty window). */
export async function closeAll() {
  await vscode.commands.executeCommand("workbench.action.closeAllEditors");
}
