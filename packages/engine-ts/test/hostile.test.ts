import { describe, expect, it } from "vitest";
import { strToU8, zipSync } from "fflate";
import { createEngine } from "../src/index.js";
import { parseXml } from "../src/xml.js";
import { docx, xlsx, zip } from "./fixtures.js";

const engine = createEngine();
const open = (name: string, bytes: Uint8Array, limits?: object) => engine.open({ name, bytes, limits });

describe("hostile input", () => {
  it("rejects a deeply nested XML bomb without overflowing the stack", () => {
    const deep = "<a>".repeat(100_000);
    expect(() => parseXml(deep)).toThrow(/safety limit|nesting/);
  });
  it("ignores DOCTYPE entity definitions", () => {
    const x = parseXml('<?xml version="1.0"?><!DOCTYPE r [<!ENTITY a "AAAA"><!ENTITY b "&a;&a;&a;">]><r>&b;&amp;</r>');
    expect(x.children).toEqual(["&b;&"]);
  });
  it("rejects mismatched and unterminated XML", () => {
    expect(() => parseXml("<a><b></a>")).toThrow();
    expect(() => parseXml("<a")).toThrow();
    expect(() => parseXml("")).toThrow();
  });
  it("rejects zip bombs by declared size and ratio", async () => {
    const big = new Uint8Array(8 * 1024 * 1024);
    const z = zipSync({ "[Content_Types].xml": strToU8("<x/>"), "word/document.xml": big });
    await expect(open("b.docx", z, { maxPartBytes: 1024 * 1024 })).rejects.toMatchObject({ code: "LIMIT_EXCEEDED" });
    await expect(open("b.docx", z, { maxRatio: 10 })).rejects.toMatchObject({ code: "LIMIT_EXCEEDED" });
    await expect(open("b.docx", z, { maxEntries: 1 })).rejects.toMatchObject({ code: "LIMIT_EXCEEDED" });
  });
  it("rejects files over the byte limit", async () => {
    await expect(open("a.docx", docx(), { maxFileBytes: 100 })).rejects.toMatchObject({ code: "TOO_LARGE" });
  });
  it("turns structural garbage into typed errors", async () => {
    await expect(open("a.docx", zip({ "word/document.xml": "<w:document" }))).rejects.toMatchObject({ name: "ViewDocsError" });
    await expect(open("a.xlsx", zip({ "xl/workbook.xml": "<workbook/>" }))).rejects.toMatchObject({ code: "CORRUPT" });
    await expect(open("a.pptx", zip({ "ppt/presentation.xml": "<presentation><sldSz cx='1' cy='1'/></presentation>" }))).rejects.toMatchObject({ code: "CORRUPT" });
  });
  it("survives every truncation of a valid file with typed errors only", async () => {
    for (const make of [docx, xlsx]) {
      const full = make();
      for (const cut of [0, 1, 4, 22, 100, Math.floor(full.length / 3), full.length - 30]) {
        try { await open(make === docx ? "a.docx" : "a.xlsx", full.slice(0, cut)); } catch (e) {
          expect((e as Error).name).toBe("ViewDocsError");
        }
      }
    }
  });
  it("blocks out-of-range cell addresses in sheets", async () => {
    const sheetXml = '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="9999999"><c r="A9999999"><v>1</v></c></row><row r="1"><c r="ZZZZ1"><v>2</v></c><c r="A1"><v>3</v></c></row></sheetData></worksheet>';
    const z = zip({
      "xl/workbook.xml": '<workbook xmlns:r="x"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>',
      "xl/_rels/workbook.xml.rels": '<Relationships><Relationship Id="rId1" Type="http://x/worksheet" Target="worksheets/s.xml"/></Relationships>',
      "xl/worksheets/s.xml": sheetXml,
    });
    const h = await open("a.xlsx", z);
    if (h.kind !== "sheet") throw new Error("kind");
    expect(h.sheet(0).used).toEqual({ rows: 1, cols: 1 });
  });
  it("does not follow relationship paths outside the package", async () => {
    const z = zip({
      "[Content_Types].xml": "<Types/>",
      "_rels/.rels": '<Relationships><Relationship Id="rId1" Type="http://x/officeDocument" Target="../../etc/passwd"/></Relationships>',
      "word/document.xml": '<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>hi</w:t></w:r></w:p></w:body></w:document>',
    });
    // Falls back to word/document.xml; the traversal target does not exist and is normalised inside the package.
    const h = await open("a.docx", z);
    expect(await (h as { plainText(): unknown }).plainText()).toBe("hi");
  });
});
