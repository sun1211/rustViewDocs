// The mobile engine host with the real TypeScript engine, on Node, over an in-memory device (plan MOB-10, MOB-12, MOB-15): the same
// composition root the app runs on Hermes. Proves boot, open, render, settings, the masked file tokens and the capability data.
import { describe, expect, it } from "vitest";
import { createRemoteViewer, serveViewer } from "@viewdocs/protocol";
import { SETTINGS_KEY, type FontFile } from "@viewdocs/core";
import { createEngineHost } from "../src/engine/host.js";
import type { FileStat, HostIo } from "../src/engine/host-io.js";
import { createDirectPair } from "../src/runtime/direct-transport.js";
import { docx } from "../../../packages/engine-ts/test/fixtures/ooxml.js";

/** An in-memory device: files by path, saved settings, and a record of what the host asked the device to do. */
function fakeDevice(files: Record<string, Uint8Array>, settings: Record<string, string> = {}): HostIo & { readonly saved: Record<string, string>[]; readonly copies: string[]; readonly urls: string[]; readonly picks: (readonly string[])[] } {
  // Records of what the host asked the device to do, for the tests to read back
  // The files map stands in for the app sandbox: a path that is not in it does not exist
  // Settings start as given, so a test can begin from a saved state
  const saved: Record<string, string>[] = [];
  const copies: string[] = [];
  const urls: string[] = [];
  const picks: (readonly string[])[] = [];
  return {
    saved, copies, urls, picks,
    loadSettings: async () => settings,
    saveSettings: async (entries) => { saved.push({ ...entries }); },
    stat: async (path): Promise<FileStat> => {
      const bytes = files[path];
      if (!bytes) throw new Error("ENOENT");
      return { name: path.slice(path.lastIndexOf("/") + 1), size: bytes.byteLength };
    },
    read: async (path) => {
      const bytes = files[path];
      if (!bytes) throw new Error("ENOENT");
      return bytes;
    },
    pick: async () => picks.shift(),
    copyText: async (text) => { copies.push(text); },
    openUrl: async (url) => { urls.push(url); },
    loadFonts: async (): Promise<readonly FontFile[]> => [],
  };
}

const PATH = "/sandbox/imports/Quarterly report.docx";

describe("mobile engine host", () => {
  it("[F-MOB-01] boots core and the real engine, opens a Word file from the sandbox and renders its first page as pixels", async () => {
    // 1. A device with one document, and the host over it
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 120 }) });
    const host = await createEngineHost({ io: device });
    // 2. Open it by path and read the snapshot through the masked viewer
    await host.openPaths([PATH]);
    const snap = await host.viewer.snapshot();
    expect(snap.documents).toHaveLength(1);
    expect(snap.documents[0]?.kind).toBe("word");
    expect(snap.documents[0]?.count).toBeGreaterThan(1);
    // 3. A page is real pixels: straight RGBA, the size asked for
    const doc = snap.documents[0]!;
    const bitmap = await host.viewer.renderPage(doc.id, 0, 1);
    expect(bitmap.width).toBeGreaterThan(100);
    expect(bitmap.rgba.byteLength).toBe(bitmap.width * bitmap.height * 4);
    expect(bitmap.rgba.some((b) => b !== 0)).toBe(true);
  });

  it("[F-MOB-02] the viewer works over the direct transport the UI runtime uses: frames cross it and answers come back, without structuredClone", async () => {
    // The direct pair never clones (Hermes has no structuredClone); a snapshot request and a page render both round-trip
    // Set up what the step below needs
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 30 }) });
    const host = await createEngineHost({ io: device });
    const [serverEnd, clientEnd] = createDirectPair();
    const stop = serveViewer(host.viewer, serverEnd);
    const client = createRemoteViewer(clientEnd);
    await host.openPaths([PATH]);
    const snap = await client.snapshot();
    const bitmap = await client.renderPage(snap.documents[0]!.id, 0, 0.5);
    expect(bitmap.rgba).toBeInstanceOf(Uint8Array);
    client.dispose();
    stop();
  });

  it("[F-MOB-03] settings are read at boot, changes are saved behind the store one at a time, and nothing writes a document", async () => {
    // A device that already has settings; changing the view saves them again
    // (the seed is the real settings file: the store key core reads, with the theme under `view`)
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 5 }) }, { [SETTINGS_KEY]: JSON.stringify({ view: { appTheme: "dark" } }) });
    const host = await createEngineHost({ io: device });
    const before = (await host.viewer.snapshot()).view.appTheme;
    await host.viewer.updateView({ appTheme: "light" });
    await host.flush();
    // The saved theme was read at boot, and the change reached the store
    expect(before).toBe("dark");
    expect(JSON.parse(device.saved.at(-1)?.[SETTINGS_KEY] ?? "{}").view.appTheme).toBe("light");
    // The settings file was written; the document bytes were only ever read
    expect(device.saved.length).toBeGreaterThan(0);
    expect(Object.keys(device.saved.at(-1) ?? {})).not.toContain(PATH);
  });

  it("[F-MOB-04] the UI sees opaque tokens, never sandbox paths: recents carry tokens and an unknown token is refused", async () => {
    // After an open the recents hold the file under a token
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 5 }) });
    const host = await createEngineHost({ io: device });
    await host.openPaths([PATH]);
    const snap = await host.viewer.snapshot();
    const recent = snap.recents[0];
    expect(recent).toBeDefined();
    expect(recent?.sourceId).not.toContain("sandbox");
    expect(JSON.stringify(snap)).not.toContain("/sandbox/");
    // A path the UI invents is not a token
    await expect(host.viewer.openRecent("/sandbox/imports/other.docx")).rejects.toThrow();
    // The token it was given opens the file again
    await host.viewer.openRecent(recent!.sourceId);
  });

  it("[F-MOB-06] releasing memory leaves open documents readable and the host's bitmap cache empty", async () => {
    // Render a page (the cache fills), release as the app does on the system's low-memory signal, render again
    // Set up what the step below needs
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 120 }) });
    const host = await createEngineHost({ io: device });
    await host.openPaths([PATH]);
    const doc = (await host.viewer.snapshot()).documents[0]!;
    await host.viewer.renderPage(doc.id, 0, 1);
    expect(host.stats().renderBytes).toBeGreaterThan(0);
    await host.viewer.releaseMemory("suspend");
    expect(host.stats().renderBytes).toBe(0);
    expect((await host.viewer.renderPage(doc.id, 0, 1)).width).toBeGreaterThan(0);
  });

  it("[F-MOB-07] the mobile platform hides what a phone cannot do: no print, presenter view, system fonts, file watching or windows", async () => {
    // Capabilities come from the platform declaration merged with the engine's; the UI hides "none"
    // Set up what the step below needs
    const device = fakeDevice({});
    const host = await createEngineHost({ io: device });
    const caps = (await host.viewer.snapshot()).capabilities;
    for (const feature of ["print", "slides.presenter", "fonts.system", "file-watch", "multi-window"] as const) expect(caps[feature]).toBe("none");
    expect(caps["text-selection"]).toBe("partial");
    expect(caps["slides.show"]).toBe("full");
    expect(caps["open.word"]).toBe("full");
  });

  it("[F-MOB-09] an end-to-end override of the open limits reaches the engine: a tiny file becomes a large one", async () => {
    // The override is how the Detox suite exercises the size paths without huge files
    const device = fakeDevice({ [PATH]: docx({ paragraphs: 5 }) });
    const host = await createEngineHost({ io: device, limitOverrides: { maxFileBytes: 100 } });
    await host.openPaths([PATH]);
    const snap = await host.viewer.snapshot();
    expect(snap.documents).toHaveLength(0);
    expect(snap.failure?.error.key).toBe("error.limit");
  });
});
