// Run through vite-node: writes a long Word document and a 200,000-row sheet into the folder given as argument 2.
// With `--photos` as argument 3 it also writes the photo documents of performance round 3 (12 MP pictures, built in code):
// a Word report, a Word report with PNG pictures, a deck whose master carries a photo, and a scanned PDF.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { strToU8, zipSync } from "fflate";
import { docx } from "../../../packages/engine-ts/test/fixtures/ooxml.js";
import { photoDeck, photoDocx, scanPdf } from "../../../packages/engine-ts/test/fixtures/photos.js";

const dir = process.argv[2];
// A sheet with 200,000 rows of three numbers and a label (inline strings keep the file small to build)
const rows = [];
for (let r = 1; r <= 200000; r++) rows.push(`<row r="${r}"><c r="A${r}" t="inlineStr"><is><t>Item ${r}</t></is></c><c r="B${r}"><v>${r * 3}</v></c><c r="C${r}"><v>${(r * 7) % 1000}</v></c></row>`);
const sheet = `<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rows.join("")}</sheetData></worksheet>`;
const xlsx = zipSync({
  "[Content_Types].xml": strToU8(`<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`),
  "_rels/.rels": strToU8(`<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`),
  "xl/workbook.xml": strToU8(`<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>`),
  "xl/_rels/workbook.xml.rels": strToU8(`<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`),
  "xl/worksheets/sheet1.xml": strToU8(sheet),
});
writeFileSync(join(dir, "tall.xlsx"), xlsx);
writeFileSync(join(dir, "long.docx"), docx({ paragraphs: 3000 }));
const out = { tall: join(dir, "tall.xlsx"), long: join(dir, "long.docx") };
if (process.argv[3] === "--photos") {
  // 1. Six distinct 12 MP JPEG pictures, one per page; two 12 MP PNG pictures (the slow decoder's lossless cousin)
  writeFileSync(join(dir, "photo-report.docx"), photoDocx({ count: 6, w: 4000, h: 3000 }));
  writeFileSync(join(dir, "photo-png.docx"), photoDocx({ count: 2, w: 4000, h: 3000, format: "png" }));
  // 2. Seventy slides that all show one 12 MP photo from the slide master, each fading in over one second
  writeFileSync(join(dir, "photo-deck.pptx"), photoDeck({ count: 70, w: 4000, h: 3000, fadeMs: 1000 }));
  // 3. Twelve scanned pages of 2500 x 3300 pixels
  writeFileSync(join(dir, "scan.pdf"), scanPdf({ count: 12, w: 2500, h: 3300 }));
  Object.assign(out, { photoReport: join(dir, "photo-report.docx"), photoPng: join(dir, "photo-png.docx"), photoDeck: join(dir, "photo-deck.pptx"), scan: join(dir, "scan.pdf") });
}
process.stdout.write(JSON.stringify(out));
