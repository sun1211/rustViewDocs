// Logs of the extension (plan VS1-05, convention §13): the output channel "Doc Viewer", fed by the worker's already-redacted entries and
// by the host's own warnings. The host never logs a path, URI, file name or document text; a context that carries one is rejected.
import type { LogEntry, LogSink } from "@viewdocs/core/interfaces";
import { createLog, redact, type Log, type LogContext } from "@viewdocs/core/log";

/** The part of `vscode.LogOutputChannel` the logs need. */
export interface LogChannelLike {
  trace(message: string): void;
  debug(message: string): void;
  info(message: string): void;
  warn(message: string): void;
  error(message: string): void;
  show(preserveFocus?: boolean): void;
  dispose(): void;
}

/** The host's logging: a core `Log` over the channel, the sink the worker's entries go to, and the lines kept for tests. */
export interface HostLogging {
  /** Logs from the host itself (allow-listed context, guarded against paths and URIs). */
  readonly log: Log;
  /** Where the worker's entries are written. */
  readonly sink: LogSink;
  /** Reveals the channel (the "Show Logs" command). */
  show(): void;
  /** The most recent lines written, newest last (a bounded ring; tests and the E2E probes read it). */
  recent(): readonly string[];
  dispose(): void;
}

/** Most lines kept in memory for `recent`. */
const KEEP_LINES = 500;

/** One line for the channel: the scope, the (redacted) message and the flat context. */
export function formatEntry(entry: LogEntry): string {
  // Entries are already redacted and allow-listed by the core log facade; only the shape is decided here
  const context = Object.keys(entry.context).length > 0 ? ` ${JSON.stringify(entry.context)}` : "";
  return `[${entry.scope}] ${entry.message}${context}`;
}

/** What `guardContext` found: the context that is safe to log and the names of the keys that were refused. */
export interface GuardedContext {
  readonly context: LogContext;
  readonly rejected: readonly string[];
}

/**
 * Keeps only flat primitive values that carry no path, URI, URL or e-mail. Anything else (an object such as a `Uri`, a string that
 * looks like a path) is refused by name, so the host cannot log what the convention forbids even by mistake.
 */
export function guardContext(context: Readonly<Record<string, unknown>> | undefined): GuardedContext {
  // 1. Walk the keys; a value passes only if it is a number, a boolean, or a string that redaction leaves unchanged
  const safe: Record<string, string | number | boolean> = {};
  const rejected: string[] = [];
  for (const [key, value] of Object.entries(context ?? {})) {
    if (typeof value === "number" || typeof value === "boolean") { safe[key] = value; continue; }
    // 2. A string that redaction would change contains a path, URL or e-mail: refused, not "cleaned", so the mistake is visible
    if (typeof value === "string" && redact(value) === value) { safe[key] = value; continue; }
    rejected.push(key);
  }
  return { context: safe as LogContext, rejected };
}

/** Creates the logging over an output channel. */
export function createHostLogging(channel: LogChannelLike, now: () => number = Date.now): HostLogging {
  const lines: string[] = [];
  const write = (entry: LogEntry): void => {
    // 1. Keep a bounded ring of lines for tests, then write to the channel at the entry's level
    const line = formatEntry(entry);
    lines.push(line);
    if (lines.length > KEEP_LINES) lines.splice(0, lines.length - KEEP_LINES);
    channel[entry.level](line);
  };
  const sink: LogSink = { write };
  const core = createLog([sink], "host", now);
  // 2. The host's own log checks every context before core's allow-list sees it
  const guarded = (level: "debug" | "info" | "warn" | "error") => (message: string, context?: Readonly<Record<string, unknown>>): void => {
    const { context: safe, rejected } = guardContext(context);
    core[level](message, safe);
    // A refused key is reported once, by name only, so the mistake can be found without leaking its value
    if (rejected.length > 0) core.warn("log context refused", { count: rejected.length, step: rejected.join(",") });
  };
  const log: Log = { debug: guarded("debug"), info: guarded("info"), warn: guarded("warn"), error: guarded("error") };
  return { log, sink, show: () => { channel.show(true); }, recent: () => lines, dispose: () => { channel.dispose(); } };
}
