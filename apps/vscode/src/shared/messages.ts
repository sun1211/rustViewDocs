// Messages between the three parts of the extension (plan §5.4). Plain structured-cloneable data only; no vscode, Node or DOM types.
//   host ⇄ worker: `ToWorker` / `FromWorker` over the worker's own channel (and one MessagePort per session for protocol frames)
//   host ⇄ webview: protocol frames (`{ t: … }`, relayed untouched) and control messages (`{ control: … }`)
// A file is always a per-session token to the webview and the worker; only the host knows the URI behind it (G6).
import type { DocumentKind } from "@viewdocs/core/domain";
import type { SearchHit } from "@viewdocs/core/domain";
import type { LogEntry, OpenedFile } from "@viewdocs/core/interfaces";
import type { HostCommand } from "@viewdocs/ui-dom";

/** Why the host could not give the worker a file (mapped to core's typed errors in the worker). */
export type HostFileErrorKind = "not-found" | "permission" | "too-large" | "unreadable";

/** The result of a host file request: the value or a typed failure with no path in it. */
export type HostFileResult<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: HostFileErrorKind };

/** The sizes of the worker's caches and memory, as the E2E probes read them. */
export interface EngineStats {
  /** Bytes of rendered pages held by the host's bitmap caches, all sessions together. */
  readonly renderBytes: number;
  /** Bytes of decoded pictures and their reduced copies held by the engine. */
  readonly pictureBytes: number;
  /** The worker's own accounting (bytes): resident set of the process, JS heap, and typed-array memory. */
  readonly rss: number;
  readonly heapUsed: number;
  readonly arrayBuffers: number;
  /** Open sessions in the worker. */
  readonly sessions: number;
}

/** Host → worker. */
export type ToWorker =
  /** Opens a session: `port` (transferred) carries this tab's protocol frames; `file.id` is the token the host knows. */
  | { readonly type: "session-open"; readonly sessionId: string; readonly file: OpenedFile; readonly port: unknown }
  | { readonly type: "session-close"; readonly sessionId: string }
  | { readonly type: "read-result"; readonly requestId: number; readonly result: HostFileResult<Uint8Array> }
  | { readonly type: "describe-result"; readonly requestId: number; readonly result: HostFileResult<OpenedFile> }
  | { readonly type: "watch-event"; readonly watchId: number; readonly kind: "change" | "delete" }
  /** The window lost focus for a while, or no ViewDocs editor is visible: give back what can be rebuilt. */
  | { readonly type: "release-memory"; readonly level: "background" | "suspend" }
  | { readonly type: "ping"; readonly seq: number }
  /** End-to-end runs only. */
  | { readonly type: "stats"; readonly requestId: number }
  /** "Search Open Documents": run `query` in every session and merge the answers. */
  | { readonly type: "search"; readonly requestId: number; readonly query: string; readonly limit: number }
  /** End-to-end runs only: break the worker on purpose (the worker ignores this unless it was started for a test). */
  | { readonly type: "e2e"; readonly action: "exit" | "hang" | "oom" };

/** Worker → host. */
export type FromWorker =
  | { readonly type: "ready" }
  | { readonly type: "read"; readonly requestId: number; readonly sessionId: string; readonly token: string }
  | { readonly type: "describe"; readonly requestId: number; readonly sessionId: string; readonly token: string }
  | { readonly type: "watch"; readonly watchId: number; readonly sessionId: string; readonly token: string }
  | { readonly type: "unwatch"; readonly watchId: number }
  | { readonly type: "clipboard"; readonly sessionId: string; readonly text: string }
  | { readonly type: "open-url"; readonly sessionId: string; readonly url: string }
  /** A log entry, already redacted and allow-listed by core's log facade. */
  | { readonly type: "log"; readonly entry: LogEntry }
  | { readonly type: "pong"; readonly seq: number }
  | { readonly type: "stats-result"; readonly requestId: number; readonly stats: EngineStats }
  /** The merged answer to a `search`: ranked hits with the session (tab) each belongs to, and how many documents are still being indexed. */
  | { readonly type: "search-result"; readonly requestId: number; readonly hits: readonly SessionHit[]; readonly pending: number; readonly total: number };

/** A search hit and the editor session (tab) whose document holds it. */
export interface SessionHit {
  readonly sessionId: string;
  readonly hit: SearchHit;
}

/** What the host tells the webview about the engine. */
export type EngineStatus = "stopped" | "restarted";

/** The theme choice pushed to the webview: a pinned theme, or `undefined` to follow VS Code. */
export type ThemePin = "light" | "dark" | undefined;

/** Host → webview control messages (protocol frames are separate and carry `t`, never `control`). */
export type ToWebview =
  | { readonly control: "command"; readonly command: HostCommand }
  | { readonly control: "theme"; readonly pin: ThemePin }
  | { readonly control: "engine"; readonly status: EngineStatus }
  /** A search hit picked in "Search Open Documents": the tab opens its find bar at it (the same hand-off the palette uses). */
  | { readonly control: "find-hit"; readonly hit: SearchHit };

/** Webview → host control messages. */
export type FromWebview =
  /** The page is loaded and listening: the host may start sending frames. */
  | { readonly control: "ready" }
  | { readonly control: "fullscreen"; readonly on: boolean }
  | { readonly control: "reopen-as-text" }
  | { readonly control: "restart-engine" }
  /** The kind of the document shown (after it opened), for context keys; `undefined` when nothing is open. */
  | { readonly control: "kind"; readonly kind: DocumentKind | undefined }
  /** A document is being opened (true) or has finished (false), so the host can show progress for a slow open. */
  | { readonly control: "opening"; readonly opening: boolean };

/** What the host hands the webview page once, as an inert JSON block in its HTML. */
export interface InitialState {
  /** True when this page was created after the engine restarted. */
  readonly restarted: boolean;
  /** VS Code's display language (`vscode.env.language`), for the message catalog. */
  readonly language: string;
  /** The pinned theme, if the user chose one. */
  readonly pin: ThemePin;
  /** End-to-end runs only: shortens the memory release delay and exposes cache sizes. */
  readonly e2e: { readonly releaseMs: number } | undefined;
}
