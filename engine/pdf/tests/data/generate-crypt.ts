// Records `crypt.json`: files of every encryption scheme written by v1.0's test writer, with the plain bytes v1.0's
// reader gets out of their strings and streams. Run under v1.0's Electron (the arguments are picked by extension):
//   cd <v1.0 worktree> && ELECTRON_RUN_AS_NODE=1 <electron> node_modules/vite-node/vite-node.mjs <this file> <out.json>
// with VIEWDOCS_SRC set to that worktree.
import { writeFileSync } from "node:fs";
import { join } from "node:path";

const SRC = process.env.VIEWDOCS_SRC!;
const out = process.argv.find((a) => a.endsWith(".json"))!;
const src = (p: string) => import(/* @vite-ignore */ join(SRC, "packages/engine-ts", p));
const { buildPdf } = await src("test/fixtures/pdf.ts");
const { PdfDocument, pdfLimits } = await src("src/pdf/document.ts");
const { PdfStream, PdfString, dictOf } = await src("src/pdf/objects.ts");
const { limitsFor } = await import(/* @vite-ignore */ join(SRC, "packages/core/src/index.ts"));

const hex = (b: Uint8Array): string => Buffer.from(b).toString("hex");
// Every byte value, so a cipher that only works on text is caught; 300 bytes cross many AES blocks
const binary = Uint8Array.from({ length: 300 }, (_, i) => (i * 7) & 255);
const content = "BT /F1 24 Tf 72 700 Td (Hello PDF world) Tj ET\n";

const base = [
  ["rc4-40", { kind: "rc4", bits: 40 }],
  ["rc4-128", { kind: "rc4", bits: 128 }],
  ["aes-128", { kind: "aesv2" }],
  ["aes-256-r5", { kind: "aesv3", rev: 5 }],
  ["aes-256-r6", { kind: "aesv3", rev: 6 }],
] as const;

const records = [];
for (const [name, scheme] of base) {
  const bytes = buildPdf({
    1: "<< /Type /Catalog /Pages 2 0 R >>",
    2: "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    3: "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>",
    4: (c: any) => c.stream("", content, true),
    5: (c: any) => c.stream("", binary),
    6: (c: any) => `<< /Title ${c.text("Test Title")} /Empty ${c.text("")} /List [${c.text("A string of more than sixteen bytes, to fill two blocks")}] >>`,
  }, { root: 1, info: 6, encrypt: { ...scheme, user: "secret", owner: "owner" } });
  const doc = PdfDocument.open(bytes, "secret", pdfLimits(limitsFor("desktop")));
  const info = dictOf(doc.get(6))!;
  const strings = [info.get("Title"), info.get("Empty"), (info.get("List") as unknown[])[0]].map((s) => hex((s as InstanceType<typeof PdfString>).bytes));
  const streams = [4, 5].map((n) => {
    const s = doc.get(n) as InstanceType<typeof PdfStream>;
    return { num: n, raw: hex(s.raw), decoded: hex(doc.decode(s).data) };
  });
  records.push({ name, pdf: hex(bytes), strings, streams });
}
writeFileSync(out, `${JSON.stringify(records, null, 1)}\n`);
