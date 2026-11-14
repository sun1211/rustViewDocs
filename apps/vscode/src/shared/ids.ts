// Identifiers the extension contributes: view types, command ids, setting keys and context keys. One place, so the manifest
// test can compare them with package.json and no string is typed twice (the prefix follows the extension name, "Doc Viewer").

/** Prefix of every command, setting and context key the extension contributes. */
export const PREFIX = "docViewer";

/** The custom editor for binary formats (default) and the one for text-like formats (opt-in); both show the same webview. */
export const VIEW_TYPES = { document: `${PREFIX}.document`, preview: `${PREFIX}.preview` } as const;
/** A view type of this extension. */
export type ViewType = (typeof VIEW_TYPES)[keyof typeof VIEW_TYPES];

/** Commands that act on the active ViewDocs editor: each is forwarded to the webview as a ui-dom command. */
export const SESSION_COMMANDS = [
  "find", "findNext", "findPrevious", "goToPage", "zoomIn", "zoomOut", "zoomReset", "fitWidth", "fitPage", "toggleSidebar",
  "showOutline", "startSlideShow", "properties", "shortcuts", "palette", "copy", "reload",
] as const;
/** The name of a session command (without the prefix). */
export type SessionCommandName = (typeof SESSION_COMMANDS)[number];

/** Commands the host runs itself. */
export const HOST_COMMANDS = ["openFile", "openInViewer", "openPreviewToSide", "reopenAsText", "restartEngine", "showLogs", "about", "searchOpenDocuments"] as const;
/** The name of a host command (without the prefix). */
export type HostCommandName = (typeof HOST_COMMANDS)[number];

/** The full id of a command from its short name. */
export function commandId(name: SessionCommandName | HostCommandName): string {
  return `${PREFIX}.${name}`;
}

/** Context keys the host sets for `when` clauses. */
export const CONTEXT_KEYS = {
  /** A ViewDocs editor is the active one. */
  active: `${PREFIX}.active`,
  /** The kind of the active document (`word`, `sheet`, `slides`, `pdf`, `vector`, `design`). */
  kind: `${PREFIX}.kind`,
  /** The engine was given up on. */
  engineStopped: `${PREFIX}.engineStopped`,
} as const;

/** Setting keys (under the prefix) the extension contributes. */
export const SETTINGS = {
  theme: "theme",
  memoryLimitMb: "engine.memoryLimitMb",
  idleStopSeconds: "engine.idleStopSeconds",
  hangTimeoutSeconds: "engine.hangTimeoutSeconds",
} as const;
