// The commands of the extension (plan VS3-01, G5): everything reachable from a menu, a keybinding or the palette is a `docViewer.*`
// command. Session commands go to the active ViewDocs tab's webview as ui-dom commands; host commands act on the window.
import * as vscode from "vscode";
import { DOCUMENT_KINDS } from "@viewdocs/core/domain";
import { SUPPORTED_FORMATS, extensionsFor } from "@viewdocs/core/formats";
import { SESSION_COMMANDS, VIEW_TYPES, commandId, type HostCommandName, type SessionCommandName } from "../../shared/ids.js";
import { SESSION_COMMAND_MAP } from "../../shared/session-commands.js";
import type { EngineSupervisor } from "../engine/engine-supervisor.js";
import type { SessionRegistry } from "../editor/session-registry.js";
import type { HostLogging } from "./log-channel.js";

/** What the commands act on. */
export interface CommandsDeps {
  readonly registry: SessionRegistry;
  readonly supervisor: EngineSupervisor;
  readonly logging: HostLogging;
  /** The extension's version, for "About". */
  readonly version: string;
  /** Runs "Search Open Documents" (a quick pick over every tab's text). */
  readonly searchOpenDocuments: () => PromiseLike<void>;
}

/** Extensions of the text-like formats (`txt`, `md`, `html`, `csv`, `rtf`, the JSON-based craft files): VS Code's text editor stays their default. */
export const TEXT_FORMAT_EXTENSIONS: readonly string[] = ["txt", "md", "html", "htm", "csv", "tsv", "rtf", "vectorcraft", "drawcraft", "figcraft"];

/** Every extension the viewer opens (lower case, no dot), from core's table: the open dialog's filter and the menus' file lists. */
export function openableExtensions(): readonly string[] {
  return extensionsFor(DOCUMENT_KINDS);
}

/** True for an extension core knows how to open. */
export function isOpenableName(name: string): boolean {
  // The extension is what follows the last dot; a name without one is not a document
  const dot = name.lastIndexOf(".");
  if (dot < 0) return false;
  const ext = name.slice(dot + 1).toLowerCase();
  return SUPPORTED_FORMATS.some((f) => f.openable && f.ext === ext);
}

/** The URI a command was invoked with (an explorer or editor-title menu passes one), if it is one. */
function uriArgument(args: readonly unknown[]): vscode.Uri | undefined {
  const first = args[0];
  return first instanceof vscode.Uri ? first : undefined;
}

/** The URI of the tab that is active in the window, whatever kind of editor shows it. */
export function activeTabUri(): vscode.Uri | undefined {
  // Text editors, custom editors and notebooks all keep their URI on the tab's input
  const input = vscode.window.tabGroups.activeTabGroup.activeTab?.input;
  if (input instanceof vscode.TabInputText || input instanceof vscode.TabInputCustom) return input.uri;
  return vscode.window.activeTextEditor?.document.uri;
}

/** Reopens a file in VS Code's own text editor, in place of the ViewDocs tab when one is given. */
export async function reopenAsText(uri: vscode.Uri, panel?: vscode.WebviewPanel): Promise<void> {
  // 1. From a tab: bring it forward and let VS Code replace it with the text editor ("Reopen Editor With… Text Editor")
  if (panel) {
    panel.reveal(panel.viewColumn, false);
    await vscode.commands.executeCommand("workbench.action.reopenTextEditor");
    return;
  }
  // 2. Without a tab (a menu on a file): open the text editor next to whatever is there
  await vscode.commands.executeCommand("vscode.openWith", uri, "default");
}

/** Registers every command; returns the disposables. */
export function registerCommands(deps: CommandsDeps): vscode.Disposable[] {
  const disposables: vscode.Disposable[] = [];
  const register = (name: SessionCommandName | HostCommandName, handler: (...args: unknown[]) => unknown): void => {
    disposables.push(vscode.commands.registerCommand(commandId(name), handler));
  };

  // 1. Session commands: forwarded to the active tab's webview as the ui-dom command they stand for
  for (const name of SESSION_COMMANDS) {
    register(name, () => { deps.registry.active()?.notify({ control: "command", command: SESSION_COMMAND_MAP[name] }); });
  }

  // 2. "Open File…" asks for files with a dialog filtered to the formats core opens; "Open with Doc Viewer" (the explorer menu) is given the file
  const openInViewer = async (uris: readonly vscode.Uri[]): Promise<void> => {
    for (const uri of uris) await vscode.commands.executeCommand("vscode.openWith", uri, VIEW_TYPES.document);
  };
  register("openFile", async () => {
    const uris = await vscode.window.showOpenDialog({ canSelectMany: true, openLabel: "Open", filters: { Documents: [...openableExtensions()] } });
    await openInViewer(uris ?? []);
  });
  register("openInViewer", async (...args) => {
    // The explorer passes the clicked file first and every selected file second; with several selected, all open
    const selected = Array.isArray(args[1]) ? (args[1] as unknown[]).filter((u): u is vscode.Uri => u instanceof vscode.Uri) : [];
    const given = uriArgument(args);
    await openInViewer(selected.length > 0 ? selected : given ? [given] : []);
  });
  // 3. "Open Preview to the Side": a text-like file, shown in ViewDocs beside the text editor
  register("openPreviewToSide", async (...args) => {
    const uri = uriArgument(args) ?? activeTabUri();
    if (!uri) return;
    await vscode.commands.executeCommand("vscode.openWith", uri, VIEW_TYPES.preview, vscode.ViewColumn.Beside);
  });
  // 4. "Reopen with Text Editor" (editor title menu: the file comes with the call)
  register("reopenAsText", async (...args) => {
    const uri = uriArgument(args) ?? activeTabUri();
    if (uri) await reopenAsText(uri);
  });
  // 5. Engine and logs
  register("restartEngine", () => { deps.supervisor.restart(); });
  register("showLogs", () => { deps.logging.show(); });
  register("about", () => {
    // The message waits for the user to dismiss it; the command itself must not (a test or a keybinding would hang)
    void vscode.window.showInformationMessage(`Doc Viewer ${deps.version} · view only: documents are read, never changed or sent anywhere. Engine: ${deps.supervisor.status}.`);
  });
  register("searchOpenDocuments", () => deps.searchOpenDocuments());
  return disposables;
}
