// Full screen for the slide show (plan VS3-07, VS0-04): the webview asks to enter or leave, and the host runs the one VS Code command the
// spike chose. It tracks what it changed, so leaving restores only what ViewDocs did, and a closed tab never leaves the window altered.

/** The command that makes the editor fill the window (zen mode hides the chrome and, by default, enters full screen). */
export const FULLSCREEN_COMMAND = "workbench.action.toggleZenMode";

/** Enters and leaves full screen on behalf of one tab at a time. */
export class FullscreenController {
  /** The session that entered, while it is in. */
  private owner: string | undefined;

  constructor(private readonly run: (command: string) => PromiseLike<unknown>, private readonly command: string = FULLSCREEN_COMMAND) {}

  /** A tab asks to enter (`true`) or leave (`false`). */
  set(sessionId: string, on: boolean): void {
    // 1. Entering while some tab is already in does nothing (the slide show is one at a time)
    if (on) {
      if (this.owner !== undefined) return;
      this.owner = sessionId;
      void this.run(this.command);
      return;
    }
    // 2. Leaving is only for the tab that entered: another tab's "off" must not undo it
    if (this.owner !== sessionId) return;
    this.owner = undefined;
    void this.run(this.command);
  }

  /** A tab closed: if it was in full screen, leave. */
  release(sessionId: string): void {
    this.set(sessionId, false);
  }

  /** True while a tab is in full screen through this controller. */
  get active(): boolean {
    return this.owner !== undefined;
  }
}
