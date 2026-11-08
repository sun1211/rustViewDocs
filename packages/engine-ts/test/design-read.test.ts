// Reading FigCraft files (F-FIG-01, 02, 03, 14): the zip and the bare JSON, header checks and typed errors, detection by content, screens as pages (top-level
// nodes of every document page, skipped slices and hidden nodes, canvas colour), the outline and the document properties.
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, UnsupportedFormatError, type DesignHandle } from "@viewdocs/core";
import { strToU8, zipSync } from "fflate";
import { at, box, figBytes, figDoc, frame, fig, rect, rgba, solid } from "./fixtures/design.js";
import { engine, openBytes } from "./helpers.js";

/** Opens a document and returns its design handle. */
async function open(bytes: Uint8Array, name = "a.figcraft"): Promise<DesignHandle> {
  const h = await openBytes(name, bytes);
  if (h.kind !== "design") throw new Error(`expected a design document, got ${h.kind}`);
  return h;
}
const small = figDoc([{ children: [frame(0, 0, 100, 80, { name: "Home", fills: [solid(255, 0, 0)] })] }]);

describe("F-FIG-01 opening files", () => {
  it("[F-FIG-01] opens a .figcraft zip and the bare document.json", async () => {
    // The same document two ways: the archive the app saves and the JSON alone
    for (const bytes of [figBytes(small), figBytes(small, { zip: false })]) {
      const h = await open(bytes);
      expect(h.info).toMatchObject({ kind: "design", sourceFormat: "figcraft", encrypted: false, title: "Test design" });
      expect(h.pageCount).toBe(1);
    }
  });

  it("[F-FIG-01] refuses a newer version and data that is not a FigCraft document, with typed errors", async () => {
    // Version 2 is "too new"; a zip without document.json, JSON of another format, a damaged archive and plain text are damaged files
    await expect(openBytes("a.figcraft", figBytes({ ...small, version: 2 }))).rejects.toBeInstanceOf(UnsupportedFormatError);
    const noDoc = zipSync({ "other.txt": strToU8("hello") });
    for (const bytes of [noDoc, strToU8('{"format":"geojson","nodes":{}}'), strToU8('{"format":"figcraft","version":1}'), strToU8("{ not json"), new Uint8Array([0x50, 0x4b, 3, 4, 1, 2, 3, 4])]) {
      await expect(openBytes("a.figcraft", bytes)).rejects.toBeInstanceOf(CorruptDocumentError);
    }
  });
});

describe("F-FIG-02 detection by content", () => {
  it("[F-FIG-02] detects a FigCraft zip by its document.json and bare JSON by its header, whatever the name", async () => {
    // The engine's detect agrees with core's: content wins over the extension
    const e = await engine();
    expect(await e.detect(figBytes(small), "anything.bin")).toEqual({ kind: "design", format: "figcraft", encrypted: false });
    expect(await e.detect(figBytes(small, { zip: false }), "x.json")).toEqual({ kind: "design", format: "figcraft", encrypted: false });
    expect(await e.detect(strToU8('{"format":"geojson"}'), "a.json")).toBeUndefined();
  });
});

describe("F-FIG-03 screens", () => {
  it("[F-FIG-03] makes one page per top-level node of every document page, sized to its box, over the page's canvas colour", async () => {
    // Two document pages, three screens; a slice, a hidden node and an empty node are not screens
    const doc = figDoc([
      { name: "App", background: rgba(10, 20, 30), children: [frame(0, 0, 300, 100, { name: "Wide" }), frame(400, 0, 100, 200, { name: "Tall" }), fig("slice", { transform: at(0, 300), width: 50, height: 50 }), frame(0, 500, 50, 50, { visible: false }), frame(0, 600, 0, 40)] },
      { name: "Specs", background: rgba(255, 255, 255), children: [frame(0, 0, 120, 120, { name: "Card" })] },
    ]);
    const h = await open(figBytes(doc));
    expect(h.pageCount).toBe(3);
    expect(h.pageSize(0)).toEqual({ w: 300, h: 100 });
    expect(h.pageSize(1)).toEqual({ w: 100, h: 200 });
    const b = await h.render({ page: 0, scale: 1 });
    expect([b.width, b.height]).toEqual([300, 100]);
    // The empty frame shows the canvas colour of its page (dark on the first page, white on the second)
    expect([b.rgba[0], b.rgba[1], b.rgba[2]]).toEqual([10, 20, 30]);
    const c = await h.render({ page: 2, scale: 1 });
    expect([c.rgba[0], c.rgba[1], c.rgba[2]]).toEqual([255, 255, 255]);
  });

  it("[F-FIG-03] puts a screen with a position on the canvas at the origin of its page, and finds its bounds under a rotation", async () => {
    // A frame at (1000, 500) rotated a quarter turn: its page is as wide as the frame is tall, and its content lands inside it
    const quarter = [0, 1, -1, 0, 1100, 500];
    const doc = figDoc([{ children: [box("frame", 0, 0, 100, 60, { transform: quarter, fills: [solid(255, 0, 0)] })] }]);
    const h = await open(figBytes(doc));
    expect(h.pageSize(0)).toEqual({ w: 60, h: 100 });
    const b = await h.render({ page: 0, scale: 1 });
    expect([b.rgba[(50 * 60 + 30) * 4], b.rgba[(50 * 60 + 30) * 4 + 1]]).toEqual([255, 0]);
  });
});

describe("F-FIG-14 outline and properties", () => {
  it("[F-FIG-14] lists the document pages with their screens, and reports the document name", async () => {
    // Page entries jump to their first screen, screen entries to their own page
    const doc = figDoc([
      { name: "App", children: [frame(0, 0, 10, 10, { name: "Home" }), frame(20, 0, 10, 10, { name: "Detail" })] },
      { name: "Specs", children: [frame(0, 0, 10, 10, { name: "Card" })] },
    ]);
    // Checks: reports the document name
    const h = await open(figBytes(doc));
    expect(h.outline()).toEqual([
      { title: "App", level: 1, target: { kind: "page", index: 0 }, children: [{ title: "Home", level: 2, target: { kind: "page", index: 0 }, children: [] }, { title: "Detail", level: 2, target: { kind: "page", index: 1 }, children: [] }] },
      { title: "Specs", level: 1, target: { kind: "page", index: 2 }, children: [{ title: "Card", level: 2, target: { kind: "page", index: 2 }, children: [] }] },
    ]);
    expect(h.info.title).toBe("Test design");
    expect(rect(0, 0, 1, 1, solid(0, 0, 0)).type).toBe("rectangle");
  });
});
