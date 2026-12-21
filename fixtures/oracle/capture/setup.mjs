// The two hooks: one file per distinct content, one manifest line per first sighting
import { createHash } from "node:crypto";
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "vitest";

const out = process.env.VD_CAPTURE;
mkdirSync(join(out, "blobs"), { recursive: true });
const seen = new Set();
const keep = (entry, bytes) => {
  const sha = createHash("sha256").update(bytes).digest("hex");
  const key = `${entry.type}-${sha}-${entry.name ?? ""}-${entry.password ?? ""}`;
  if (seen.has(key)) return;
  seen.add(key);
  writeFileSync(join(out, "blobs", sha), bytes);
  const { currentTestName, testPath } = expect.getState();
  appendFileSync(join(out, "seen.jsonl"), `${JSON.stringify({ ...entry, sha, bytes: bytes.length, test: currentTestName ?? "", file: testPath?.split("/test/")[1] ?? "" })}\n`);
};
globalThis.__capture = (name, bytes, password) => keep({ type: "document", name, ...(password ? { password } : {}) }, bytes);
globalThis.__captureImage = (bytes) => keep({ type: "image" }, bytes);
