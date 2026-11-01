// Formula tokenizer, parser and printer (GridCraft `formula` crate: tokenizer, parser, AST).
// Excel precedence: ':' > negation > '%' > '^' > '* /' > '+ -' > '&' > comparisons.

/** Formula AST. Cell coordinates are 0-based; `abs` flags mark $-anchored parts. */
export type Node =
  | { readonly k: "num"; readonly v: number }
  | { readonly k: "str"; readonly v: string }
  | { readonly k: "bool"; readonly v: boolean }
  | { readonly k: "err"; readonly v: string }
  | { readonly k: "ref"; readonly sheet?: string; readonly r: number; readonly c: number; readonly rAbs: boolean; readonly cAbs: boolean }
  | { readonly k: "range"; readonly sheet?: string; readonly r0: number; readonly c0: number; readonly r1: number; readonly c1: number; readonly abs: readonly [boolean, boolean, boolean, boolean]; readonly whole?: "col" | "row" }
  | { readonly k: "name"; readonly name: string }
  | { readonly k: "un"; readonly op: "-" | "+"; readonly a: Node }
  | { readonly k: "pct"; readonly a: Node }
  | { readonly k: "bin"; readonly op: string; readonly a: Node; readonly b: Node }
  | { readonly k: "call"; readonly name: string; readonly args: readonly Node[] }
  | { readonly k: "arr"; readonly rows: readonly (readonly Node[])[] }
  | { readonly k: "missing" };

/** Thrown for unparsable formulas (shown as #NAME? by the evaluator). */
export class FormulaSyntaxError extends Error {}

type Tok = { t: "num"; v: number } | { t: "str"; v: string } | { t: "err"; v: string } | { t: "ref"; v: string } | { t: "id"; v: string } | { t: "op"; v: string } | { t: "(" } | { t: ")" } | { t: "," } | { t: ";" } | { t: "{" } | { t: "}" };

const ERRORS = ["#DIV/0!", "#N/A", "#NAME?", "#NULL!", "#NUM!", "#REF!", "#VALUE!", "#GETTING_DATA", "#SPILL!", "#CALC!"];
/** Longest formula accepted. */
const MAX_LEN = 8192;

/** Splits formula text into tokens. */
function tokenize(src: string): Tok[] {
  const out: Tok[] = [];
  let i = 0;
  // Sheet-qualified reference: 'My Sheet'!A1, Sheet1!$A$1:$B$2, Sheet1!A:A
  const refRe = /^(?:(?:'(?:[^']|'')+'|[A-Za-z_][\w.]*)!)?(?:\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?|\$?[A-Za-z]{1,3}:\$?[A-Za-z]{1,3}|\$?\d+:\$?\d+)(?![\w(])/;
  // Scan left to right: whitespace, strings, errors, references, numbers, identifiers, operators, punctuation
  while (i < src.length) {
    const ch = src[i]!;
    const rest = src.slice(i);
    if (/\s/.test(ch)) { i++; continue; }
    if (ch === '"') {
      // Strings double their quotes
      let j = i + 1, s = "";
      while (j < src.length) { if (src[j] === '"') { if (src[j + 1] === '"') { s += '"'; j += 2; continue; } break; } s += src[j++]; }
      out.push({ t: "str", v: s });
      i = j + 1;
      continue;
    }
    if (ch === "#") { const e = ERRORS.find((x) => rest.toUpperCase().startsWith(x)); if (!e) throw new FormulaSyntaxError("error literal"); out.push({ t: "err", v: e }); i += e.length; continue; }
    // References win over numbers unless the text is a bare number
    const rm = refRe.exec(rest);
    if (rm && !(/^\d/.test(rest) && !rest.includes(":"))) { out.push({ t: "ref", v: rm[0] }); i += rm[0].length; continue; }
    const nm = /^(\d+\.?\d*|\.\d+)(e[+-]?\d+)?/i.exec(rest);
    if (nm) { out.push({ t: "num", v: Number(nm[0]) }); i += nm[0].length; continue; }
    const id = /^[A-Za-z_\\][\w.]*/.exec(rest);
    if (id) { out.push({ t: "id", v: id[0] }); i += id[0].length; continue; }
    const op = /^(<>|<=|>=|[-+*/^&=<>%:])/.exec(rest);
    if (op) { out.push({ t: "op", v: op[0] }); i += op[0].length; continue; }
    if ("(),;{}".includes(ch)) { out.push({ t: ch as "(" }); i++; continue; }
    throw new FormulaSyntaxError(`unexpected ${ch}`);
  }
  return out;
}

/** Column letters → index. */
function col(s: string): number {
  let n = 0;
  for (const ch of s.toUpperCase()) n = n * 26 + (ch.charCodeAt(0) - 64);
  return n - 1;
}

/** Reference token → ref/range node. */
function refNode(text: string): Node {
  // Split an optional sheet prefix (quoted names unescape doubled quotes)
  let sheet: string | undefined, body = text;
  const bang = text.lastIndexOf("!");
  if (bang >= 0) { sheet = text.slice(0, bang).replace(/^'(.*)'$/, "$1").replace(/''/g, "'"); body = text.slice(bang + 1); }
  const part = (p: string): { r?: number; c?: number; rAbs: boolean; cAbs: boolean } => {
    const m = /^(\$?)([A-Za-z]{1,3})?(\$?)(\d+)?$/.exec(p);
    if (!m) throw new FormulaSyntaxError("reference");
    return { ...(m[2] ? { c: col(m[2]) } : {}), ...(m[4] ? { r: Number(m[4]) - 1 } : {}), cAbs: m[1] === "$", rAbs: m[3] === "$" || (!m[2] && m[1] === "$") };
  };
  // One part is a cell; two parts are a range (whole columns or rows when a part lacks rows or columns)
  const [a, b] = body.split(":");
  const p = part(a!);
  const s = sheet !== undefined ? { sheet } : {};
  if (b === undefined) return { k: "ref", ...s, r: p.r ?? 0, c: p.c ?? 0, rAbs: p.rAbs, cAbs: p.cAbs };
  const q = part(b);
  // Whole columns (A:B) and whole rows (1:3)
  if (p.r === undefined && q.r === undefined) return { k: "range", ...s, r0: 0, r1: 1_048_575, c0: p.c ?? 0, c1: q.c ?? 0, abs: [true, p.cAbs, true, q.cAbs], whole: "col" };
  if (p.c === undefined && q.c === undefined) return { k: "range", ...s, r0: p.r ?? 0, r1: q.r ?? 0, c0: 0, c1: 16_383, abs: [p.rAbs, true, q.rAbs, true], whole: "row" };
  return { k: "range", ...s, r0: Math.min(p.r ?? 0, q.r ?? 0), c0: Math.min(p.c ?? 0, q.c ?? 0), r1: Math.max(p.r ?? 0, q.r ?? 0), c1: Math.max(p.c ?? 0, q.c ?? 0), abs: [p.rAbs, p.cAbs, q.rAbs, q.cAbs] };
}

/** Parses formula text (with or without the leading "="). */
export function parseFormula(text: string): Node {
  if (text.length > MAX_LEN) throw new FormulaSyntaxError("too long");
  const toks = tokenize(text.replace(/^=/, ""));
  let i = 0;
  const peek = (): Tok | undefined => toks[i];
  const isOp = (v: string): boolean => { const t = toks[i]; return t?.t === "op" && t.v === v; };
  const expect = (t: Tok["t"]): void => { if (toks[i]?.t !== t) throw new FormulaSyntaxError(`expected ${t}`); i++; };
  let depth = 0;
  // Precedence climbing, lowest first
  const comparison = (): Node => {
    let a = concat();
    while (["=", "<>", "<", ">", "<=", ">="].some(isOp)) { const op = (toks[i++] as { v: string }).v; a = { k: "bin", op, a, b: concat() }; }
    return a;
  };
  // Precedence climbing: comparison < & < +- < */ < ^ < % < unary
  const concat = (): Node => { let a = additive(); while (isOp("&")) { i++; a = { k: "bin", op: "&", a, b: additive() }; } return a; };
  const additive = (): Node => { let a = mult(); while (isOp("+") || isOp("-")) { const op = (toks[i++] as { v: string }).v; a = { k: "bin", op, a, b: mult() }; } return a; };
  const mult = (): Node => { let a = power(); while (isOp("*") || isOp("/")) { const op = (toks[i++] as { v: string }).v; a = { k: "bin", op, a, b: power() }; } return a; };
  const power = (): Node => { let a = percent(); while (isOp("^")) { i++; a = { k: "bin", op: "^", a, b: percent() }; } return a; };
  const percent = (): Node => { let a = unary(); while (isOp("%")) { i++; a = { k: "pct", a }; } return a; };
  const unary = (): Node => {
    if (isOp("-") || isOp("+")) { const op = (toks[i++] as { v: string }).v as "-" | "+"; return { k: "un", op, a: unary() }; }
    return primary();
  };
  const primary = (): Node => {
    // Recursion guard: deeply nested parentheses in a hostile file
    if (++depth > 256) throw new FormulaSyntaxError("nesting");
    try {
      // Literals, references, parentheses, array constants and function calls
      const t = peek();
      if (!t) throw new FormulaSyntaxError("unexpected end");
      i++;
      switch (t.t) {
        case "num": return { k: "num", v: t.v };
        case "str": return { k: "str", v: t.v };
        case "err": return { k: "err", v: t.v };
        case "ref": {
          const n = refNode(t.v);
          // A:B style range written as two refs joined by ':' (e.g. A1:INDEX(...)) is not supported beyond plain refs
          return n;
        }
        case "(": { const e = comparison(); expect(")"); return e; }
        case "{": {
          // Array constant: rows separated by ';', items by ','
          const rows: Node[][] = [[]];
          while (peek() && peek()!.t !== "}") {
            const tk = peek()!;
            if (tk.t === ",") { i++; continue; }
            if (tk.t === ";") { i++; rows.push([]); continue; }
            rows[rows.length - 1]!.push(unary());
          }
          expect("}");
          return { k: "arr", rows };
        }
        case "id": {
          // Function names drop the _xlfn./_xlws. prefixes; empty arguments are "missing"
          const up = t.v.toUpperCase().replace(/^_XLFN\.|^_XLWS\./, "");
          if (peek()?.t === "(") {
            // Function call: arguments may be empty (missing)
            i++;
            const args: Node[] = [];
            if (peek()?.t === ")") { i++; return { k: "call", name: up, args }; }
            for (;;) {
              if (peek()?.t === "," || peek()?.t === ")") args.push({ k: "missing" }); else args.push(comparison());
              const sep = peek();
              if (sep?.t === ",") { i++; continue; }
              expect(")");
              break;
            }
            return { k: "call", name: up, args };
          }
          if (up === "TRUE" || up === "FALSE") return { k: "bool", v: up === "TRUE" };
          return { k: "name", name: t.v };
        }
        default: throw new FormulaSyntaxError("unexpected token");
      }
    } finally { depth--; }
  };
  // The whole text must be consumed
  const node = comparison();
  if (i < toks.length) throw new FormulaSyntaxError("trailing tokens");
  return node;
}

/** Column index → letters. */
function colText(c: number): string {
  let n = c + 1, s = "";
  while (n > 0) { const m = (n - 1) % 26; s = String.fromCharCode(65 + m) + s; n = Math.floor((n - 1) / 26); }
  return s;
}

/** Moves relative references by (dr, dc) — shared formulas and copied rules (GridCraft formula translation). */
export function shiftNode(n: Node, dr: number, dc: number): Node {
  // Relative parts move by the offset; absolute parts and whole rows/columns stay
  switch (n.k) {
    case "ref": return { ...n, r: n.rAbs ? n.r : n.r + dr, c: n.cAbs ? n.c : n.c + dc };
    case "range": return n.whole ? n : { ...n, r0: n.abs[0] ? n.r0 : n.r0 + dr, c0: n.abs[1] ? n.c0 : n.c0 + dc, r1: n.abs[2] ? n.r1 : n.r1 + dr, c1: n.abs[3] ? n.c1 : n.c1 + dc };
    case "un": case "pct": return { ...n, a: shiftNode(n.a, dr, dc) };
    case "bin": return { ...n, a: shiftNode(n.a, dr, dc), b: shiftNode(n.b, dr, dc) };
    // Composite nodes shift their children
    case "call": return { ...n, args: n.args.map((a) => shiftNode(a, dr, dc)) };
    default: return n;
  }
}

/** Binding strength of binary operators (higher binds tighter). */
const PREC: Readonly<Record<string, number>> = { "=": 1, "<>": 1, "<": 1, ">": 1, "<=": 1, ">=": 1, "&": 2, "+": 3, "-": 3, "*": 4, "/": 4, "^": 5 };

/** Prints a child, adding parentheses when it binds looser than its parent position needs. */
function wrap(n: Node, min: number): string {
  const p = n.k === "bin" ? PREC[n.op] ?? 1 : n.k === "pct" ? 6 : n.k === "un" ? 7 : 9;
  return p < min ? `(${printNode(n)})` : printNode(n);
}

/** Formula text of an AST (for cell info after shared-formula expansion). */
export function printNode(n: Node): string {
  // Sheet names are quoted when they are not a plain identifier
  const sheet = (s?: string): string => (s === undefined ? "" : /^[A-Za-z_][\w.]*$/.test(s) ? `${s}!` : `'${s.replace(/'/g, "''")}'!`);
  const cell = (r: number, c: number, ra: boolean, ca: boolean): string => `${ca ? "$" : ""}${colText(c)}${ra ? "$" : ""}${r + 1}`;
  // Print each node kind back to formula text
  switch (n.k) {
    case "num": return String(n.v);
    case "str": return `"${n.v.replace(/"/g, '""')}"`;
    case "bool": return n.v ? "TRUE" : "FALSE";
    case "err": return n.v;
    case "missing": return "";
    case "name": return n.name;
    case "ref": return sheet(n.sheet) + cell(n.r, n.c, n.rAbs, n.cAbs);
    case "range":
      if (n.whole === "col") return `${sheet(n.sheet)}${n.abs[1] ? "$" : ""}${colText(n.c0)}:${n.abs[3] ? "$" : ""}${colText(n.c1)}`;
      if (n.whole === "row") return `${sheet(n.sheet)}${n.abs[0] ? "$" : ""}${n.r0 + 1}:${n.abs[2] ? "$" : ""}${n.r1 + 1}`;
      return `${sheet(n.sheet)}${cell(n.r0, n.c0, n.abs[0], n.abs[1])}:${cell(n.r1, n.c1, n.abs[2], n.abs[3])}`;
    // Operands are parenthesised when their precedence is lower
    case "un": return `${n.op}${wrap(n.a, 7)}`;
    case "pct": return `${wrap(n.a, 6)}%`;
    case "bin": {
      // Parenthesise children that bind looser than this operator (right side also on ties: left-associative)
      const p = PREC[n.op] ?? 1;
      return `${wrap(n.a, p)}${n.op}${wrap(n.b, p + (n.op === "^" ? 0 : 1))}`;
    }
    case "call": return `${n.name}(${n.args.map(printNode).join(",")})`;
    case "arr": return `{${n.rows.map((r) => r.map(printNode).join(",")).join(";")}}`;
  }
}
