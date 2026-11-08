// [F-CORE-16] The shared contract suite on the generated corpus (every Word/Sheet/Slides format the engine reads).
import { describe, expect, it } from "vitest";
import { documentEngineContract } from "@viewdocs/core/testing";
import { createTsEngine } from "../src/index.js";
import { docx, pptx, xlsx } from "./fixtures/ooxml.js";
import { doc, encryptAgile, xls, xlsb } from "./fixtures/binary.js";
import { csv, html, md, ods, odt, rtf, txt } from "./fixtures/text-formats.js";
import { simplePdf } from "./fixtures/pdf.js";
import { PACK } from "./helpers.js";

documentEngineContract({ describe, it, expect: expect as never }, () => { const e = createTsEngine(); void e.registerFonts(PACK); return e; }, [
  { name: "a.docx", bytes: docx({ paragraphs: 30 }), kind: "word", format: "docx", text: "Quarterly Report" },
  { name: "a.xlsx", bytes: xlsx(), kind: "sheet", format: "xlsx", text: "Alpha", count: 2 },
  { name: "a.pptx", bytes: pptx(), kind: "slides", format: "pptx", text: "Welcome to ViewDocs", count: 3 },
  { name: "a.odt", bytes: odt(), kind: "word", format: "odt", text: "ODT Heading" },
  { name: "a.ods", bytes: ods(), kind: "sheet", format: "ods", text: "Item", count: 1 },
  { name: "a.rtf", bytes: rtf(), kind: "word", format: "rtf", text: "RTF Heading" },
  { name: "a.html", bytes: html(), kind: "word", format: "html", text: "HTML Heading" },
  { name: "a.md", bytes: md(), kind: "word", format: "md", text: "MD Heading" },
  { name: "a.txt", bytes: txt(), kind: "word", format: "txt", text: "Plain text line one" },
  { name: "a.csv", bytes: csv(), kind: "sheet", format: "csv", text: "Smith, J", count: 1 },
  { name: "a.doc", bytes: doc("Legacy doc text\rSecond paragraph\r"), kind: "word", format: "doc", text: "Legacy doc text" },
  { name: "a.xls", bytes: xls(), kind: "sheet", format: "xls", text: "Hello", count: 1 },
  { name: "a.xlsb", bytes: xlsb(), kind: "sheet", format: "xlsb", text: "Bin text", count: 1 },
  { name: "secret.docx", bytes: encryptAgile(docx({ paragraphs: 3 }), "pw"), kind: "word", format: "docx", text: "Quarterly Report", password: "pw" },
  { name: "a.pdf", bytes: simplePdf(), kind: "pdf", format: "pdf", text: "Hello PDF world", count: 1 },
  { name: "secret.pdf", bytes: simplePdf({ encrypt: { kind: "aesv2", user: "pw", owner: "owner" } }), kind: "pdf", format: "pdf", text: "Hello PDF world", count: 1, password: "pw" },
]);
