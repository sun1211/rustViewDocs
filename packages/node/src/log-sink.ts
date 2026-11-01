// Log sink writing redacted entries to stderr (CLI and development); the desktop app adds a rotating file sink.

import type { LogEntry, LogSink } from "@viewdocs/core";

/** Writes one JSON line per entry at or above `minLevel`. */
export class StderrLogSink implements LogSink {
  private static readonly ORDER = ["debug", "info", "warn", "error"] as const;
  constructor(private readonly minLevel: LogEntry["level"] = "info") {}
  write(entry: LogEntry): void {
    // Entries are already redacted and allow-listed by the core log facade
    if (StderrLogSink.ORDER.indexOf(entry.level) < StderrLogSink.ORDER.indexOf(this.minLevel)) return;
    process.stderr.write(`${JSON.stringify(entry)}\n`);
  }
}
