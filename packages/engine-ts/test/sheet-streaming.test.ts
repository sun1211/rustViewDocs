// [F-PERF-20] Sheet rows and shared strings are read while the part is parsed, and the workbook model is exactly the one the
// tree-based reader builds. The tree-based reader is the definition (`streaming: false`); every case compares the two models deeply.
import { describe, expect, it } from "vitest";
import { OpcPackage } from "../src/package/opc.js";
import { readXlsx } from "../src/sheet/xlsx.js";
import { xlsx, xlsxFeatures, zip } from "./fixtures/ooxml.js";
import { LIMITS } from "./helpers.js";

const X = '<?xml version="1.0" encoding="UTF-8"?>';
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/** A one-sheet workbook around the given worksheet XML (and optional shared strings). */
function workbook(sheetXml: string, strings?: string): Uint8Array {
  // Content types, the workbook with its relationships, the sheet, and the shared strings when given
  // The sheet and the strings are plain parts: no drawings, no styles (the readers use their defaults)
  return zip({
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>`,
    "xl/_rels/workbook.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/worksheet" Target="worksheets/sheet1.xml"/>${strings ? `<Relationship Id="rId2" Type="${REL}/sharedStrings" Target="sharedStrings.xml"/>` : ""}</Relationships>`,
    "xl/worksheets/sheet1.xml": sheetXml,
    ...(strings ? { "xl/sharedStrings.xml": strings } : {}),
  });
}

/** Both readers over the same bytes. */
function both(bytes: Uint8Array): { readonly streamed: ReturnType<typeof readXlsx>; readonly tree: ReturnType<typeof readXlsx> } {
  // Each reader gets its own package, so neither benefits from what the other cached
  // (sheets are read at open here, so a damaged part shows at once; lazy reading has its own tests)
  return { streamed: readXlsx(new OpcPackage(bytes, LIMITS), { streaming: true, lazy: false }), tree: readXlsx(new OpcPackage(bytes, LIMITS), { streaming: false, lazy: false }) };
}

describe("streamed sheet reading", () => {
  it("[F-PERF-20] the committed workbook fixtures read to the same model streamed and unstreamed", () => {
    // The two workbooks with charts, pictures, conditional formats, styles, merges, links and sparklines
    for (const [name, bytes] of [["xlsx", xlsx()], ["xlsxFeatures", xlsxFeatures()]] as const) {
      const { streamed, tree } = both(bytes);
      expect(streamed, name).toEqual(tree);
      expect(streamed.sheets.length, name).toBeGreaterThan(0);
    }
  });

  it("[F-PERF-20] awkward sheets give the same model: rows and cells without addresses, shared formulas, other order of parts, out-of-grid rows, a second sheetData", () => {
    const cases: Record<string, string> = {
      // Rows and cells with no r="": they follow the previous one
      "no addresses": `<worksheet ${NS}><sheetData><row><c t="inlineStr"><is><t>a</t></is></c><c><v>2</v></c></row><row><c><v>3</v></c></row><row r="9"><c><v>4</v></c></row><row><c><v>5</v></c></row></sheetData></worksheet>`,
      // A shared formula: the master has the text, the children only the index and get shifted copies
      "shared formulas": `<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2</f><v>2</v></c></row><row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>4</v></c></row><row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/><v>6</v></c></row></sheetData></worksheet>`,
      // Everything the row can carry: height, hidden, outline level, collapsed, styles, booleans, errors, dates
      "row attributes": `<worksheet ${NS}><sheetFormatPr defaultRowHeight="18" defaultColWidth="12"/><cols><col min="1" max="3" width="20" customWidth="1"/></cols><sheetData><row r="1" ht="30" customHeight="1"><c r="A1" s="1"><v>1.5</v></c><c r="B1" t="b"><v>1</v></c><c r="C1" t="e"><v>#N/A</v></c><c r="D1" t="d"><v>2024-02-29T00:00:00Z</v></c></row><row r="2" hidden="1" outlineLevel="2" collapsed="1"><c r="A2" t="str"><f>A1&amp;"x"</f><v>1.5x</v></c></row><row r="3" ht="12" customHeight="0"/></sheetData><mergeCells count="1"><mergeCell ref="A1:B2"/></mergeCells><hyperlinks><hyperlink ref="A1" location="Data!B2"/></hyperlinks></worksheet>`,
      // The part order is not the usual one: the format and the cf come after the data
      "late format": `<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>5</v></c></row></sheetData><sheetFormatPr defaultRowHeight="30" defaultColWidth="9"/><conditionalFormatting sqref="A1:B1"><cfRule type="cellIs" priority="1" operator="greaterThan"><formula>3</formula></cfRule></conditionalFormatting></worksheet>`,
      // Rows far outside the grid are ignored; the cursor still moves
      "out of grid": `<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2000000"><c r="A1"><v>9</v></c></row><row><c r="A1"><v>10</v></c></row><row r="0"><c r="A1"><v>11</v></c></row><row r="3"><c r="XFE1"><v>12</v></c><c r="Z3"><v>13</v></c></row></sheetData></worksheet>`,
      // A second sheetData is never read (only the first one is)
      "second sheetData": `<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData><sheetData><row r="2"><c r="A2"><v>2</v></c></row></sheetData></worksheet>`,
      // The first sheetData is empty: the rows of the second are still not read
      "empty first sheetData": `<worksheet ${NS}><sheetData/><sheetData><row r="2"><c r="A2"><v>2</v></c></row></sheetData></worksheet>`,
      // A row-looking element somewhere else is left alone
      "row elsewhere": `<worksheet ${NS}><extLst><ext><row r="1"><c r="A1"><v>7</v></c></row></ext></extLst><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>`,
    };
    for (const [name, xml] of Object.entries(cases)) {
      const { streamed, tree } = both(workbook(`${X}${xml}`));
      expect(streamed, name).toEqual(tree);
    }
    // The cases are not all empty: the first one really holds cells
    expect(both(workbook(`${X}${cases["no addresses"]!}`)).streamed.sheets[0]?.model.rows.size).toBeGreaterThan(1);
  });

  it("[F-PERF-20] shared strings read while parsing equal the tree reader's: plain, rich runs, phonetic runs, entities, empty and odd items", () => {
    // Items of every shape, referenced by index from the cells
    const strings = `${X}<sst ${NS} count="7" uniqueCount="7"><si><t>plain</t></si><si><r><t>rich </t></r><r><rPr><b/></rPr><t>text</t></r></si><si><t>base</t><rPh sb="0" eb="1"><t>ruby</t></rPh></si><si><t xml:space="preserve"> padded &amp; escaped </t></si><si/><si><r><t>only</t></r><rPh><t>x</t></rPh></si><si><t>日本語</t></si></sst>`;
    const sheet = `${X}<worksheet ${NS}><sheetData><row r="1">${[0, 1, 2, 3, 4, 5, 6, 7].map((i) => `<c r="${String.fromCharCode(65 + i)}1" t="s"><v>${i}</v></c>`).join("")}</row></sheetData></worksheet>`;
    const { streamed, tree } = both(workbook(sheet, strings));
    expect(streamed).toEqual(tree);
    const first = streamed.sheets[0]!.model.rows.get(0)!;
    // The rich string is its runs joined, the phonetic text is left out, and an index past the end shows an empty string
    expect([first.get(0), first.get(1), first.get(2), first.get(5)].map((c) => (c?.raw.t === "s" ? c.raw.v : undefined))).toEqual(["plain", "rich text", "base", "only"]);
    expect(first.get(7)?.raw).toEqual({ t: "s", v: "" });
  });

  it("[F-PERF-20] a generated sheet of 20,000 rows reads to the same model streamed and unstreamed", () => {
    // Shared strings, numbers, inline strings and shared formulas on every row
    const rows: string[] = [];
    for (let r = 1; r <= 20_000; r++) rows.push(`<row r="${r}"><c r="A${r}" t="s"><v>${r % 50}</v></c><c r="B${r}"><v>${r * 3}</v></c><c r="C${r}" t="inlineStr"><is><t>n${r}</t></is></c><c r="D${r}"><f t="shared" ${r === 1 ? 'ref="D1:D20000" ' : ""}si="0">${r === 1 ? "B1+1" : ""}</f><v>${r * 3 + 1}</v></c></row>`);
    const strings = `${X}<sst ${NS}>${Array.from({ length: 50 }, (_, i) => `<si><t>item ${i}</t></si>`).join("")}</sst>`;
    const { streamed, tree } = both(workbook(`${X}<worksheet ${NS}><sheetData>${rows.join("")}</sheetData></worksheet>`, strings));
    expect(streamed.sheets[0]?.model.rows.size).toBe(20_000);
    expect(streamed).toEqual(tree);
  }, 60_000);

  it("[F-PERF-20] a damaged sheet part fails the same way with or without streaming", () => {
    // Truncated in the middle of a row, and a mismatched tag: both readers refuse with the same typed error
    const truncated = workbook(`${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2`);
    const mismatched = workbook(`${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></row></sheetData></worksheet>`);
    // The error is compared as text (its class and message), and neither reader may succeed
    for (const bytes of [truncated, mismatched]) {
      const run = (streaming: boolean): string => { try { readXlsx(new OpcPackage(bytes, LIMITS), { streaming, lazy: false }); return "no error"; } catch (e) { return `${(e as Error).constructor.name}: ${(e as Error).message}`; } };
      expect(run(true)).toBe(run(false));
      expect(run(true)).not.toBe("no error");
    }
  });
});
