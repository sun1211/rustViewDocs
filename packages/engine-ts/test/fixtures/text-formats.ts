// Test-only fixtures for text and ODF formats.
import { strToU8, zipSync } from "fflate";

const enc = (s: string): Uint8Array => new TextEncoder().encode(s);

/** An ODF package: stored `mimetype` first, then the given parts. */
function odf(mime: string, parts: Record<string, string>): Uint8Array {
  return zipSync({ mimetype: [strToU8(mime), { level: 0 }], ...Object.fromEntries(Object.entries(parts).map(([k, v]) => [k, strToU8(v)])) });
}

const NS = 'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"';

/** .odt with a heading, a bold span, a list, a link and a table. */
export function odt(): Uint8Array {
  return odf("application/vnd.oasis.opendocument.text", {
    "content.xml": `<office:document-content ${NS}><office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:text><text:h text:outline-level="1">ODT Heading</text:h><text:p>Plain and <text:span text:style-name="T1">bold</text:span> text<text:s text:c="2"/>here.</text:p><text:list><text:list-item><text:p>First</text:p></text:list-item><text:list-item><text:p>Second</text:p></text:list-item></text:list><text:p><text:a xlink:href="https://example.net/">a link</text:a></text:p><table:table><table:table-row><table:table-cell><text:p>c1</text:p></table:table-cell><table:table-cell><text:p>c2</text:p></table:table-cell></table:table-row></table:table></office:text></office:body></office:document-content>`,
  });
}

/** .ods with typed values, a repeated empty row block and a formula. */
export function ods(): Uint8Array {
  return odf("application/vnd.oasis.opendocument.spreadsheet", {
    "content.xml": `<office:document-content ${NS}><office:body><office:spreadsheet><table:table table:name="Budget"><table:table-row><table:table-cell office:value-type="string"><text:p>Item</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="12.5"><text:p>12.50</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated="1000000"><table:table-cell table:number-columns-repeated="1024"/></table:table-row><table:table-row><table:table-cell office:value-type="percentage" office:value="0.25"><text:p>25%</text:p></table:table-cell><table:table-cell table:formula="of:=[.B1]*2" office:value-type="float" office:value="25"><text:p>25</text:p></table:table-cell><table:table-cell office:value-type="date" office:date-value="2023-03-15"><text:p>15/03/2023</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>`,
  });
}

/** RTF with fonts, colours, bold/italic, a Unicode escape, a hex escape and a two-cell table. */
/** RTF Unicode escape for € (kept out of the template literal so it is not interpreted as a JS escape). */
const U = "\\u8364?";
export const rtf = (): Uint8Array => enc(String.raw`{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}{\f1 Arial;}}{\colortbl;\red255\green0\blue0;}{\info{\title RTF Title}{\author Ada}}\pard\qc\f1\fs32\b RTF Heading\b0\par\pard\f0\fs24 Normal \i italic\i0  and {\cf1 red} text caf\'e9 ${U}.\par\intbl Cell one\cell Cell two\cell\row\pard After table\par}`);

/** HTML with headings, emphasis, a list, a table, a link, entities, and a script that must be ignored. */
export const html = (): Uint8Array => enc(`<!DOCTYPE html><html><head><title>HTML Title</title><script>alert("x")</script><style>p{}</style></head><body><h1>HTML Heading</h1><p>Some <b>bold</b> and <i>italic</i> &amp; <span style="color:#ff0000">red</span> text.</p><ul><li>One</li><li>Two</li></ul><table><tr><th>H</th><td>V</td></tr></table><p><a href="https://example.org">link</a></p></body></html>`);

/** Markdown with headings, lists, emphasis, code, a quote and a table. */
export const md = (): Uint8Array => enc("# MD Heading\n\nSome **bold** and *italic* and `code`.\n\n- one\n- two\n\n1. first\n2. second\n\n> quoted\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\ncode block\n```\n");

/** Plain text, CSV. */
export const txt = (): Uint8Array => enc("Plain text line one\nline\ttwo\n");
export const csv = (): Uint8Array => enc('name,amount\n"Smith, J",12.5\nLee,7\n');
