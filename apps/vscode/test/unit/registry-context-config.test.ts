import { describe, expect, it } from "vitest";
import { CONTEXT_KEYS, SETTINGS } from "../../src/shared/ids.js";
import { ContextKeys } from "../../src/host/workbench/context-keys.js";
import { ENGINE_DEFAULTS, affectsExtension, boundedNumber, readEngineConfig, readThemePin } from "../../src/host/workbench/configuration.js";
import { SessionRegistry, type SessionRecord } from "../../src/host/editor/session-registry.js";
import { FULLSCREEN_COMMAND, FullscreenController } from "../../src/host/workbench/fullscreen.js";
import { OpenProgress, PROGRESS_DELAY_MS } from "../../src/host/workbench/progress.js";
import { handleClipboard, handleOpenUrl, type EnvLike } from "../../src/host/workbench/links.js";

/** A session record with controls the tests can read. */
function record(id: string, extra: Partial<SessionRecord> = {}): SessionRecord {
  return { id, name: `${id}.docx`, inFlight: () => 0, notify: () => undefined, reveal: () => undefined, active: false, visible: true, kind: undefined, ...extra };
}

describe("session registry", () => {
  it("[F-VSC-15] finds the active tab, counts the visible ones, and reports changes only when something changed", () => {
    // Scenario: two tabs; the second becomes active, then hidden; then one closes
    const registry = new SessionRegistry();
    let changes = 0;
    registry.onDidChange(() => { changes++; });
    registry.add(record("a", { active: true }));
    registry.add(record("b"));
    // Expect: finds the active tab
    expect(registry.active()?.id).toBe("a");
    expect(registry.visibleCount()).toBe(2);
    registry.setViewState("a", { active: false, visible: true });
    registry.setViewState("b", { active: true, visible: true });
    expect(registry.active()?.id).toBe("b");
    // The same state again is not a change
    const before = changes;
    registry.setViewState("b", { active: true, visible: true });
    expect(changes).toBe(before);
    registry.setViewState("b", { active: false, visible: false });
    expect(registry.active()).toBeUndefined();
    expect(registry.visibleCount()).toBe(1);
    registry.setKind("a", "word");
    registry.setKind("a", "word");
    expect(registry.get("a")?.kind).toBe("word");
    registry.remove("a");
    registry.remove("a");
    expect(registry.all().map((r) => r.id)).toEqual(["b"]);
  });

  it("sums the requests in flight over all tabs (the watchdog asks)", () => {
    // Scenario: two tabs with pending requests
    const registry = new SessionRegistry();
    registry.add(record("a", { inFlight: () => 2 }));
    registry.add(record("b", { inFlight: () => 3 }));
    expect(registry.inFlightTotal()).toBe(5);
  });
});

describe("context keys", () => {
  it("[F-VSC-15] sets active, kind and engineStopped from the registry and the engine state, and only when a value changes", () => {
    // Scenario: no editor, then a Word tab becomes active, then slides, then the engine stops
    const calls: [string, string | boolean][] = [];
    const registry = new SessionRegistry();
    const keys = new ContextKeys(async (key, value) => { calls.push([key, value]); }, registry);
    keys.update("idle");
    // Expect: sets active
    expect(calls).toEqual([[CONTEXT_KEYS.active, false], [CONTEXT_KEYS.kind, ""], [CONTEXT_KEYS.engineStopped, false]]);
    keys.update("idle");
    expect(calls).toHaveLength(3);
    registry.add(record("a", { active: true, kind: "word" }));
    keys.update("running");
    expect(calls.slice(3)).toEqual([[CONTEXT_KEYS.active, true], [CONTEXT_KEYS.kind, "word"]]);
    registry.setKind("a", "slides");
    keys.update("stopped");
    expect(calls.slice(5)).toEqual([[CONTEXT_KEYS.kind, "slides"], [CONTEXT_KEYS.engineStopped, true]]);
  });
});

describe("configuration", () => {
  it("[F-VSC-19] reads the engine settings with their defaults, clamps out-of-range values, and falls back on junk", () => {
    // Scenario: defaults, extreme values, and a hand-edited string
    // A configuration reader over a plain object
    const config = (values: Record<string, unknown>) => ({ get: <T,>(key: string): T | undefined => values[key] as T | undefined });
    expect(readEngineConfig(config({}))).toEqual({ memoryLimitMb: 3072, idleStopSeconds: 300, hangTimeoutSeconds: 30 });
    expect(readEngineConfig(config({ [SETTINGS.memoryLimitMb]: 1, [SETTINGS.idleStopSeconds]: 1e9, [SETTINGS.hangTimeoutSeconds]: 1 }))).toEqual({ memoryLimitMb: 256, idleStopSeconds: 86_400, hangTimeoutSeconds: 5 });
    expect(readEngineConfig(config({ [SETTINGS.memoryLimitMb]: "lots", [SETTINGS.idleStopSeconds]: Number.NaN, [SETTINGS.hangTimeoutSeconds]: 12.6 }))).toEqual({ memoryLimitMb: 3072, idleStopSeconds: 300, hangTimeoutSeconds: 13 });
    expect(boundedNumber(0, ENGINE_DEFAULTS.idleStopSeconds)).toBe(0);
  });

  it("[F-VSC-19] the theme setting pins light or dark, and anything else follows VS Code", () => {
    // Scenario: each value of the enum, and an unknown one
    const config = (value: unknown) => ({ get: <T,>(): T | undefined => value as T | undefined });
    // Expect: the theme setting pins light or dark
    expect(readThemePin(config("light"))).toBe("light");
    expect(readThemePin(config("dark"))).toBe("dark");
    expect(readThemePin(config("followVSCode"))).toBeUndefined();
    expect(readThemePin(config(7))).toBeUndefined();
    expect(affectsExtension({ affectsConfiguration: (s) => s === "docViewer" })).toBe(true);
    expect(affectsExtension({ affectsConfiguration: () => false })).toBe(false);
  });
});

describe("full screen and progress", () => {
  it("[F-VSC-21] enters once, leaves only for the tab that entered, restores on tab close, and never leaves a layout it did not change", () => {
    // Scenario: tab a starts a show; tab b asks too; b's 'off' is ignored; a leaves; a second show is closed with its tab
    const ran: string[] = [];
    const fs = new FullscreenController(async (command) => { ran.push(command); });
    fs.set("a", true);
    fs.set("b", true);
    fs.set("b", false);
    // Expect: enters once
    expect(ran).toEqual([FULLSCREEN_COMMAND]);
    expect(fs.active).toBe(true);
    fs.set("a", false);
    expect(ran).toEqual([FULLSCREEN_COMMAND, FULLSCREEN_COMMAND]);
    expect(fs.active).toBe(false);
    fs.set("a", false);
    expect(ran).toHaveLength(2);
    // A tab that closes while in full screen must leave it
    fs.set("c", true);
    fs.release("c");
    expect(ran).toHaveLength(4);
    expect(fs.active).toBe(false);
  });

  it("[F-VSC-14] progress shows only for an open longer than the delay, ends with the open, and is cancelled by a quick one", async () => {
    // Scenario: a quick open (no progress), a slow open (progress until it ends), and a tab closed mid-open
    const timers = new Map<number, () => void>();
    let id = 0;
    const shown: { settled: boolean }[] = [];
    const progress = new OpenProgress({
      show: (task) => { const entry = { settled: false }; shown.push(entry); void task.then(() => { entry.settled = true; }); },
      setTimeout: (run) => { timers.set(++id, run); return id; },
      clearTimeout: (h) => { timers.delete(h as number); },
    });
    progress.opening("quick", true);
    progress.opening("quick", false);
    for (const run of [...timers.values()]) run();
    // Expect: progress shows only for an open longer than the delay
    expect(shown).toHaveLength(0);
    // The slow open starts the counting
    progress.opening("slow", true);
    progress.opening("slow", true);
    expect(progress.pending).toBe(1);
    for (const run of [...timers.values()]) run();
    expect(shown).toHaveLength(1);
    progress.opening("slow", false);
    await Promise.resolve();
    // Expect: ends with the open
    expect(shown[0]?.settled).toBe(true);
    expect(progress.pending).toBe(0);
    progress.opening("gone", true);
    progress.end("gone");
    expect(progress.pending).toBe(0);
    expect(PROGRESS_DELAY_MS).toBe(500);
  });
});

describe("links and clipboard", () => {
  /** An environment that records what it was asked to do. */
  function env() {
    const opened: string[] = [];
    const clipboard: string[] = [];
    // The environment records the links opened and the text put on the clipboard
    const impl: EnvLike = { openExternal: async (url) => { opened.push(url); return true; }, writeClipboard: async (text) => { clipboard.push(text); } };
    return { impl, opened, clipboard };
  }

  it("[F-VSC-18] opens http, https and mailto links, and drops anything else (file, javascript, data, no scheme) even if the worker sent it", () => {
    // Scenario: core already ran the policy; the host checks again
    const e = env();
    expect(handleOpenUrl(e.impl, "https://example.com/a")).toBe(true);
    expect(handleOpenUrl(e.impl, "mailto:team@example.com")).toBe(true);
    for (const blocked of ["javascript:alert(1)", "file:///etc/passwd", "data:text/html,x", "vscode://file/x", "no-scheme", "java\tscript:alert(1)", "#anchor"]) expect(handleOpenUrl(e.impl, blocked), blocked).toBe(false);
    expect(e.opened).toEqual(["https://example.com/a", "mailto:team@example.com"]);
  });

  it("[F-VSC-18] copied text reaches the clipboard as it is", () => {
    // Scenario: the selection the user copied
    const e = env();
    handleClipboard(e.impl, "line one\nline two");
    expect(e.clipboard).toEqual(["line one\nline two"]);
  });
});
