import { describe, expect, it } from "vitest";
import { zipSync, strToU8 } from "fflate";
import { detectKind } from "../../src/formats/detect-kind.js";
import { formatForExtension, extensionsFor } from "../../src/formats/support.js";

// Builds a ZIP with the given part names (contents are irrelevant for routing)
const zip = (names: string[], extra: Record<string, Uint8Array> = {}): Uint8Array => zipSync({ ...Object.fromEntries(names.map((n) => [n, strToU8("<x/>")])), ...extra });
// An OLE header followed by a UTF-16LE stream name somewhere in the directory
const ole = (stream: string): Uint8Array => {
  // An OLE signature plus the stream name in UTF-16 where the directory would list it
  const b = new Uint8Array(1024);
  b.set([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
  for (let i = 0; i < stream.length; i++) b[512 + i * 2] = stream.charCodeAt(i);
  return b;
};

describe("detectKind: Figma files", () => {
  it("[F-FIG-18] routes a zip holding canvas.fig, and a bare canvas, to the design kind", () => {
    // A `.fig` archive: a canvas and no document.json (the extension does not matter); the clipboard's bare canvas starts with its magic
    expect(detectKind(zip(["canvas.fig", "meta.json"]), "x.bin")).toMatchObject({ container: "zip", kind: "design", format: "fig" });
    const bare = new Uint8Array(32);
    bare.set(strToU8("fig-kiwi"));
    expect(detectKind(bare, "x.fig")).toMatchObject({ container: "fig", kind: "design", format: "fig", extensionMismatch: false });
    // A FigCraft archive keeps its own format, and `.fig` is a design extension
    expect(detectKind(zip(["document.json"]), "x.figcraft")).toMatchObject({ kind: "design", format: "figcraft" });
    expect(formatForExtension("x.fig")).toMatchObject({ kind: "design", format: "fig", openable: true });
  });
});

describe("detectKind", () => {
  it.each([
    // Each OOXML main part routes to its kind and format
    ["word/document.xml", "word", "docx"], ["xl/workbook.xml", "sheet", "xlsx"], ["xl/workbook.bin", "sheet", "xlsb"], ["ppt/presentation.xml", "slides", "pptx"],
  ])("[F-CORE-01] routes a package with %s", (part, kind, format) => {
    // The file name is deliberately neutral: content decides
    expect(detectKind(zip([part]), "x.bin")).toMatchObject({ container: "zip", kind, format });
  });

  it("[F-CORE-01] reads ODF mimetype (stored first entry)", () => {
    // ODF requires `mimetype` to be stored uncompressed as the first entry
    const z = zipSync({ mimetype: [strToU8("application/vnd.oasis.opendocument.spreadsheet"), { level: 0 }], "content.xml": strToU8("<x/>") });
    expect(detectKind(z, "a.ods")).toMatchObject({ kind: "sheet", format: "ods" });
  });

  it("[F-CORE-01] tells legacy binaries from encrypted OOXML in OLE files", () => {
    // Legacy streams name the binary format; EncryptedPackage marks encrypted OOXML
    expect(detectKind(ole("WordDocument"), "a.doc")).toMatchObject({ container: "ole", kind: "word", format: "doc", encrypted: false });
    expect(detectKind(ole("Workbook"), "a.xls")).toMatchObject({ kind: "sheet", format: "xls" });
    expect(detectKind(ole("PowerPoint Document"), "a.ppt")).toMatchObject({ kind: "slides", format: "ppt" });
    // Encrypted packages take their kind from the extension
    expect(detectKind(ole("EncryptedPackage"), "a.xlsx")).toMatchObject({ encrypted: true, kind: "sheet" });
  });

  it("[F-CORE-01] recognises RTF, HTML and plain-text formats by content and extension", () => {
    // RTF by its header even with a .doc name; HTML by doctype; CSV and Markdown by extension
    expect(detectKind(new TextEncoder().encode("{\\rtf1 hi}"), "a.doc")).toMatchObject({ kind: "word", format: "rtf", extensionMismatch: false });
    expect(detectKind(new TextEncoder().encode("<!DOCTYPE html><p>x"), "a.html")).toMatchObject({ format: "html" });
    expect(detectKind(new TextEncoder().encode("a,b\n1,2"), "a.csv")).toMatchObject({ container: "text", kind: "sheet", format: "csv" });
    expect(detectKind(new TextEncoder().encode("# Title"), "a.md")).toMatchObject({ kind: "word", format: "md" });
  });

  it("[F-CORE-01] flags renamed files and refuses binary noise", () => {
    // A workbook renamed to .docx: the content wins, and the mismatch is reported
    expect(detectKind(zip(["xl/workbook.xml"]), "report.docx")).toMatchObject({ kind: "sheet", extensionMismatch: true });
    expect(detectKind(new Uint8Array([0, 1, 2, 3, 0, 0]), "a.txt")).toMatchObject({ container: "unknown" });
    expect(detectKind(new Uint8Array(0), "empty.docx").container).toBe("unknown");
  });

  it("[F-CORE-02] lists every openable extension per kind", () => {
    expect(formatForExtension("A.DOCX")?.kind).toBe("word");
    expect(formatForExtension("deck.ppt")?.openable).toBe(false);
    expect(extensionsFor(["sheet"])).toEqual(["xlsx", "xlsm", "xltx", "xlsb", "xls", "ods", "csv", "tsv"]);
  });
});
