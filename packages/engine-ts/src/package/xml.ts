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

/**
 * Optional streaming hooks of `parseXml`. With `onClose` the parser reports each element when it ends, complete with its children.
 * The hook may take the element over by returning true: it is then not added to its parent (a huge `sheetData` never holds all its
 * rows at once). Node counting, depth limits and every error are the same as without the hook.
 */
export interface XmlHooks {
  /** `depth` is the number of ancestors of the element; `parent` is undefined for the root (whose result is ignored: the root is kept). */
  readonly onClose?: (node: XNode, depth: number, parent: XNode | undefined) => boolean;
}

/**
 * Stores one attribute the way every reader expects it. Namespace declarations are dropped (elements are matched by local
 * name instead); the local name is set unless an earlier attribute already took it; the qualified name stays addressable too
 * ("r:id" next to a plain "id" on the same element).
 */
function addAttr(attrs: Record<string, string>, key: string, val: string): void {
  // Namespace declarations carry no data for the readers
  if (key === "xmlns" || key.startsWith("xmlns:")) return;
  const k = local(key);
  // The first attribute with a local name wins; the qualified spelling is always kept
  if (!(k in attrs)) attrs[k] = val;
  if (k !== key) attrs[key] = val;
}

/** Result of reading a well-formed start tag. */
interface QuickTag { readonly raw: string; readonly attrs: Record<string, string>; readonly selfClose: boolean; /** Index of the closing ">". */ readonly end: number }

/**
 * Reads a start tag whose text begins at `start` (just after "<") by looking at character codes. It accepts only the plain shape
 * `name (ws name ws? = ws? "value" | 'value')* ws? /? >` with ASCII names; for anything else it returns `undefined` and the
 * caller's general reader takes over, so unusual or broken markup is treated exactly as before.
 */
function scanStartTag(src: string, start: number, n: number): QuickTag | undefined {
  let p = start;
  // 1. The element name runs to whitespace, "/" or ">"
  for (; p < n; p++) {
    const c = src.charCodeAt(p);
    if (c === 62 || c === 47 || c === 32 || (c >= 9 && c <= 13)) break;
    // Control characters, non-ASCII letters, quotes and "=" in a name are left to the general reader
    if (c < 32 || c >= 128 || c === 34 || c === 39 || c === 61) return undefined;
  }
  if (p === start || p >= n) return undefined;
  const raw = src.slice(start, p);
  const attrs: Record<string, string> = {};
  // 2. Attributes until ">" or "/>"
  for (;;) {
    let c = src.charCodeAt(p);
    // Whitespace between attributes: space, tab, line feed, vertical tab, form feed, carriage return
    while (c === 32 || (c >= 9 && c <= 13)) c = src.charCodeAt(++p);
    if (c === 62) return { raw, attrs, selfClose: false, end: p };
    if (c === 47) return src.charCodeAt(p + 1) === 62 ? { raw, attrs, selfClose: true, end: p + 1 } : undefined;
    if (p >= n) return undefined;
    // Attribute name: up to whitespace or "="
    const nameStart = p;
    for (; p < n; p++) {
      c = src.charCodeAt(p);
      if (c === 61 || c === 32 || (c >= 9 && c <= 13)) break;
      if (c === 62 || c === 47 || c === 34 || c === 39 || c < 32 || c >= 128) return undefined;
    }
    if (p === nameStart || p >= n) return undefined;
    const key = src.slice(nameStart, p);
    // "=" with optional whitespace around it, then a quoted value
    while (c === 32 || (c >= 9 && c <= 13)) c = src.charCodeAt(++p);
    if (c !== 61) return undefined;
    c = src.charCodeAt(++p);
    while (c === 32 || (c >= 9 && c <= 13)) c = src.charCodeAt(++p);
    if (c !== 34 && c !== 39) return undefined;
    const close = src.indexOf(c === 34 ? '"' : "'", p + 1);
    if (close < 0) return undefined;
    addAttr(attrs, key, decode(src.slice(p + 1, close)));
    p = close + 1;
  }
}

/**
 * Parses an XML part into a tree. Well-formed start and end tags take a fast path over character codes; anything else is read
 * by the general reader, so damaged input is judged the same way whichever path it takes (`test/xml-differential.test.ts`).
 */
export function parseXml(src: string, limits: XmlLimits = { maxDepth: 256, maxNodes: 5_000_000 }, hooks?: XmlHooks): XNode {
  // Skip a UTF-8 byte-order mark
  let i = src.charCodeAt(0) === 0xfeff ? 1 : 0;
  const n = src.length;
  // Explicit stack of open elements: parsing is iterative so nesting depth cannot overflow the JS stack
  const stack: XNode[] = [];
  // The qualified name each open element was written with, so a matching end tag is recognised without slicing it out
  const rawStack: string[] = [];
  // Local names by qualified name: the same few names (w:p, w:r, w:t, c, row…) repeat for the whole part
  const names = new Map<string, string>();
  const localOf = (raw: string): string => {
    let name = names.get(raw);
    if (name === undefined) { name = local(raw); names.set(raw, name); }
    return name;
  };
  let root: XNode | undefined;
  let nodes = 0;
  // With a hook, a child joins its parent when it closes (and only if the hook does not take it); without one it joins when it opens
  const onClose = hooks?.onClose;
  /** An element has ended: let the hook take it, otherwise it belongs to its parent. */
  const closed = (node: XNode): void => {
    // `stack` no longer holds the element: its top is the parent, and the stack's length is the element's depth
    const parent = stack[stack.length - 1];
    if (!onClose?.(node, stack.length, parent) && parent) parent.children.push(node);
  };

  while (i < n) {
    // Everything up to the next "<" is character data
    const lt = src.indexOf("<", i);
    if (lt < 0) break;
    // Text outside the root element (whitespace between prolog items) is ignored
    if (lt > i && stack.length) {
      const t = src.slice(i, lt);
      stack[stack.length - 1]!.children.push(decode(t));
    }
    // The character after "<" tells which kind of markup this is
    const next = src.charCodeAt(lt + 1);
    // Comments are skipped entirely
    if (next === 33 /* ! */ && src.startsWith("<!--", lt)) {
      const e = src.indexOf("-->", lt + 4);
      if (e < 0) throw corrupt("unterminated XML comment");
      i = e + 3;
    // CDATA is literal text: no entity decoding
    } else if (next === 33 && src.startsWith("<![CDATA[", lt)) {
      const e = src.indexOf("]]>", lt + 9);
      if (e < 0) throw corrupt("unterminated CDATA");
      if (stack.length) stack[stack.length - 1]!.children.push(src.slice(lt + 9, e));
      i = e + 3;
    // XML declaration and processing instructions carry nothing we render
    } else if (next === 63 /* ? */) {
      const e = src.indexOf("?>", lt + 2);
      if (e < 0) throw corrupt("unterminated XML declaration");
      i = e + 2;
    // DOCTYPE: skipped, honouring one level of [ ... ] internal subset. Entities declared there are never expanded (no entity bombs)
    } else if (next === 33) {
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
    } else if (next === 47 /* / */) {
      // Fast path: the end tag is exactly the name the innermost element was opened with, followed by ">"
      const topRaw = rawStack[rawStack.length - 1];
      if (topRaw !== undefined && src.startsWith(topRaw, lt + 2) && src.charCodeAt(lt + 2 + topRaw.length) === 62 /* > */) {
        const done = stack.pop()!;
        rawStack.pop();
        if (onClose) closed(done);
        i = lt + 3 + topRaw.length;
        continue;
      }
      const e = src.indexOf(">", lt + 2);
      if (e < 0) throw corrupt("unterminated end tag");
      const name = local(src.slice(lt + 2, e).trim());
      // Mismatched or extra end tags mean corrupt input: fail rather than guess
      const top = stack.pop();
      rawStack.pop();
      if (!top || top.name !== name) throw corrupt("mismatched XML tags");
      if (onClose) closed(top);
      i = e + 1;
    } else {
      // Start tag. Well-formed tags are read in one pass over the characters; anything unusual (odd whitespace, attributes
      // without quotes, a name with a slash…) goes through the general reader below, which decides what it means
      const quick = scanStartTag(src, lt + 1, n);
      let node: XNode, selfClose: boolean, end: number, raw: string;
      if (quick) {
        raw = quick.raw;
        node = { name: localOf(raw), attrs: quick.attrs, children: [] };
        selfClose = quick.selfClose;
        end = quick.end;
      } else {
        // Start tag: scan for the closing ">" while ignoring any ">" inside quoted attribute values
        let j = lt + 1, quote = "";
        for (; j < n; j++) {
          const ch = src[j]!;
          if (quote) { if (ch === quote) quote = ""; } else if (ch === '"' || ch === "'") quote = ch; else if (ch === ">") break;
        }
        if (j >= n) throw corrupt("unterminated start tag");
        let body = src.slice(lt + 1, j);
        // "<a/>" has no children and is never pushed on the stack
        selfClose = body.endsWith("/");
        if (selfClose) body = body.slice(0, -1);
        const sp = body.search(/\s/);
        raw = sp < 0 ? body : body.slice(0, sp);
        if (!raw) throw corrupt("empty XML tag name");
        node = { name: localOf(raw), attrs: {}, children: [] };
        if (sp >= 0) {
          // Matches name="value" and name='value' pairs
          const re = /([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
          let m: RegExpExecArray | null;
          const rest = body.slice(sp);
          while ((m = re.exec(rest))) addAttr(node.attrs, m[1]!, decode(m[2] ?? m[3] ?? ""));
        }
        end = j;
      }
      // Node budget: a hostile file with millions of tiny elements cannot exhaust memory
      if (++nodes > limits.maxNodes) throw limitExceeded("maxXmlNodes");
      // Without a hook the child joins its parent at once; with one it joins when it closes (same order: siblings never interleave)
      if (stack.length) { if (!onClose) stack[stack.length - 1]!.children.push(node); }
      // The first top-level element is the root; a second one is invalid
      else if (!root) root = node;
      else throw corrupt("multiple XML roots");
      if (!selfClose) {
        // Depth budget: deeply nested elements are refused (limit error, not a crash)
        if (stack.length >= limits.maxDepth) throw limitExceeded("maxXmlDepth");
        stack.push(node);
        rawStack.push(raw);
      } else if (onClose) closed(node);
      i = end + 1;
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
