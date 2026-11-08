// Reading Figma `.fig` files (F-FIG-18, ADR 0024): the zip and the bare canvas, deflate and zstd chunks, the kiwi decoder, the info of the document, and typed errors
// for damaged, hostile and foreign data. Files are built by `fixtures/figma.ts`; none is exported by Figma.
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, LimitError, UnsupportedFormatError, type DesignHandle } from "@viewdocs/core";
import { zipSync, strToU8 } from "fflate";
import { decodeMessage, decodeSchema } from "../src/design/figma/kiwi.js";
import { boxed, canvasBytes, figZip, messageBytes, msg, node, oneCanvas, schemaBytes, solid, type FDef } from "./fixtures/figma.js";
import { engine, LIMITS, openBytes } from "./helpers.js";

/** Opens bytes and returns the design handle. */
async function open(bytes: Uint8Array, name = "a.fig"): Promise<DesignHandle> {
  const h = await openBytes(name, bytes);
  if (h.kind !== "design") throw new Error(`expected a design document, got ${h.kind}`);
  return h;
}
const one = oneCanvas([boxed(10, 1, "FRAME", 0, 0, 100, 80, { name: "Home", fillPaints: [solid(255, 0, 0)] })]);

describe("F-FIG-18 opening Figma files", () => {
  it("[F-FIG-18] opens a .fig archive with deflate chunks, and with zstd chunks", async () => {
    // The same document packed both ways opens to one screen named by meta.json
    for (const zstd of [false, true]) {
      const h = await open(figZip(one, { zstd, name: "My file" }));
      expect(h.info).toMatchObject({ kind: "design", sourceFormat: "fig", encrypted: false, title: "My file" });
      expect(h.pageCount).toBe(1);
      expect(h.pageSize(0)).toEqual({ w: 100, h: 80 });
    }
  });

  it("[F-FIG-18] opens a bare canvas, and finds the content under any name", async () => {
    // The clipboard's canvas has no archive around it; a Figma archive under a .docx name is still found by its content
    expect((await open(canvasBytes(one))).pageCount).toBe(1);
    expect((await open(figZip(one), "report.docx")).pageCount).toBe(1);
  });

  it("[F-FIG-18] refuses a FigJam whiteboard and a canvas with no schema or message, with typed errors", async () => {
    // A whiteboard is another product's file; a canvas with one chunk is damaged
    await expect(openBytes("a.fig", canvasBytes(one, { magic: "fig-jam." }))).rejects.toBeInstanceOf(UnsupportedFormatError);
    const head = canvasBytes(one).subarray(0, 12);
    await expect(openBytes("a.fig", head)).rejects.toBeInstanceOf(CorruptDocumentError);
    // A chunk that claims more bytes than the file has, and an archive without canvas.fig
    const cut = canvasBytes(one).subarray(0, 40);
    await expect(openBytes("a.fig", cut)).rejects.toBeInstanceOf(CorruptDocumentError);
    await expect(openBytes("a.fig", zipSync({ "meta.json": strToU8("{}") }))).rejects.toBeInstanceOf(Error);
  });

  it("[F-FIG-18] reports garbage chunks, a hostile schema and a message that lies about its arrays as damaged", async () => {
    // Chunks that are neither zstd nor deflate; a schema with a million definitions; an array count beyond the data
    const bad = (schema: Uint8Array, raw: Uint8Array): Uint8Array => canvasBytes(one, { schema, raw });
    await expect(openBytes("a.fig", bad(Uint8Array.from([1, 2, 3, 4, 5]), messageBytes(one)))).rejects.toBeInstanceOf(CorruptDocumentError);
    await expect(openBytes("a.fig", bad(Uint8Array.from([0xff, 0xff, 0x3f]), messageBytes(one)))).rejects.toBeInstanceOf(CorruptDocumentError);
    await expect(openBytes("a.fig", bad(schemaBytes(), Uint8Array.from([2, 0xff, 0xff, 0xff, 0x07])))).rejects.toBeInstanceOf(CorruptDocumentError);
  });

  it("[F-FIG-18] stops a chunk that inflates past the part limit", async () => {
    // A message with a large zero blob is refused under a small part limit, before any of it is decoded
    const big = msg([node(0, undefined, "DOCUMENT")], [new Uint8Array(100_000)]);
    const e = await engine();
    await expect(e.open({ name: "a.fig", bytes: figZip(big), limits: { ...LIMITS, maxPartBytes: 20_000 } })).rejects.toBeInstanceOf(LimitError);
  });
});

describe("F-FIG-18 the kiwi decoder", () => {
  it("[F-FIG-18] decodes integers, floats, strings, enums, structs, arrays and bytes as the writer wrote them", () => {
    // A message with every field kind: negative ints, fractions, an enum by name, nested structs, a byte array
    const bytes = messageBytes(msg([node(7, 3, "TEXT", { name: "héllo", opacity: 0.25, fontSize: -1.5, size: { x: 12, y: 0 }, textData: { characters: "ab", characterStyleIDs: [0, 5, 300] } })], [Uint8Array.from([9, 8, 7])]));
    const m = decodeMessage(decodeSchema(schemaBytes()), "Message", bytes, 1e6) as { type: string; nodeChanges: Record<string, unknown>[]; blobs: { bytes: Uint8Array }[] };
    const n = m.nodeChanges[0];
    expect(m.type).toBe("NODE_CHANGES");
    expect(n).toMatchObject({ guid: { sessionID: 1, localID: 7 }, type: "TEXT", name: "héllo", opacity: 0.25, fontSize: -1.5, size: { x: 12, y: 0 }, textData: { characters: "ab", characterStyleIDs: [0, 5, 300] } });
    expect([...m.blobs[0]!.bytes]).toEqual([9, 8, 7]);
  });

  it("[F-FIG-18] skips fields the caller does not keep without building them", () => {
    // `keep` drops the name and the transform; what stays is intact
    const bytes = messageBytes(msg([boxed(7, 3, "FRAME", 5, 6, 10, 20, { name: "gone" })]));
    const m = decodeMessage(decodeSchema(schemaBytes()), "Message", bytes, 1e6, (def, field) => !(def === "NodeChange" && (field === "name" || field === "transform"))) as { nodeChanges: Record<string, unknown>[] };
    const n = m.nodeChanges[0]!;
    expect(n["name"]).toBeUndefined();
    expect(n["transform"]).toBeUndefined();
    expect(n["size"]).toEqual({ x: 10, y: 20 });
  });

  it("[F-FIG-18] keeps a field named __proto__ as plain data, and refuses messages past the value budget", () => {
    // A schema may name a field anything: it must not touch the prototype chain
    const defs: FDef[] = [{ name: "Message", kind: "message", fields: [{ name: "__proto__", type: "uint" }, { name: "list", type: "uint", array: true }] }];
    const schema = decodeSchema(schemaBytes(defs));
    const m = decodeMessage(schema, "Message", Uint8Array.from([1, 5, 2, 3, 1, 2, 3, 0]), 1000);
    expect(Object.getPrototypeOf(m)).toBe(Object.prototype);
    expect(Object.keys(m)).toEqual(["__proto__", "list"]);
    expect(Object.getOwnPropertyDescriptor(m, "__proto__")?.value).toBe(5);
    expect(({} as Record<string, unknown>)["list"]).toBeUndefined();
    // The same message with a budget of two values is too big
    expect(() => decodeMessage(schema, "Message", Uint8Array.from([1, 5, 2, 3, 1, 2, 3, 0]), 2)).toThrow(CorruptDocumentError);
  });
});
