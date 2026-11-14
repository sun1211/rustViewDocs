// `acquireVsCodeApi()` once (VS Code allows one call per page) and the page's initial state. The only module that touches the global the
// host injects into a webview; everything else gets this small interface, so tests pass a fake.

/** What VS Code's webview API offers a page. */
export interface VsCodeApi {
  /** Sends a message to the extension host. */
  postMessage(message: unknown): void;
  /** The state saved with `setState`; VS Code restores it when the editor is restored (a window reload). */
  getState(): unknown;
  /** Saves state with the editor. */
  setState(state: unknown): void;
}

declare global {
  /** Injected by VS Code into every webview page. */
  function acquireVsCodeApi(): VsCodeApi;
}

/** The one API object of this page (created on first use). */
let api: VsCodeApi | undefined;

/** The page's API; a second call returns the same object (VS Code throws on a second `acquireVsCodeApi`). */
export function getVsCodeApi(): VsCodeApi {
  api ??= acquireVsCodeApi();
  return api;
}
