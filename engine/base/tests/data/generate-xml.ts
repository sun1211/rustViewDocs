import { writeFileSync } from "node:fs";
const { parseXml } = await import(`${process.cwd()}/packages/engine-ts/src/package/xml.ts`);
/** A small deterministic random generator (mulberry32), so a failing case can be replayed from its seed. */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

/** Pieces that appear in real OOXML parts and in hostile ones. */
const NAMES = ["w:p", "w:r", "w:t", "c", "row", "a:blip", "x", "ns:item", "r", "v"];
const ATTRS = ["r", "t", "s", "w:val", "r:id", "xml:space", "id", "val", "xmlns:w", "xmlns", "constructor", "a:b:c"];
const VALUES = ["1", "A1", "", "a b", "x &amp; y", "&lt;&gt;&quot;&apos;", "&#65;&#x42;", "&#0;", "&unknown;", "it's", 'say "hi"', "a>b", "日本語", "x/"];
const SPACES = [" ", "  ", "\t", "\n", "\r\n", " ", " "];

/** One random document: mostly well-formed, with a chance of damage at each step. */
function randomDocument(next: () => number, damaged: boolean): string {
  // With `damaged` off every probability of damage is zero: the document is well-formed, only written in different styles
  const D = damaged ? 1 : 0;
  const pick = <T,>(xs: readonly T[]): T => xs[Math.floor(next() * xs.length)]!;
  const out: string[] = [];
  if (next() < 0.3) out.push(`<?xml version="1.0" encoding="UTF-8" standalone="yes"?>${pick(SPACES)}`);
  if (next() < 0.1) out.push("<!DOCTYPE x [<!ENTITY e 'v'>]>");
  // Nearly always one root element around the content, so most documents are read to the end
  const rooted = !damaged || next() < 0.92;
  if (rooted) out.push(`<root${pick(["", ' xmlns:w="urn:w"', ' a="1" b=\'2\'', "  "])}>`);
  const open: string[] = [];
  const steps = 1 + Math.floor(next() * 60);
  for (let i = 0; i < steps; i++) {
    const r = next();
    if (r < 0.45) {
      // A start tag with attributes, sometimes written oddly
      const name = pick(NAMES);
      let tag = `<${name}`;
      const attrCount = Math.floor(next() * 4);
      for (let a = 0; a < attrCount; a++) {
        const q = next() < 0.85 ? '"' : "'";
        const value = pick(VALUES);
        const eq = next() < 0.9 ? "=" : pick([" = ", "= ", " ="]);
        // Damage: a missing value, an unquoted value, a stray character after the value
        const damage = next();
        if (damage < 0.02 * D) tag += `${pick(SPACES)}${pick(ATTRS)}`;
        else if (damage < 0.04 * D) tag += `${pick(SPACES)}${pick(ATTRS)}=${value.replace(/\W/g, "")}`;
        else if (damage < 0.05 * D) tag += `${pick(SPACES)}${pick(ATTRS)}${eq}${q}${value.split(q).join("")}${q}!`;
        else tag += `${pick(next() < 0.9 ? [" "] : SPACES)}${pick(ATTRS)}${eq}${q}${value.split(q).join("")}${q}`;
      }
      const end = next();
      if (end < 0.2) { tag += next() < 0.8 ? "/>" : " />"; out.push(tag); }
      else { out.push(tag + (end < 1 - 0.03 * D ? ">" : "/ >")); open.push(name); }
    } else if (r < 0.75 && open.length) {
      // An end tag: usually right, sometimes padded, with another prefix, or wrong
      const name = open.pop()!;
      const d = next();
      out.push(d < 0.94 ? `</${name}>` : d < 0.97 ? `</${name} >` : d < 1 - 0.015 * D ? `</${name.slice(name.indexOf(":") + 1)}>` : `</${pick(NAMES)}>`);
    } else if (r < 1 - 0.04 * D) {
      out.push(pick(["text", " ", "a &amp; b", "&#10;", "x\n y", "<![CDATA[<raw>&amp;]]>", "<!-- note -->", " "]));
    } else {
      out.push(pick(["<?pi data?>", "<!-- c -->", "<", "<>", "< a>", "<a b", '<a b="1>', "</", "<!", "&", "<![CDATA[", "<a\u0001b>"]));
    }
  }
  // Mostly close what is open, so many documents are complete
  if (!damaged || next() < 0.9) while (open.length) out.push(`</${open.pop()!}>`);
  if (rooted && (!damaged || next() < 0.95)) out.push("</root>");
  return out.join("");
}


type N = any;
const tree = (n: N): N => typeof n === "string" ? n : { n: n.name, a: Object.entries(n.attrs), c: n.children.map(tree) };
const takes = (name: string, depth: number) => depth >= 1 && (name === "row" || (name === "c" && depth === 2) || name === "t");
const fail = (e: any) => ({ e: e.constructor.name, m: e.message });
function run(doc: string, limits?: any) {
  let plain: any, hooked: any;
  try { plain = { t: tree(parseXml(doc, limits)) }; } catch (e) { plain = fail(e); }
  const handed: any[] = [];
  try { const r = parseXml(doc, limits, { onClose: (node: N, depth: number) => { if (takes(node.name, depth)) { handed.push(tree(node)); return true; } return false; } }); hooked = { t: tree(r), h: handed }; } catch (e) { hooked = fail(e); }
  return { doc, depth: limits?.maxDepth ?? 256, nodes: limits?.maxNodes ?? 5000000, plain, hooked };
}
const sample: any[] = [], full: any[] = [];
for (const [seed, damaged] of [[20261105, true], [77, false], [5150, true], [4242, false]] as const) {
  const next = rng(seed);
  for (let n = 0; n < 8000; n++) { const r = run(randomDocument(next, damaged)); full.push(r); if (n < 250) sample.push(r); }
}
const rows = Array.from({ length: 50 }, (_v, r) => `<row r="${r + 1}" spans="1:3"><c r="A${r + 1}" t="inlineStr"><is><t xml:space="preserve">Item &amp; ${r}</t></is></c><c r="B${r + 1}" s="2"><v>${r * 3}</v></c></row>`);
const sheet = `<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rows.join("")}</sheetData></worksheet>`;
const deep = "<a>".repeat(300) + "</a>".repeat(300);
const real = [run(sheet), run(sheet, { maxDepth: 256, maxNodes: 40 }), run(deep, { maxDepth: 256, maxNodes: 1000 })];
const lines = (x: any[]) => x.map((v) => JSON.stringify(v)).join("\n") + "\n";
writeFileSync(process.argv.at(-2)!, lines([...real, ...sample]));
writeFileSync(process.argv.at(-1)!, lines([...real, ...full]));
