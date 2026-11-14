// The relay between one webview and one worker session (plan D4, §5.4 "Frames"). Protocol frames pass through untouched: the host does
// not decode them (the worker validates every request with zod). Control messages have their own channel and a fixed set of names.
// Frames from the worker wait until the webview says it is ready, because a message posted to a page whose script has not run yet is lost.
import { isFrame, isFromWebview } from "../../shared/post-message-transport.js";
import type { FromWebview, ToWebview } from "../../shared/messages.js";

/** The webview side of the relay: `vscode.Webview` in the extension, a fake in tests. */
export interface WebviewEndpoint {
  postMessage(message: unknown): PromiseLike<boolean> | boolean;
  /** Subscribes to messages from the page; returns how to stop. */
  onDidReceiveMessage(listener: (message: unknown) => void): { dispose(): void };
}

/** The worker side: the host end of one `MessageChannel`. */
export interface SessionPort {
  postMessage(message: unknown): void;
  on(event: "message", listener: (message: unknown) => void): unknown;
  off(event: "message", listener: (message: unknown) => void): unknown;
  close(): void;
}

/** Frames held for a page that is not ready yet are bounded: the oldest go first (a snapshot is a whole state, so the newest matter). */
export const MAX_HELD_FRAMES = 1024;

/** Relays one session's frames and control messages. */
export class SessionRelay {
  private port: SessionPort | undefined;
  private ready = false;
  private readonly held: unknown[] = [];
  /** Requests sent to the worker and not answered yet, by id (the watchdog asks whether anything is waiting). */
  private readonly inFlightIds = new Set<number>();
  private readonly subscription: { dispose(): void };
  private readonly onPortMessage = (message: unknown): void => { this.fromWorker(message); };

  constructor(
    private readonly webview: WebviewEndpoint,
    private readonly onControl: (message: FromWebview) => void,
  ) {
    // The page talks to this relay only; everything it sends is checked before it goes anywhere
    this.subscription = webview.onDidReceiveMessage((message) => { this.fromWebview(message); });
  }

  /** Requests waiting for the worker's answer. */
  get inFlight(): number {
    return this.inFlightIds.size;
  }

  /** The worker serves this session on `port` (at start and after a restart). */
  connect(port: SessionPort): void {
    // Any older port is dropped first: its worker is gone
    this.disconnect();
    this.port = port;
    port.on("message", this.onPortMessage);
  }

  /** The worker is gone: nothing more is sent to it, and nothing is waiting for it. */
  disconnect(): void {
    // Requests the dead worker will never answer must not keep the watchdog busy
    this.inFlightIds.clear();
    if (this.port) {
      this.port.off("message", this.onPortMessage);
      this.port.close();
      this.port = undefined;
    }
  }

  /** Sends a control message to the page (held until the page is ready). */
  notify(message: ToWebview): void {
    if (!this.ready) { this.hold(message); return; }
    void this.webview.postMessage(message);
  }

  /** Stops relaying and closes the port. */
  dispose(): void {
    this.subscription.dispose();
    this.disconnect();
    this.held.length = 0;
  }

  /** A message from the page: a frame goes to the worker, a control message to the host, anything else is dropped. */
  private fromWebview(message: unknown): void {
    // 1. Protocol frames: counted (requests and their answers) and passed on without being read
    if (isFrame(message)) {
      const frame = message as { readonly t: string; readonly id?: unknown };
      if (frame.t === "req" && typeof frame.id === "number") this.inFlightIds.add(frame.id);
      this.port?.postMessage(message);
      return;
    }
    // 2. Control messages: a known name with the fields it needs; "ready" releases the held messages
    if (isFromWebview(message)) {
      if (message.control === "ready") { this.markReady(); return; }
      this.onControl(message);
    }
    // 3. Anything else is not for us (a foreign message on the channel): ignored
  }

  /** A message from the worker: held until the page is ready, then posted. */
  private fromWorker(message: unknown): void {
    // 1. Only frames come from a session port; the answer to a request ends its wait
    if (!isFrame(message)) return;
    const frame = message as { readonly t: string; readonly id?: unknown };
    if (frame.t === "res" && typeof frame.id === "number") this.inFlightIds.delete(frame.id);
    // 2. Held until the page's script is listening
    if (!this.ready) { this.hold(message); return; }
    void this.webview.postMessage(message);
  }

  /** The page is listening: flush what was held, in order. A page that reloads says "ready" again; nothing is held then. */
  private markReady(): void {
    this.ready = true;
    const batch = this.held.splice(0);
    for (const message of batch) void this.webview.postMessage(message);
  }

  /** Holds a message for a page that is not ready, dropping the oldest beyond the bound. */
  private hold(message: unknown): void {
    this.held.push(message);
    if (this.held.length > MAX_HELD_FRAMES) this.held.splice(0, this.held.length - MAX_HELD_FRAMES);
  }
}
