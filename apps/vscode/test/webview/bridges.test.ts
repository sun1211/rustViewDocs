// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { hostCommandNames } from "@viewdocs/ui-dom";
import { SESSION_COMMANDS } from "../../src/shared/ids.js";
import { SESSION_COMMAND_MAP } from "../../src/shared/session-commands.js";
import { createCommandBus, createHostBridge, createHostChannel, isToWebviewMessage, type MessageSource } from "../../src/webview/host-bridge.js";
import { HIGH_CONTRAST_CLASS, resolveVsCodeTheme, themeFromClasses, watchBodyTheme } from "../../src/webview/theme-bridge.js";
import { parseSavedView } from "../../src/webview/view-state.js";

/** A message source the test fires events into, and an API that records what the page posts. */
function fakePage() {
  // The page's message listeners, which the test fires like the host's postMessage would
  const listeners = new Set<(event: { readonly data: unknown }) => void>();
  const posted: unknown[] = [];
  // A message source with the two methods the channel uses
  const source: MessageSource = {
    addEventListener: (_type, l) => { listeners.add(l); },
    removeEventListener: (_type, l) => { listeners.delete(l); },
  };
  return { source, api: { postMessage: (m: unknown) => { posted.push(m); } }, posted, fromHost: (data: unknown) => { for (const l of [...listeners]) l({ data }); } };
}

describe("theme bridge", () => {
  it("[F-VSC-09] maps VS Code's body classes to light or dark, with high contrast as a flag on top", () => {
    // Scenario: the four theme kinds VS Code names, an unknown one, and no class at all
    // Expect: maps VS Code's body classes to light or dark
    expect(themeFromClasses(["vscode-light"])).toEqual({ theme: "light", highContrast: false });
    expect(themeFromClasses(["vscode-dark"])).toEqual({ theme: "dark", highContrast: false });
    expect(themeFromClasses(["vscode-high-contrast"])).toEqual({ theme: "dark", highContrast: true });
    expect(themeFromClasses(["vscode-high-contrast", "vscode-high-contrast-light"])).toEqual({ theme: "light", highContrast: true });
    expect(themeFromClasses(["vscode-high-contrast-light"])).toEqual({ theme: "light", highContrast: true });
    expect(themeFromClasses(["something-else"])).toEqual({ theme: "light", highContrast: false });
    expect(themeFromClasses([])).toEqual({ theme: "light", highContrast: false });
  });

  it("[F-VSC-09] a pinned theme wins over VS Code's, and following is the default", () => {
    // Scenario: dark VS Code with each pin
    const dark = { theme: "dark" as const, highContrast: false };
    expect(resolveVsCodeTheme(dark, undefined)).toBe("dark");
    expect(resolveVsCodeTheme(dark, "light")).toBe("light");
    expect(resolveVsCodeTheme({ theme: "light", highContrast: false }, "dark")).toBe("dark");
  });

  it("[F-VSC-09] watches the body: a class change tells the listener once, and the high-contrast class follows", async () => {
    // Scenario: VS Code switches from light to dark, then to high contrast
    document.body.className = "vscode-light";
    const watcher = watchBodyTheme(document.body);
    const seen: string[] = [];
    const stop = watcher.subscribe((reading) => seen.push(`${reading.theme}${reading.highContrast ? "+hc" : ""}`));
    document.body.className = "vscode-dark";
    await new Promise((r) => setTimeout(r, 10));
    document.body.className = "vscode-high-contrast";
    await new Promise((r) => setTimeout(r, 10));
    // Expect: watches the body: a class change tells the listener once
    expect(seen).toEqual(["dark", "dark+hc"]);
    expect(document.body.classList.contains(HIGH_CONTRAST_CLASS)).toBe(true);
    // An unrelated class change is not a theme change
    document.body.classList.add("other");
    await new Promise((r) => setTimeout(r, 10));
    expect(seen).toHaveLength(2);
    stop();
    document.body.className = "vscode-light";
    await new Promise((r) => setTimeout(r, 10));
    expect(seen).toHaveLength(2);
    document.body.className = "";
  });
});

describe("host bridge", () => {
  it("[F-VSC-01] the channel carries frames through its transport and control messages through its own pipe, and ignores strangers", () => {
    // Scenario: send a frame and a control message; receive a frame, a command, a theme, junk
    const page = fakePage();
    const channel = createHostChannel(page.api, page.source);
    const frames: unknown[] = [];
    channel.createTransport().onMessage((f) => frames.push(f));
    const controls: unknown[] = [];
    channel.onControl((m) => controls.push(m));
    channel.createTransport().send({ t: "req", id: 1, method: "snapshot", args: [] });
    channel.send({ control: "ready" });
    // Expect: the channel carries frames through its transport
    expect(page.posted).toEqual([{ t: "req", id: 1, method: "snapshot", args: [] }, { control: "ready" }]);
    page.fromHost({ t: "evt", name: "snapshot", data: {} });
    page.fromHost({ control: "command", command: "zoom-in" });
    page.fromHost({ control: "theme", pin: "dark" });
    // Invalid payloads and foreign messages never reach the app
    page.fromHost({ control: "command", command: "rm -rf" });
    page.fromHost({ control: "command", command: "constructor" });
    page.fromHost({ control: "theme", pin: "purple" });
    page.fromHost({ control: "engine", status: "exploded" });
    page.fromHost({ whatever: 1 });
    page.fromHost("hello");
    expect(frames).toHaveLength(1);
    expect(controls).toEqual([{ control: "command", command: "zoom-in" }, { control: "theme", pin: "dark" }]);
    expect(isToWebviewMessage({ control: "find-hit", hit: {} })).toBe(true);
    expect(isToWebviewMessage({ control: "find-hit" })).toBe(false);
    expect(isToWebviewMessage({ control: "engine", status: "restarted" })).toBe(true);
  });

  it("[F-VSC-21] full screen goes to the host once per change, and toggle follows the state the page asked for", () => {
    // Scenario: the slide show asks to enter, asks again, leaves; the toggle key flips it
    const page = fakePage();
    const bridge = createHostBridge({ channel: createHostChannel(page.api, page.source), initial: { restarted: false, e2e: undefined }, theme: "light", restorePage: undefined });
    bridge.setFullscreen(true);
    bridge.setFullscreen(true);
    bridge.setFullscreen(false);
    bridge.toggleFullscreen();
    bridge.toggleFullscreen();
    // Expect: full screen goes to the host once per change
    expect(page.posted).toEqual([{ control: "fullscreen", on: true }, { control: "fullscreen", on: false }, { control: "fullscreen", on: true }, { control: "fullscreen", on: false }]);
  });

  it("[F-VSC-10] the bridge is an embedded shell: no dropped files, no title, the host's theme, 'reopen as text' through the host, the memory delay of an E2E run", async () => {
    // Scenario: every field the embedded shell reads
    const page = fakePage();
    const stats = vi.fn();
    const bridge = createHostBridge({ channel: createHostChannel(page.api, page.source), initial: { restarted: true, e2e: { releaseMs: 1500 } }, theme: "dark", restorePage: 4, exposeStats: stats });
    expect(bridge).toMatchObject({ shell: "embedded", theme: "dark", canFullscreen: true, restarted: true, restorePage: 4, memoryReleaseDelayMs: 1500 });
    expect(await bridge.resolveDroppedFiles([])).toEqual([]);
    expect(bridge.setTitle?.("x")).toBeUndefined();
    bridge.reopenAsText?.();
    expect(page.posted).toEqual([{ control: "reopen-as-text" }]);
    expect(bridge.exposeStats).toBe(stats);
    // Without an E2E run there is no delay override and no stats hook
    const plain = createHostBridge({ channel: createHostChannel(page.api, page.source), initial: { restarted: false, e2e: undefined }, theme: "light", restorePage: undefined });
    expect(plain.memoryReleaseDelayMs).toBeUndefined();
    expect(plain.exposeStats).toBeUndefined();
  });

  it("[F-VSC-15] the command bus delivers the host's commands, and every session command maps to a command the app knows", () => {
    // Scenario: the host sends a command; the map is compared with ui-dom's own list
    const page = fakePage();
    const channel = createHostChannel(page.api, page.source);
    const received: string[] = [];
    const stop = createCommandBus(channel)((c) => received.push(c));
    page.fromHost({ control: "command", command: "search" });
    page.fromHost({ control: "theme", pin: "light" });
    stop();
    page.fromHost({ control: "command", command: "zoom-in" });
    // Expect: the command bus delivers the host's commands
    expect(received).toEqual(["search"]);
    const known = new Set(hostCommandNames());
    for (const name of SESSION_COMMANDS) expect(known.has(SESSION_COMMAND_MAP[name]), name).toBe(true);
    expect(Object.keys(SESSION_COMMAND_MAP).sort()).toEqual([...SESSION_COMMANDS].sort());
  });
});

describe("view state", () => {
  it("[F-VSC-11] accepts a saved view with its four fields in range, and refuses anything else", () => {
    // Scenario: a good state, then each way a stale or hand-edited state can be wrong
    expect(parseSavedView({ page: 4, zoom: 1.5, fit: "none", sheet: 1 })).toEqual({ page: 4, zoom: 1.5, fit: "none", sheet: 1 });
    for (const bad of [undefined, 5, "x", {}, { page: -1, zoom: 1, fit: "none", sheet: 0 }, { page: 1.5, zoom: 1, fit: "none", sheet: 0 }, { page: 1, zoom: 0, fit: "none", sheet: 0 }, { page: 1, zoom: Number.NaN, fit: "none", sheet: 0 }, { page: 1, zoom: 1, fit: "huge", sheet: 0 }, { page: 1, zoom: 1, fit: "page", sheet: -2 }]) expect(parseSavedView(bad)).toBeUndefined();
  });
});
