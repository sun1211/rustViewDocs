import { describe, expect, it } from "vitest";
import { CancelledError, LimitError, NeedsPasswordError, UnsupportedFormatError, describeError, isCancelled } from "../../src/errors/index.js";
import { createLog, redact, redactFileName } from "../../src/log/index.js";
import type { LogEntry } from "../../src/interfaces/platform.js";

describe("errors and log", () => {
  it("[F-CORE-13] describes errors as i18n keys with parameters, never raw text", () => {
    // Typed errors map to catalog keys; unknown errors never expose their message
    expect(describeError(new LimitError("maxFileBytes", 10, 5))).toEqual({ key: "error.limit", params: { limit: "maxFileBytes", max: 5 } });
    expect(describeError(new UnsupportedFormatError("ppt", true)).key).toBe("error.legacy-format");
    expect(describeError(new NeedsPasswordError()).key).toBe("error.needs-password");
    expect(describeError(new Error("/Users/x/secret.docx failed"))).toEqual({ key: "error.unknown", params: {} });
    expect(isCancelled(new CancelledError())).toBe(true);
  });
  it("[F-CORE-14] logs only allow-listed context and redacts paths, URLs and e-mails", () => {
    const entries: LogEntry[] = [];
    // A sink that collects entries
    const log = createLog([{ write: (e) => entries.push(e) }], "test");
    // Free text is redacted and context keys outside the allow-list (title) are dropped
    log.info("opened /Users/ann/q3.docx from https://x.y/z by ann@x.y", { docId: "d1", bytes: 10, ...({ title: "Secret plan" } as object) });
    expect(entries[0]!.message).toBe("opened <path> from <url> by <email>");
    expect(entries[0]!.context).toEqual({ docId: "d1", bytes: 10 });
    // Windows paths are redacted too; file names keep only the extension
    expect(redact("C:\\Users\\a\\b.xlsx")).toBe("<path>");
    expect(redactFileName("Budget 2026.XLSX")).toBe("<file>.xlsx");
  });
});
