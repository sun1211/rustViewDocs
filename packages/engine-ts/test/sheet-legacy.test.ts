// Comments and conditional formats from .ods (calcext), plus comments from .xls and .xlsb.
import { describe, expect, it } from "vitest";
import type { CellView, SheetHandle } from "@viewdocs/core";
import { openBytes } from "./helpers.js";
import { strToU8, zipSync } from "fflate";
import { xls, xlsb, xlsNote } from "./fixtures/binary.js";

const all = { firstRow: 0, firstCol: 0, lastRow: 20, lastCol: 5 };
const at = (cells: readonly CellView[], r: number, c: number): CellView | undefined => cells.find((x) => x.row === r && x.col === c);

/** An .ods with numbers 1..8 in A1:A8, a comment on A1, ">5" → style "Hot", between(2;3) → "Cool", and a colour scale on B1:B3. */
function odsWithRules(): Uint8Array {
  const NS = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0"';
  // Rows: A = 1..8, B = 10/20/30 on the first three rows; A1 carries an annotation
  const rows = Array.from({ length: 8 }, (_, i) => {
    const note = i === 0 ? '<office:annotation><dc:creator>Ann</dc:creator><text:p>Check this</text:p></office:annotation>' : "";
    const b = i < 3 ? `<table:table-cell office:value-type="float" office:value="${(i + 1) * 10}"><text:p>${(i + 1) * 10}</text:p></table:table-cell>` : "";
    return `<table:table-row><table:table-cell office:value-type="float" office:value="${i + 1}">${note}<text:p>${i + 1}</text:p></table:table-cell>${b}</table:table-row>`;
  }).join("");
  const rules = '<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="Sheet1.A1:Sheet1.A8"><calcext:condition calcext:apply-style-name="Hot" calcext:value="&gt;5" calcext:base-cell-address="Sheet1.A1"/><calcext:condition calcext:apply-style-name="Cool" calcext:value="between(2;3)" calcext:base-cell-address="Sheet1.A1"/></calcext:conditional-format><calcext:conditional-format calcext:target-range-address="Sheet1.B1:Sheet1.B3"><calcext:color-scale><calcext:color-scale-entry calcext:value="0" calcext:type="minimum" calcext:color="#ff0000"/><calcext:color-scale-entry calcext:value="0" calcext:type="maximum" calcext:color="#00ff00"/></calcext:color-scale></calcext:conditional-format></calcext:conditional-formats>';
  const content = `<?xml version="1.0" encoding="UTF-8"?><office:document-content ${NS}><office:body><office:spreadsheet><table:table table:name="Sheet1">${rows}${rules}</table:table></office:spreadsheet></office:body></office:document-content>`;
  const styles = `<?xml version="1.0" encoding="UTF-8"?><office:document-styles ${NS}><office:styles><style:style style:name="Hot" style:family="table-cell"><style:table-cell-properties fo:background-color="#ff0000"/><style:text-properties fo:font-weight="bold"/></style:style><style:style style:name="Cool" style:family="table-cell"><style:table-cell-properties fo:background-color="#0000ff"/></style:style></office:styles></office:document-styles>`;
  // The mimetype entry comes first and is stored uncompressed, as ODF requires
  return zipSync({ mimetype: [strToU8("application/vnd.oasis.opendocument.spreadsheet"), { level: 0 }], "content.xml": strToU8(content), "styles.xml": strToU8(styles) });
}

describe("sheet comments and conditional formats from other formats", () => {
  it("[F-SHEET-13] reads .ods annotations and calcext conditional formats", async () => {
    const h = (await openBytes("r.ods", odsWithRules())) as SheetHandle;
    // The annotation is the cell's comment, with its author
    expect(h.objects(0).comments).toEqual([{ row: 0, col: 0, text: "Check this", author: "Ann" }]);
    expect(h.cellInfo(0, 0, 0).note).toBe("Check this");
    const cells = h.window(0, all);
    // ">5" applies the Hot style (red, bold) to 6..8; between(2;3) the Cool style to 2..3; others nothing
    expect(at(cells, 6, 0)?.cf).toMatchObject({ fill: "#ff0000", bold: true });
    expect(at(cells, 1, 0)?.cf).toMatchObject({ fill: "#0000ff" });
    expect(at(cells, 3, 0)?.cf).toBeUndefined();
    // Colour scale: minimum red, maximum green
    expect(at(cells, 0, 1)?.cf?.scaleFill).toBe("#ff0000");
    expect(at(cells, 2, 1)?.cf?.scaleFill).toBe("#00ff00");
  });

  it("[F-SHEET-13] reads .xls cell notes (OBJ, TXO + CONTINUE, NOTE)", async () => {
    const h = (await openBytes("n.xls", xls(xlsNote(1, 1, 7, "Old note", "Cy")))) as SheetHandle;
    // The note's text comes from the TXO linked by object id; the author from NOTE
    expect(h.objects(0).comments).toEqual([{ row: 1, col: 1, text: "Old note", author: "Cy" }]);
  });

  it("[F-SHEET-13] reads .xlsb comments from the sheet's comments part", async () => {
    const h = (await openBytes("n.xlsb", xlsb(true))) as SheetHandle;
    // Author index 1 is the second author record
    expect(h.objects(0).comments).toEqual([{ row: 0, col: 1, text: "Binary note", author: "Bob" }]);
    // Without the part there are no comments
    expect(((await openBytes("p.xlsb", xlsb())) as SheetHandle).objects(0).comments).toEqual([]);
  });
});
