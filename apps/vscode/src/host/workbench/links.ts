// Links and clipboard (plan VS3-04): the worker's `open-url` and `clipboard` messages become VS Code calls. The URL that arrives has
// passed core's policy and the user's confirmation in the webview; this still opens only what core calls external (defence in depth).
import { classifyLink } from "@viewdocs/core/formats";

/** The VS Code calls these handlers use. */
export interface EnvLike {
  openExternal(url: string): PromiseLike<boolean>;
  writeClipboard(text: string): PromiseLike<void>;
}

/** Opens an external link; anything that is not http, https or mailto is dropped. Returns whether it was passed on. */
export function handleOpenUrl(env: EnvLike, url: string): boolean {
  // 1. Core's classification decides again: a message that was not a SafeUrl is refused
  const link = classifyLink(url);
  if (link.type !== "external") return false;
  // 2. VS Code opens it (it may ask once more: "Do you want Code to open the external website?")
  void env.openExternal(link.url);
  return true;
}

/** Puts text on the clipboard (the selection the user copied). */
export function handleClipboard(env: EnvLike, text: string): void {
  void env.writeClipboard(text);
}
