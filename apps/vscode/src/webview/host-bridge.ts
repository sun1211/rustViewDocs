// The webview's side of the host (plan VS2-03): the protocol transport over `postMessage`, the control channel, and the `HostBridge`
// the ui-dom app asks for the platform services it cannot do itself. No `vscode`, no Node: only the page's own API.
import type { Unsubscribe } from "@viewdocs/core/interfaces";
import type { ThemeName } from "@viewdocs/tokens";
import type { Transport } from "@viewdocs/protocol";
import { isHostCommand, type HostBridge, type HostCommand, type UiStats } from "@viewdocs/ui-dom";
import type { EngineStatus, FromWebview, InitialState, ThemePin, ToWebview } from "../shared/messages.js";
import { createPostMessageTransport, isControl } from "../shared/post-message-transport.js";
import type { VsCodeApi } from "./vscode-api.js";

/** The channel to the host: frames and control messages share one `postMessage` pipe and are told apart by their envelope. */
export interface HostChannel {
  /** A new protocol transport (frames only); each call is independent, so a restart can start over with a fresh one. */
  createTransport(): Transport;
  /** Sends a control message to the host. */
  send(message: FromWebview): void;
  /** Calls `listener` for each control message from the host; returns how to stop. */
  onControl(listener: (message: ToWebview) => void): Unsubscribe;
}

/** Where the page receives messages (`window` in the webview, a fake in tests). */
export interface MessageSource {
  addEventListener(type: "message", listener: (event: { readonly data: unknown }) => void): void;
  removeEventListener(type: "message", listener: (event: { readonly data: unknown }) => void): void;
}

/** Sees every message that crosses the channel, in both directions (end-to-end probes use it to scan frames for what must never be in them). */
export type MessageTap = (direction: "to-host" | "from-host", message: unknown) => void;

/** Builds the channel over the page's API and message source; `tap`, when given, sees everything that passes. */
export function createHostChannel(api: Pick<VsCodeApi, "postMessage">, source: MessageSource, tap?: MessageTap): HostChannel {
  // Incoming messages fan out to a set of raw listeners; the transport and the control subscribers each filter by envelope
  const raw = new Set<(message: unknown) => void>();
  source.addEventListener("message", (event) => { tap?.("from-host", event.data); for (const listener of [...raw]) listener(event.data); });
  const post = (message: unknown): void => { tap?.("to-host", message); api.postMessage(message); };
  const listen = (handler: (message: unknown) => void): Unsubscribe => { raw.add(handler); return () => { raw.delete(handler); }; };
  return {
    createTransport: () => createPostMessageTransport({ post, listen }),
    send: post,
    onControl: (listener) => listen((message) => {
      // Only well-formed control messages of the host-to-page kind reach the app (the host is trusted, the channel is checked anyway)
      if (isControl(message) && isToWebviewMessage(message)) listener(message);
    }),
  };
}

/** True for the control messages the host sends to the page, with the fields each carries. */
export function isToWebviewMessage(message: unknown): message is ToWebview {
  // 1. The envelope and a known name were checked by `isControl`; here each message's payload is checked
  const m = message as Readonly<Record<string, unknown>>;
  // Each message must carry values of its own type: a command must be one the app knows
  switch (m.control) {
    case "command": return isHostCommand(m.command);
    case "theme": return m.pin === undefined || m.pin === "light" || m.pin === "dark";
    case "engine": return m.status === "stopped" || m.status === "restarted";
    case "find-hit": return typeof m.hit === "object" && Boolean(m.hit);
    default: return false;
  }
}

/** The state the bridge needs to reach the app and the host. */
export interface BridgeOptions {
  readonly channel: HostChannel;
  readonly initial: Pick<InitialState, "restarted" | "e2e">;
  /** The theme to show now (the app re-renders when it changes). */
  readonly theme: ThemeName;
  /** The saved page (0-based) a paged document scrolls to once it is laid out; `undefined` when no view was saved. */
  readonly restorePage: number | undefined;
  /** Reads the sizes of the app's caches, in end-to-end runs. */
  readonly exposeStats?: ((read: () => UiStats) => void) | undefined;
}

/** A command bus: the host's `command` messages, delivered to whoever subscribed through `HostBridge.onCommand`. */
export function createCommandBus(channel: HostChannel): (listener: (command: HostCommand) => void) => () => void {
  return (listener) => channel.onControl((message) => { if (message.control === "command") listener(message.command); });
}

/** The `HostBridge` of the embedded shell: full screen through the host, no dropped files, no title, the host's theme and commands. */
export function createHostBridge(options: BridgeOptions): HostBridge {
  const { channel, initial } = options;
  // Full screen is the host's: the page tracks the state it asked for, so "toggle" is well defined
  let fullscreen = false;
  const setFullscreen = (on: boolean): void => {
    if (fullscreen === on) return;
    fullscreen = on;
    channel.send({ control: "fullscreen", on });
  };
  const e2eMemoryDelay = initial.e2e !== undefined && initial.e2e.releaseMs > 0 ? { memoryReleaseDelayMs: initial.e2e.releaseMs } : {};
  const stats = options.exposeStats ? { exposeStats: options.exposeStats } : {};
  return {
    shell: "embedded",
    theme: options.theme,
    canFullscreen: true,
    setFullscreen,
    toggleFullscreen: () => { setFullscreen(!fullscreen); },
    // VS Code takes drops itself (a file dragged onto the editor area opens in its own editor)
    resolveDroppedFiles: async () => [],
    // The tab's title is the file name, which VS Code shows; the page's title has no effect in a webview
    setTitle: () => undefined,
    restarted: initial.restarted,
    ...(options.restorePage !== undefined ? { restorePage: options.restorePage } : {}),
    onCommand: createCommandBus(channel),
    reopenAsText: () => { channel.send({ control: "reopen-as-text" }); },
    ...e2eMemoryDelay,
    ...stats,
  };
}

/** The engine states the page reacts to. */
export type { EngineStatus, ThemePin };
