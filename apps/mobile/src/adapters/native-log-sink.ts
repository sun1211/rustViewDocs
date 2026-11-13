// The platform log adapter (ADR 0011 §9): the one place in the app allowed to call `console`. Core's log facade has already redacted the
// message and kept only allow-listed context keys, so what arrives here holds no document text and no paths.
import type { LogEntry, LogSink } from "@viewdocs/core";

/** Severity order, to drop what is below the minimum. */
const ORDER = ["debug", "info", "warn", "error"] as const;

/** Writes one JSON line per entry at or above `minLevel` to the system log. */
export class NativeLogSink implements LogSink {
  /** Entries below `minLevel` are dropped (debug and info stay out of release logs). */
  constructor(private readonly minLevel: LogEntry["level"] = "warn") {}

  /** Writes an entry. */
  write(entry: LogEntry): void {
    // 1. Severity filter
    if (ORDER.indexOf(entry.level) < ORDER.indexOf(this.minLevel)) return;
    // 2. One line per entry, on the console method that matches its level, so the system log keeps the severity
    const line = JSON.stringify(entry);
    if (entry.level === "error") console.error(line);
    else if (entry.level === "warn") console.warn(line);
    else console.info(line);
  }
}
