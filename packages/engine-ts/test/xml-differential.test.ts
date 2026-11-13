// [F-PERF-04] [F-PERF-20] The XML parser's fast paths read every document exactly as the general reader does: a differential test against
// a verbatim copy of the parser as it was before they existed, on well-formed documents and on damaged ones.
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, LimitError } from "@viewdocs/core";
import { parseXml, type XNode, type XmlLimits } from "../src/package/xml.js";

// ---- the reference: the parser before the fast paths (kept as it was, so any difference is a regression) ----
const corrupt = (reason: string): CorruptDocumentError => new CorruptDocumentError(reason);
const limitExceeded = (limit: string): LimitError => new LimitError(limit);
const ENT: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

function decode(s: string): string {
  // Fast path: most text has no entities
  if (s.indexOf("&") < 0) return s;
  // Matches &amp; style names, &#10; decimal and &#xA; hex references; unknown names are left untouched on purpose
  return s.replace(/&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);/g, (m, e: string) => {
    // Numeric reference: reject 0, surrogates and out-of-range code points instead of throwing
    if (e[0] === "#") {
      const cp = e[1] === "x" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      return cp > 0 && cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff) ? String.fromCodePoint(cp) : "";
    }
    return ENT[e] ?? m;
  });
}

const local = (n: string) => { const i = n.indexOf(":"); return i < 0 ? n : n.slice(i + 1); };


export function parseXmlReference(src: string, limits: XmlLimits = { maxDepth: 256, maxNodes: 5_000_000 }): XNode {
  // Skip a UTF-8 byte-order mark
  let i = src.charCodeAt(0) === 0xfeff ? 1 : 0;
  const n = src.length;
  // Explicit stack of open elements: parsing is iterative so nesting depth cannot overflow the JS stack
  const stack: XNode[] = [];
  let root: XNode | undefined;
  let nodes = 0;

  while (i < n) {
    // Everything up to the next "<" is character data
    const lt = src.indexOf("<", i);
    if (lt < 0) break;
    // Text outside the root element (whitespace between prolog items) is ignored
    if (lt > i && stack.length) {
      const t = src.slice(i, lt);
      stack[stack.length - 1]!.children.push(decode(t));
    }
    // Comments are skipped entirely
    if (src.startsWith("<!--", lt)) {
      const e = src.indexOf("-->", lt + 4);
      if (e < 0) throw corrupt("unterminated XML comment");
      i = e + 3;
    // CDATA is literal text: no entity decoding
    } else if (src.startsWith("<![CDATA[", lt)) {
      const e = src.indexOf("]]>", lt + 9);
      if (e < 0) throw corrupt("unterminated CDATA");
      if (stack.length) stack[stack.length - 1]!.children.push(src.slice(lt + 9, e));
      i = e + 3;
    // XML declaration and processing instructions carry nothing we render
    } else if (src.startsWith("<?", lt)) {
      const e = src.indexOf("?>", lt + 2);
      if (e < 0) throw corrupt("unterminated XML declaration");
      i = e + 2;
    // DOCTYPE: skipped, honouring one level of [ ... ] internal subset. Entities declared there are never expanded (no entity bombs)
    } else if (src.startsWith("<!", lt)) {
      // DOCTYPE: skip, honouring one level of [ ... ] internal subset.
      let j = lt + 2, depth = 0;
      for (; j < n; j++) {
        const ch = src[j];
        if (ch === "[") depth++;
        else if (ch === "]") depth--;
        else if (ch === ">" && depth <= 0) break;
      }
      if (j >= n) throw corrupt("unterminated DOCTYPE");
      i = j + 1;
    // End tag: must match the innermost open element, otherwise the document is malformed
    } else if (src[lt + 1] === "/") {
      const e = src.indexOf(">", lt + 2);
      if (e < 0) throw corrupt("unterminated end tag");
      const name = local(src.slice(lt + 2, e).trim());
      // Mismatched or extra end tags mean corrupt input: fail rather than guess
      const top = stack.pop();
      if (!top || top.name !== name) throw corrupt("mismatched XML tags");
      i = e + 1;
    } else {
      // Start tag: scan to the closing '>' while skipping quoted attribute values.
      // Start tag: scan for the closing ">" while ignoring any ">" inside quoted attribute values
      let j = lt + 1, quote = "";
      for (; j < n; j++) {
        const ch = src[j]!;
        if (quote) { if (ch === quote) quote = ""; } else if (ch === '"' || ch === "'") quote = ch; else if (ch === ">") break;
      }
      if (j >= n) throw corrupt("unterminated start tag");
      let body = src.slice(lt + 1, j);
      // "<a/>" has no children and is never pushed on the stack
      const selfClose = body.endsWith("/");
      if (selfClose) body = body.slice(0, -1);
      const sp = body.search(/\s/);
      const rawName = sp < 0 ? body : body.slice(0, sp);
      if (!rawName) throw corrupt("empty XML tag name");
      const node: XNode = { name: local(rawName), attrs: {}, children: [] };
      if (sp >= 0) {
        // Matches name="value" and name='value' pairs
        const re = /([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
        let m: RegExpExecArray | null;
        const rest = body.slice(sp);
        while ((m = re.exec(rest))) {
          const key = m[1]!;
          // Namespace declarations are dropped: element names are matched by local name instead
          if (key === "xmlns" || key.startsWith("xmlns:")) continue;
          const k = local(key);
          const val = decode(m[2] ?? m[3] ?? "");
          if (!(k in node.attrs)) node.attrs[k] = val;
          // Prefixed names stay addressable too ("r:id" vs a plain "id" on the same element).
          if (k !== key) node.attrs[key] = val;
        }
      }
      // Node budget: a hostile file with millions of tiny elements cannot exhaust memory
      if (++nodes > limits.maxNodes) throw limitExceeded("maxXmlNodes");
      if (stack.length) stack[stack.length - 1]!.children.push(node);
      // The first top-level element is the root; a second one is invalid
      else if (!root) root = node;
      else throw corrupt("multiple XML roots");
      if (!selfClose) {
        // Depth budget: deeply nested elements are refused (limit error, not a crash)
        if (stack.length >= limits.maxDepth) throw limitExceeded("maxXmlDepth");
        stack.push(node);
      }
      i = j + 1;
    }
  }
  // Input ended while elements were still open
  if (stack.length) throw corrupt("unclosed XML element");
  if (!root) throw corrupt("empty XML document");
  return root;
}


// ---- the comparison ----

/** What a parse produced: the tree, or the kind of error and its message. */
function outcome(parse: (s: string, l?: XmlLimits) => XNode, src: string, limits?: XmlLimits): unknown {
  try { return parse(src, limits); } catch (e) { return { error: (e as Error).constructor.name, message: (e as Error).message }; }
}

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

describe("parseXml fast paths", () => {
  it("[F-PERF-04] reads 8,000 random damaged documents exactly like the reference parser (same tree or same error)", () => {
    // A fixed seed keeps the run repeatable; a failure names the case and prints the document
    const next = rng(20261105);
    for (let n = 0; n < 8000; n++) {
      const doc = randomDocument(next, true);
      // toEqual compares the whole tree (names, attribute objects, children) or the error kind and message
      expect(outcome(parseXml, doc), `case ${n}: ${doc}`).toEqual(outcome(parseXmlReference, doc));
    }
  });

  it("[F-PERF-04] reads 8,000 random well-formed documents (odd whitespace, quoting, entities) exactly like the reference parser", () => {
    // Same comparison, but the documents are complete, so the whole tree (not just a prefix up to an error) is checked
    const next = rng(77);
    let parsed = 0;
    for (let n = 0; n < 8000; n++) {
      const doc = randomDocument(next, false);
      const expected = outcome(parseXmlReference, doc);
      expect(outcome(parseXml, doc), `case ${n}: ${doc}`).toEqual(expected);
      if (!(expected as { error?: string }).error) parsed++;
    }
    // The generator really produces documents the parser accepts (otherwise the comparison above would prove little)
    expect(parsed).toBeGreaterThan(6000);
  });

  it("[F-PERF-04] gives the same trees on real-looking parts and the same limit errors", () => {
    const rows = Array.from({ length: 50 }, (_v, r) => `<row r="${r + 1}" spans="1:3"><c r="A${r + 1}" t="inlineStr"><is><t xml:space="preserve">Item &amp; ${r}</t></is></c><c r="B${r + 1}" s="2"><v>${r * 3}</v></c></row>`);
    const sheet = `<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rows.join("")}</sheetData></worksheet>`;
    expect(parseXml(sheet)).toEqual(parseXmlReference(sheet));
    // Depth and node budgets are enforced the same way
    const deep = "<a>".repeat(300) + "</a>".repeat(300);
    expect(outcome(parseXml, deep, { maxDepth: 256, maxNodes: 1000 })).toEqual(outcome(parseXmlReference, deep, { maxDepth: 256, maxNodes: 1000 }));
    expect(outcome(parseXml, sheet, { maxDepth: 256, maxNodes: 40 })).toEqual(outcome(parseXmlReference, sheet, { maxDepth: 256, maxNodes: 40 }));
  });
});

// ---- streaming hooks (F-PERF-20) ----

/** Elements taken over by the hook in these tests: some names at some depths, nested ones included. */
// (the root is never taken: it is what the parse returns)
const takes = (name: string, depth: number): boolean => depth >= 1 && (name === "row" || (name === "c" && depth === 2) || name === "t");

/**
 * What the hooked parse must give, worked out from the reference tree: the tree without the elements the hook takes, and the elements
 * the hook sees, in the order they close (children before parents), each without the elements taken from inside it earlier.
 */
function expectedWithHook(root: XNode): { readonly tree: XNode; readonly handed: XNode[] } {
  // The elements the hook takes, collected in the order they close
  const handed: XNode[] = [];
  // Post-order: a taken element is complete (minus what was taken inside it) when it is handed over
  const prune = (node: XNode, depth: number): XNode => {
    // Text stays where it is; element children are pruned first, then kept or handed over
    const children: (XNode | string)[] = [];
    for (const c of node.children) {
      if (typeof c === "string") { children.push(c); continue; }
      const kept = prune(c, depth + 1);
      // A taken element goes to the hook list instead of its parent, in closing order
      if (takes(c.name, depth + 1)) handed.push(kept); else children.push(kept);
    }
    return { name: node.name, attrs: node.attrs, children };
  };
  return { tree: prune(root, 0), handed };
}

describe("parseXml streaming hooks", () => {
  /** Parses with a hook that takes `takes` elements; returns the tree and what the hook was given, or the error. */
  function hooked(src: string, limits?: XmlLimits): unknown {
    // The hook takes the elements `takes` names and notes them; an error is returned as data, like the reference's
    const handed: XNode[] = [];
    try {
      const tree = parseXml(src, limits, { onClose: (node, depth) => { if (takes(node.name, depth)) { handed.push(node); return true; } return false; } });
      return { tree, handed };
    } catch (e) { return { error: (e as Error).constructor.name, message: (e as Error).message }; }
  }
  /** The same through the reference: its error, or the expected tree and hand-overs. */
  function reference(src: string, limits?: XmlLimits): unknown {
    const r = outcome(parseXmlReference, src, limits) as XNode | { error: string };
    return "error" in r ? r : expectedWithHook(r as XNode);
  }

  it("[F-PERF-20] a hook that takes elements gives the reference tree without them and sees them complete, on 8,000 damaged documents", () => {
    // The hook is invisible except for what it takes: same errors, same tree, same order of closing
    const next = rng(5150);
    for (let n = 0; n < 8000; n++) {
      const doc = randomDocument(next, true);
      expect(hooked(doc), `case ${n}: ${doc}`).toEqual(reference(doc));
    }
  });

  it("[F-PERF-20] the same on 8,000 well-formed documents, of which most are read to the end", () => {
    // Complete documents, so the whole tree and every hand-over is compared (not only a prefix before an error)
    const next = rng(4242);
    let handedSome = 0;
    for (let n = 0; n < 8000; n++) {
      const doc = randomDocument(next, false);
      const got = hooked(doc), want = reference(doc);
      expect(got, `case ${n}: ${doc}`).toEqual(want);
      if ((got as { handed?: unknown[] }).handed?.length) handedSome++;
    }
    // The generator makes documents with elements the hook takes (otherwise the comparison proves little)
    expect(handedSome).toBeGreaterThan(2000);
  });

  it("[F-PERF-20] a hook that takes nothing changes nothing, and limits and node counts behave as without a hook", () => {
    const rows = Array.from({ length: 50 }, (_v, r) => `<row r="${r + 1}"><c r="A${r + 1}"><v>${r}</v></c></row>`);
    const sheet = `<worksheet><sheetData>${rows.join("")}</sheetData></worksheet>`;
    // A hook that returns false keeps every element: the tree is the plain one
    expect(parseXml(sheet, undefined, { onClose: () => false })).toEqual(parseXml(sheet));
    // Elements taken over still count toward the node budget, and depth is still bounded
    const taker = { onClose: () => true };
    expect(outcome((s, l) => parseXml(s, l, taker), sheet, { maxDepth: 256, maxNodes: 40 })).toEqual(outcome(parseXmlReference, sheet, { maxDepth: 256, maxNodes: 40 }));
    const deep = "<a>".repeat(300) + "</a>".repeat(300);
    expect(outcome((s, l) => parseXml(s, l, taker), deep, { maxDepth: 256, maxNodes: 1000 })).toEqual(outcome(parseXmlReference, deep, { maxDepth: 256, maxNodes: 1000 }));
  });
});

