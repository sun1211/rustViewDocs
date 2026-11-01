// Log facade. Never log document content or file paths; use redact() for names.

export type LogLevel = "debug" | "info" | "warn" | "error";
export interface LogSink { write(level: LogLevel, scope: string, message: string): void }

let sink: LogSink = { write() {} };
export function setLogSink(s: LogSink): void { sink = s; }

export function redact(name: string): string {
  const dot = name.lastIndexOf(".");
  return `<file>${dot >= 0 ? name.slice(dot) : ""}`;
}

export function createLogger(scope: string) {
  // Scoped helpers so call sites stay one-liners; messages must never contain document content
  return {
    debug: (m: string) => sink.write("debug", scope, m),
    info: (m: string) => sink.write("info", scope, m),
    warn: (m: string) => sink.write("warn", scope, m),
    error: (m: string) => sink.write("error", scope, m),
  };
}
