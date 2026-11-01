// Small, hostile-input-safe XML parser for OOXML parts.
// - Iterative (no recursion), so depth cannot overflow the stack; depth and node counts are capped.
// - DOCTYPE is skipped and custom entities are never expanded (no entity-bomb surface).
// - Element and attribute names are reduced to their local part (prefixes differ between producers).
//   If two attributes share a local name, the first one wins; the qualified name ("r:id") is also stored.

import { CorruptDocumentError, LimitError } from "@viewdocs/core";

/** Shorthands keeping parser code compact. */
const corrupt = (reason: string): CorruptDocumentError => new CorruptDocumentError(reason);
const limitExceeded = (limit: string): LimitError => new LimitError(limit);

export interface XNode { name: string; attrs: Record<string, string>; children: (XNode | string)[] }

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

export interface XmlLimits { maxDepth: number; maxNodes: number }

export function parseXml(src: string, limits: XmlLimits = { maxDepth: 256, maxNodes: 5_000_000 }): XNode {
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

// ---- query helpers ----

export function kids(n: XNode | undefined, name?: string): XNode[] {
  // Helpers accept undefined so callers can chain lookups without null checks
  if (!n) return [];
  const out: XNode[] = [];
  for (const c of n.children) if (typeof c !== "string" && (name === undefined || c.name === name)) out.push(c);
  return out;
}
export function kid(n: XNode | undefined, name: string): XNode | undefined {
  if (!n) return undefined;
  for (const c of n.children) if (typeof c !== "string" && c.name === name) return c;
  return undefined;
}
/** Follow a path of child names. */
export function path(n: XNode | undefined, ...names: string[]): XNode | undefined {
  let cur = n;
  for (const nm of names) { cur = kid(cur, nm); if (!cur) return undefined; }
  return cur;
}
export function attr(n: XNode | undefined, name: string): string | undefined { return n?.attrs[name]; }
export function numAttr(n: XNode | undefined, name: string): number | undefined {
  const v = n?.attrs[name];
  if (v === undefined || v === "") return undefined;
  // Non-numeric attribute values become undefined so callers use their defaults
  const x = Number(v);
  return Number.isFinite(x) ? x : undefined;
}
/** Concatenated text of all descendant text nodes. */
export function textOf(n: XNode | undefined): string {
  if (!n) return "";
  let s = "";
  // Iterative depth-first walk collecting text in document order
  const stack: (XNode | string)[] = [...n.children].reverse();
  while (stack.length) {
    // Strings are appended directly; elements expand into their children
    const c = stack.pop()!;
    if (typeof c === "string") s += c;
    else for (let k = c.children.length - 1; k >= 0; k--) stack.push(c.children[k]!);
  }
  return s;
}
/** Boolean toggle attribute as used by OOXML (w:b, w:i): absent val means true. */
export function onOff(n: XNode | undefined): boolean | undefined {
  if (!n) return undefined;
  const v = n.attrs.val;
  // OOXML toggles: <w:b/> with no val means "on"; val 0/false/off/none means "off"
  if (v === undefined) return true;
  return !(v === "0" || v === "false" || v === "off" || v === "none");
}
