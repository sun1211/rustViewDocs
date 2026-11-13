// [F-PERF-21] A workbook lists its sheets at open and parses each one when something first needs it: opening a workbook to look at one
// sheet costs one sheet. The models are exactly the ones eager reading builds, and a sheet that cannot be read becomes a sheet that says
// so, with a warning, when it is shown (the rest of the workbook opens).
import { describe, expect, it } from "vitest";
import { OpcPackage } from "../src/package/opc.js";
import type { XNode, XmlHooks } from "../src/package/xml.js";
import { createSheetHandle } from "../src/sheet/handle.js";
import { UNREADABLE_SHEET_TEXT, readXlsx } from "../src/sheet/xlsx.js";
import { zip } from "./fixtures/ooxml.js";
import { LIMITS } from "./helpers.js";

const X = '<?xml version="1.0" encoding="UTF-8"?>';
const NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"';
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/** A package that notes every part parsed as XML, so a test can say which sheets were read and when. */
class CountingPackage extends OpcPackage {
  readonly parsed: string[] = [];
  override xml(name: string): XNode | undefined { this.parsed.push(name); return super.xml(name); }
  override xmlStreamed(name: string, hooks: XmlHooks): XNode | undefined { this.parsed.push(name); return super.xmlStreamed(name, hooks); }
  /** The worksheet parts parsed so far, by file name. */
  sheets(): string[] { return this.parsed.filter((n) => /worksheets\/sheet\d+\.xml$/.test(n)).map((n) => n.split("/").pop()!); }
}

/** A sheet with a value in A1 (so each sheet can be told apart) and an optional tab colour. */
const sheetXml = (value: number, tab = ""): string => `${X}<worksheet ${NS}>${tab ? `<sheetPr><tabColor rgb="${tab}"/></sheetPr>` : ""}<sheetData><row r="1"><c r="A1"><v>${value}</v></c></row></sheetData></worksheet>`;

/** A workbook of the given sheet parts; `kinds` give the relationship type of each (default worksheet). */
function workbook(parts: readonly { readonly name: string; readonly xml: string; readonly type?: string; readonly state?: string; readonly skipPart?: boolean }[], extra = ""): Uint8Array {
  // 1. Sheets are numbered 1..n in the workbook, in their relationships and as parts
  const files: Record<string, string> = {
    "[Content_Types].xml": `${X}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>`,
    "_rels/.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
    "xl/workbook.xml": `${X}<workbook ${NS}><sheets>${parts.map((p, i) => `<sheet name="${p.name}" sheetId="${i + 1}"${p.state ? ` state="${p.state}"` : ""} r:id="rId${i + 1}"/>`).join("")}</sheets>${extra}</workbook>`,
    "xl/_rels/workbook.xml.rels": `${X}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${parts.map((p, i) => `<Relationship Id="rId${i + 1}" Type="${REL}/${p.type ?? "worksheet"}" Target="worksheets/sheet${i + 1}.xml"/>`).join("")}</Relationships>`,
  };
  // 2. The parts themselves (a sheet can be listed in the workbook with its part missing)
  parts.forEach((p, i) => { if (!p.skipPart) files[`xl/worksheets/sheet${i + 1}.xml`] = p.xml; });
  return zip(files);
}

/** The text of cell A1 of a sheet as the handle shows it. */
const a1 = (h: ReturnType<typeof createSheetHandle>, sheet: number): string | undefined => h.window(sheet, { firstRow: 0, firstCol: 0, lastRow: 0, lastCol: 0 })[0]?.text;

describe("lazy sheet reading", () => {
  it("[F-PERF-21] opening a workbook parses only its first sheet; each other sheet is parsed once, when it is first asked for", () => {
    const pkg = new CountingPackage(workbook([{ name: "One", xml: sheetXml(1) }, { name: "Two", xml: sheetXml(2) }, { name: "Three", xml: sheetXml(3) }]), LIMITS);
    const wb = readXlsx(pkg);
    const h = createSheetHandle(wb, { limits: LIMITS, encrypted: false });
    // 1. Open: the sheets are listed, and the first one (shown at once) is read, so that the work is done while the file is still opening
    expect(h.sheets.map((s) => s.name)).toEqual(["One", "Two", "Three"]);
    expect(pkg.sheets()).toEqual(["sheet1.xml"]);
    // 2. The first sheet is shown: nothing more is read
    expect(a1(h, 0)).toBe("1");
    expect(h.geometry(0).usedRows).toBe(1);
    expect(pkg.sheets()).toEqual(["sheet1.xml"]);
    // 3. Switching to the third sheet parses that one (not the second), and going back parses nothing again
    expect(a1(h, 2)).toBe("3");
    expect(a1(h, 0)).toBe("1");
    expect(pkg.sheets()).toEqual(["sheet1.xml", "sheet3.xml"]);
    // 4. Searching reaches every sheet, so the rest is read then
    return h.find("2", {}).then((hits) => { expect(hits.length).toBeGreaterThan(0); expect(pkg.sheets().sort()).toEqual(["sheet1.xml", "sheet2.xml", "sheet3.xml"]); });
  });

  it("[F-PERF-21] the models are exactly the eager ones, and names, visibility and tab colours are known without parsing", () => {
    const bytes = workbook([{ name: "One", xml: sheetXml(1, "FFFF0000") }, { name: "Two", xml: sheetXml(2), state: "hidden" }, { name: "Three", xml: sheetXml(3, "FF00FF00"), state: "veryHidden" }],
      '<definedNames><definedName name="Total" localSheetId="1">Two!$A$1</definedName><definedName name="Everywhere">One!$A$1</definedName></definedNames>');
    // 1. Lazy: the list, visibility, tab colours and defined names are there without parsing the other sheets (only the first is read)
    const pkg = new CountingPackage(bytes, LIMITS);
    const lazy = readXlsx(pkg);
    expect(pkg.sheets()).toEqual(["sheet1.xml"]);
    expect(lazy.sheets.map((s) => s.meta)).toEqual([{ name: "One", visibility: "visible", tabColor: "#ff0000" }, { name: "Two", visibility: "hidden" }, { name: "Three", visibility: "veryHidden", tabColor: "#00ff00" }]);
    expect([...lazy.names.keys()].sort()).toEqual(["everywhere", "two!total"]);
    // 2. Every model, once asked for, equals the eager reader's; so does everything else of the workbook
    const eager = readXlsx(new OpcPackage(bytes, LIMITS), { lazy: false });
    expect(lazy.sheets.map((s) => s.model)).toEqual(eager.sheets.map((s) => s.model));
    expect(lazy.sheets.map((s) => s.meta)).toEqual(eager.sheets.map((s) => s.meta));
    expect(lazy).toEqual(eager);
  });

  it("[F-PERF-21] the committed workbook fixtures read to the same model lazily and eagerly", async () => {
    const { xlsx, xlsxFeatures } = await import("./fixtures/ooxml.js");
    for (const [name, bytes] of [["xlsx", xlsx()], ["xlsxFeatures", xlsxFeatures()]] as const) {
      // Both ways of reading each committed workbook, compared model for model
      const lazy = readXlsx(new OpcPackage(bytes, LIMITS)), eager = readXlsx(new OpcPackage(bytes, LIMITS), { lazy: false });
      expect(lazy, name).toEqual(eager);
    }
  });

  it("[F-PERF-21] a damaged second sheet opens the workbook, and says so (a placeholder and a warning) when it is shown; the first sheet is untouched", () => {
    const pkg = new CountingPackage(workbook([{ name: "Good", xml: sheetXml(1) }, { name: "Bad", xml: `${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1"><v>1</v></row>` }]), LIMITS);
    const h = createSheetHandle(readXlsx(pkg), { limits: LIMITS, encrypted: false });
    // 1. Open and the first sheet: no warning yet
    expect(h.warnings).toEqual([]);
    expect(a1(h, 0)).toBe("1");
    expect(h.warnings).toEqual([]);
    // 2. Showing the damaged sheet: it says it could not be read, and the warning appears (the open dialog had none)
    expect(a1(h, 1)).toBe(UNREADABLE_SHEET_TEXT);
    expect(h.warnings).toEqual([{ code: "sheet-skipped", count: 1 }]);
    // 3. Showing it again changes nothing (it is not parsed or counted twice), and the first sheet still works
    expect(a1(h, 1)).toBe(UNREADABLE_SHEET_TEXT);
    expect(h.warnings).toEqual([{ code: "sheet-skipped", count: 1 }]);
    expect(a1(h, 0)).toBe("1");
  });

  it("[F-PERF-21] sheets without a grid or without a part are skipped at open with a warning, as before", () => {
    // 1. A workbook with a grid sheet, a chart sheet, a sheet whose part is missing, and a dialog sheet
    const bytes = workbook([{ name: "Grid", xml: sheetXml(1) }, { name: "Chart", xml: `${X}<chartsheet ${NS}/>`, type: "chartsheet" }, { name: "Missing", xml: "", skipPart: true }, { name: "Dialog", xml: `${X}<dialogsheet ${NS}/>`, type: "dialogsheet" }]);
    const lazy = readXlsx(new OpcPackage(bytes, LIMITS)), eager = readXlsx(new OpcPackage(bytes, LIMITS), { lazy: false });
    // 2. Only the grid sheet is left, and the three others are counted, the same lazily and eagerly
    expect(lazy.sheets.map((s) => s.meta.name)).toEqual(["Grid"]);
    expect(lazy.warnings).toEqual(eager.warnings);
    expect(lazy.warnings.get("sheet-skipped")).toBe(3);
  });

  it("[F-PERF-21] recalculation reads the sheets a formula refers to, when it needs them", async () => {
    // Sheet "One" doubles a cell of sheet "Two": recalculating One must read Two, though nothing asked for Two before
    const one = `${X}<worksheet ${NS}><sheetData><row r="1"><c r="A1"><f>Two!A1*2</f><v>0</v></c></row></sheetData></worksheet>`;
    const pkg = new CountingPackage(workbook([{ name: "One", xml: one }, { name: "Two", xml: sheetXml(5) }]), LIMITS);
    const h = createSheetHandle(readXlsx(pkg), { limits: LIMITS, encrypted: false });
    // 1. Before recalculation only the shown sheet's part was read
    expect(a1(h, 0)).toBe("0");
    expect(pkg.sheets()).toEqual(["sheet1.xml"]);
    // 2. Recalculating reads the referenced sheet, and the formula sees its value
    await h.recalc?.(0);
    expect(a1(h, 0)).toBe("10");
    expect(pkg.sheets().sort()).toEqual(["sheet1.xml", "sheet2.xml"]);
  });
});
