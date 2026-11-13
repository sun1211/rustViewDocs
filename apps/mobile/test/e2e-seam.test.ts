// The end-to-end seam's pure parts (plan MOB-33): the command channel and the controller. They are unit-tested here because the
// Detox suite can only show that they work together, not why a command failed.
import { describe, expect, it } from "vitest";
import { executeCommand, formatResult, parseCommand, type CommandEnv } from "../src/e2e/commands.js";
import { E2EController } from "../src/e2e/controller.js";

/** An env that records the calls it gets. */
function recordingEnv(): CommandEnv & { readonly calls: string[] } {
  // Every env call appends a short description, so a test reads what the command did
  // `read` answers a value derived from its key, so the answer format is checked without an app
  const calls: string[] = [];
  return {
    calls,
    reset: async () => { calls.push("reset"); },
    openFixtures: async (names) => { calls.push(`open:${names.join(",")}`); },
    queuePick: async (names) => { calls.push(`pick:${names.join(",")}`); },
    setLimits: async (limits) => { calls.push(`limits:${JSON.stringify(limits)}`); },
    crash: async () => { calls.push("crash"); },
    probe: async () => true,
    memoryWarning: async () => { calls.push("memwarn"); },
    read: async (key) => `v-${key}`,
  };
}

describe("e2e commands", () => {
  it("[F-MOB-10] parses plain JSON and the hex form the driver sends (iOS turns typed quotes into curly ones)", () => {
    // 1. Plain JSON
    expect(parseCommand('{"id":"1","cmd":"reset"}')).toEqual({ id: "1", cmd: "reset" });
    // 2. The hex form carries file names with apostrophes and quotes unharmed
    const json = JSON.stringify({ id: "2", cmd: "open", names: ["It's a “file”.docx"] });
    const hex = `hex:${Buffer.from(json, "utf8").toString("hex")}`;
    expect(parseCommand(hex)).toEqual({ id: "2", cmd: "open", names: ["It's a “file”.docx"] });
  });

  it("[F-MOB-10] rejects what is not a command, with a readable reason", () => {
    // Each malformed input has its own message
    expect(() => parseCommand("[]")).toThrow("command must be a JSON object");
    expect(() => parseCommand('{"cmd":"reset"}')).toThrow("command needs a string id");
    expect(() => parseCommand('{"id":"1"}')).toThrow("command needs a cmd");
    expect(() => parseCommand("hex:zz")).toThrow("hex command is malformed");
  });

  it("[F-MOB-11] executes each command against the app and answers with its own id so a stale answer is never mistaken for it", async () => {
    // Set up what the step below needs
    const env = recordingEnv();
    expect(await executeCommand(env, { id: "1", cmd: "reset" })).toBe("ok");
    expect(await executeCommand(env, { id: "2", cmd: "open", names: ["report"] })).toBe("ok");
    expect(await executeCommand(env, { id: "3", cmd: "limits", limits: { softFileBytes: 10 } })).toBe("ok");
    // Check the outcome
    expect(await executeCommand(env, { id: "4", cmd: "probe" })).toBe("true");
    expect(await executeCommand(env, { id: "5", cmd: "read", key: "docs" })).toBe("docs=v-docs");
    expect(env.calls).toEqual(["reset", "open:report", 'limits:{"softFileBytes":10}']);
    expect(formatResult("5", { ok: true, value: "x" })).toBe("5|x");
    expect(formatResult("5", { ok: false, error: "boom" })).toBe("5|error:boom");
  });
});

describe("e2e controller", () => {
  it("[F-MOB-12] queues picker answers in order and cancels when none is queued (system UI cannot be driven)", () => {
    // Set up what the step below needs
    // Set up what the step below needs
    const c = new E2EController();
    expect(c.nextPick()).toBeUndefined();
    c.queuePick(["/a"]);
    c.queuePick(["/b", "/c"]);
    expect(c.nextPick()).toEqual(["/a"]);
    expect(c.nextPick()).toEqual(["/b", "/c"]);
    expect(c.nextPick()).toBeUndefined();
  });

  it("[F-MOB-12] records the links and clipboard text the app handed to the system, and forgets everything on reset", () => {
    // Set up what the step below needs
    const c = new E2EController();
    expect(c.lastUrl()).toBe("none");
    c.recordUrl("https://a.example");
    c.recordUrl("https://b.example");
    c.recordCopy("copied text");
    c.setLimits({ softFileBytes: 5 });
    expect(c.lastUrl()).toBe("https://b.example");
    expect(c.urlCount()).toBe(2);
    // Check the outcome
    expect(c.lastCopy()).toBe("copied text");
    expect(c.limits()).toEqual({ softFileBytes: 5 });
    c.reset();
    expect(c.urlCount()).toBe(0);
    expect(c.lastCopy()).toBe("none");
    expect(c.limits()).toBeUndefined();
  });
});
