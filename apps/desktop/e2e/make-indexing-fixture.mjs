// Run through vite-node: writes a 300-page PDF (a scanned first page, then sixty lines of text per page) into the folder given as argument 2, for the probe that
// times a zoom while search indexing runs (interact.mjs). Prints its path as JSON.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { buildPdf } from "../../../packages/engine-ts/test/fixtures/pdf.js";
import { photoJpeg } from "../../../packages/engine-ts/test/fixtures/photos.js";

// 1. Catalog, page tree and one font; page i is object 10 + i and its content 10 + n + i (no two objects share a number)
const n = 300;
const defs = {
  1: "<< /Type /Catalog /Pages 2 0 R >>",
  2: `<< /Type /Pages /Kids [${Array.from({ length: n }, (_, i) => `${10 + i} 0 R`).join(" ")}] /Count ${n} >>`,
  5: "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
};
// 2. The page being read (page 1) is a scan: one 2500 x 3300 picture, which costs about a second to decode. The 299 pages behind it are
//    text, sixty lines each, which is what search indexing reads
const scan = photoJpeg(2500, 3300, 1);
defs[10] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${10 + n} 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im0 9 0 R >> >> >>`;
defs[10 + n] = (c) => c.stream("", "q 612 0 0 792 0 0 cm /Im0 Do Q\nBT /F1 12 Tf 54 760 Td (Scanned cover page about apples) Tj ET", true);
defs[9] = (c) => c.stream("/Type /XObject /Subtype /Image /Width 2500 /Height 3300 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode", scan, false);
for (let i = 1; i < n; i++) {
  const lines = Array.from({ length: 60 }, (_, k) => `BT /F1 10 Tf 54 ${765 - k * 12} Td (Page ${i} line ${k}: the committee reviews the quarterly budget forecast and the apples) Tj ET`).join("\n");
  defs[10 + i] = `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents ${10 + n + i} 0 R /Resources << /Font << /F1 5 0 R >> >> >>`;
  defs[10 + n + i] = (c) => c.stream("", lines, true);
}
writeFileSync(join(process.argv[2], "book-300.pdf"), buildPdf(defs, { root: 1 }));
process.stdout.write(JSON.stringify({ book: join(process.argv[2], "book-300.pdf") }));
