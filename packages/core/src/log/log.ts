// Log facade (convention §13): log.info(message, context) with an allow-listed flat context.
// No module-level state: create a Log with its sinks and pass it to services.

import type { LogEntry, LogLevel, LogSink } from "../interfaces/platform.js";
import { redact } from "./redact.js";

/** Context keys that may be logged; anything else is dropped (document text, names, queries, URLs…). */
export const LOG_CONTEXT_KEYS = [
  "docId", "kind", "step", "ms", "bytes", "pages", "slides", "sheets", "width", "height", "errorKind", "platform",
  "appVersion", "engineApiVersion", "format", "count", "scale",
] as const;
/** An allowed context key. */
export type LogContextKey = (typeof LOG_CONTEXT_KEYS)[number];
/** Flat log context. */
export type LogContext = Partial<Record<LogContextKey, string | number | boolean>>;

/** The logging API handed to services. */
export interface Log {
  debug(message: string, context?: LogContext): void;
  info(message: string, context?: LogContext): void;
  warn(message: string, context?: LogContext): void;
  error(message: string, context?: LogContext): void;
}

/** Creates a log writing to the given sinks; `scope` prefixes every message. */
export function createLog(sinks: readonly LogSink[], scope: string, now: () => number = () => 0): Log {
  const allowed = new Set<string>(LOG_CONTEXT_KEYS);
  const write = (level: LogLevel, message: string, context?: LogContext): void => {
    // Keep only allow-listed keys with primitive values
    const clean: Record<string, string | number | boolean> = {};
    for (const [k, v] of Object.entries(context ?? {})) if (allowed.has(k) && v !== undefined) clean[k] = typeof v === "string" ? redact(v) : v;
    // Redact the message itself before any sink sees it
    const entry: LogEntry = { level, scope, message: redact(message), context: clean, time: now() };
    for (const s of sinks) s.write(entry);
  };
  return {
    debug: (m, c) => write("debug", m, c),
    info: (m, c) => write("info", m, c),
    warn: (m, c) => write("warn", m, c),
    error: (m, c) => write("error", m, c),
  };
}

/** A log that discards everything (default for services created without sinks). */
export const silentLog: Log = { debug() {}, info() {}, warn() {}, error() {} };
