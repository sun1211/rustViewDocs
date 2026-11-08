// PDF functions (ISO 32000-2 §7.10): sampled (0), exponential (2), stitching (3) and PostScript calculator (4).
// Used by Separation/DeviceN tint transforms and by shadings. Evaluation is total: bad parameters yield undefined
// at parse time, never an exception at run time; calculator programs and sample tables are size-capped.
// Engine: hayro-interpret function/{mod,type0,type2,type3,type4}.rs (MAX_FUNCTION_DEPTH 64, MAX_FUNCTION_NODES 10,000,
// MAX_CALCULATOR_OPS 10,000, MAX_SAMPLE_VALUES 2^23).

import type { PdfDocument } from "./document.js";
import { PdfStream, dictOf, isArray, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** An evaluable function. */
export interface PdfFunction {
  readonly nIn: number;
  readonly nOut: number;
  /** Evaluates the function; inputs are clipped to the domain, outputs to the range when one is given. */
  eval(input: readonly number[]): number[];
}

/** Nesting limit for stitching functions. */
const MAX_DEPTH = 64;
/** Calculator operations per evaluation. */
const MAX_CALC_OPS = 10_000;
/** Sample values a sampled function may hold. */
const MAX_SAMPLES = 1 << 23;

/** Reads an array of numbers (resolved) from a dictionary entry. */
function numbers(doc: PdfDocument, d: PdfDict, key: string): number[] | undefined {
  // An entry that is not an array of numbers makes the whole parameter unusable
  const a = doc.array(d, key);
  if (!a) return undefined;
  const out: number[] = [];
  for (const v of a) { const n = numberOf(v); if (n === undefined) return undefined; out.push(n); }
  return out;
}

/** Clamps `x` into [lo, hi]. */
const clamp = (x: number, lo: number, hi: number): number => (x < lo ? lo : x > hi ? hi : x);

/** Parses one function, or an array of one-output functions combined into one. Undefined when unusable. */
export function parseFunction(doc: PdfDocument, obj: PdfObj, depth = 0): PdfFunction | undefined {
  if (depth > MAX_DEPTH) return undefined;
  const o = doc.resolve(obj);
  // An array of functions is one function whose outputs are theirs, side by side
  if (isArray(o)) {
    const fns = o.map((x) => parseFunction(doc, x, depth + 1));
    if (fns.length === 0 || fns.some((f) => !f)) return undefined;
    const list = fns as PdfFunction[];
    return { nIn: list[0]!.nIn, nOut: list.length, eval: (x) => list.map((f) => f.eval(x)[0] ?? 0) };
  }
  const d = dictOf(o);
  if (!d) return undefined;
  // The domain is required and bounded (it sizes every later table); the range is optional except for types 0 and 4
  const type = doc.num(d, "FunctionType");
  const domain = numbers(doc, d, "Domain");
  if (!domain || domain.length < 2 || domain.length % 2 !== 0 || domain.length > 64) return undefined;
  // Sampled and calculator functions need a range; for the others it only clips the output
  const range = numbers(doc, d, "Range");
  switch (type) {
    case 0: return o instanceof PdfStream ? sampled(doc, o, domain, range) : undefined;
    case 2: return exponential(doc, d, domain, range);
    case 3: return stitching(doc, d, domain, range, depth);
    case 4: return o instanceof PdfStream ? calculator(doc, o, domain, range) : undefined;
    default: return undefined;
  }
}

/** Clips the inputs to the domain. */
function clipInput(x: readonly number[], domain: readonly number[]): number[] {
  const out: number[] = [];
  for (let i = 0; i < domain.length / 2; i++) out.push(clamp(x[i] ?? 0, domain[i * 2]!, domain[i * 2 + 1]!));
  return out;
}

/** Clips the outputs to the range (when given). */
function clipOutput(y: number[], range: readonly number[] | undefined): number[] {
  if (!range) return y;
  // The range gives the output count; missing outputs read as 0
  const n = range.length / 2;
  const out: number[] = [];
  for (let i = 0; i < n; i++) out.push(clamp(y[i] ?? 0, range[i * 2]!, range[i * 2 + 1]!));
  return out;
}

/** Type 2: C0 + x^N · (C1 − C0). */
function exponential(doc: PdfDocument, d: PdfDict, domain: number[], range: number[] | undefined): PdfFunction | undefined {
  // C0 and C1 default to a ramp from 0 to 1; both must have the same small length
  const c0 = numbers(doc, d, "C0") ?? [0];
  const c1 = numbers(doc, d, "C1") ?? [1];
  const n = doc.num(d, "N") ?? 1;
  if (c0.length === 0 || c0.length !== c1.length || c0.length > 32) return undefined;
  return {
    nIn: 1, nOut: c0.length,
    eval(x) {
      // x^N with 0^0 = 1 and a negative base only for integer N; anything else is 0
      const t = clipInput(x, domain)[0] ?? 0;
      // A non-finite power (a negative base with a fractional exponent) reads as 0
      const p = n === 1 ? t : Math.pow(t, n);
      const f = Number.isFinite(p) ? p : 0;
      return clipOutput(c0.map((a, i) => a + f * (c1[i]! - a)), range);
    },
  };
}

/** Type 3: several functions over consecutive subdomains, each with its own encoding of the input. */
function stitching(doc: PdfDocument, d: PdfDict, domain: number[], range: number[] | undefined, depth: number): PdfFunction | undefined {
  // Stitching needs one function per subdomain, one bound fewer, and two encode values per function
  const fa = doc.array(d, "Functions");
  const bounds = numbers(doc, d, "Bounds") ?? [];
  const encode = numbers(doc, d, "Encode") ?? [];
  if (!fa || fa.length === 0 || fa.length > 256 || bounds.length !== fa.length - 1 || encode.length < fa.length * 2) return undefined;
  // The sub-functions are parsed one level deeper, so nesting is bounded
  const fns = fa.map((f) => parseFunction(doc, f, depth + 1));
  if (fns.some((f) => !f)) return undefined;
  const list = fns as PdfFunction[];
  const lo = domain[0]!, hi = domain[1]!;
  return {
    nIn: 1, nOut: list[0]!.nOut,
    eval(x) {
      const t = clamp(x[0] ?? 0, lo, hi);
      // Find the subdomain k with bounds[k-1] <= t < bounds[k]
      let k = 0;
      while (k < bounds.length && t >= bounds[k]!) k++;
      const a = k === 0 ? lo : bounds[k - 1]!, b = k === bounds.length ? hi : bounds[k]!;
      const e0 = encode[k * 2]!, e1 = encode[k * 2 + 1]!;
      // Map t from [a, b] onto the encoding interval of the chosen function
      const u = b === a ? e0 : e0 + ((t - a) / (b - a)) * (e1 - e0);
      return clipOutput(list[k]!.eval([u]), range);
    },
  };
}

/** Type 0: sampled values with multilinear interpolation (inputs beyond four dimensions use the nearest sample). */
function sampled(doc: PdfDocument, s: PdfStream, domain: number[], range: number[] | undefined): PdfFunction | undefined {
  const size = numbers(doc, s.dict, "Size");
  const bps = doc.num(s.dict, "BitsPerSample") ?? 8;
  const m = domain.length / 2;
  if (!range || !size || size.length !== m || ![1, 2, 4, 8, 12, 16, 24, 32].includes(bps)) return undefined;
  const n = range.length / 2;
  // The table size is a product of file-supplied numbers: bound it before touching the data
  let total = n;
  for (const sz of size) { if (!Number.isInteger(sz) || sz < 1) return undefined; total *= sz; if (total > MAX_SAMPLES) return undefined; }
  const encode = numbers(doc, s.dict, "Encode") ?? size.flatMap((sz) => [0, sz - 1]);
  const decode = numbers(doc, s.dict, "Decode") ?? range;
  if (encode.length < m * 2 || decode.length < n * 2) return undefined;
  const data = doc.bytes(s);
  const maxV = bps === 32 ? 4294967295 : 2 ** bps - 1;
  // Reads sample `index` (of all samples in order) as a number 0..maxV
  const at = (index: number): number => {
    const bit = index * bps;
    let v = 0;
    // Whole bytes for 8, 16, 24 and 32 bits; sub-byte and 12-bit samples are assembled bit by bit
    if (bps >= 8 && bps % 8 === 0) { const o = (bit >> 3); for (let i = 0; i < bps / 8; i++) v = v * 256 + (data[o + i] ?? 0); return v; }
    for (let i = 0; i < bps; i++) { const b = bit + i; v = (v << 1) | (((data[b >> 3] ?? 0) >> (7 - (b & 7))) & 1); }
    return v;
  };
  // Strides: the first input varies fastest
  // Strides: the first input varies fastest, as the samples are stored
  const strides: number[] = [];
  let acc = n;
  for (let i = 0; i < m; i++) { strides.push(acc); acc *= size[i]!; }
  return {
    nIn: m, nOut: n,
    eval(x) {
      // Inputs are clipped to the domain before encoding
      const xin = clipInput(x, domain);
      // Encode each input to a fractional sample position
      const pos: number[] = [];
      for (let i = 0; i < m; i++) {
        const d0 = domain[i * 2]!, d1 = domain[i * 2 + 1]!;
        const e = d1 === d0 ? encode[i * 2]! : encode[i * 2]! + ((xin[i]! - d0) / (d1 - d0)) * (encode[i * 2 + 1]! - encode[i * 2]!);
        pos.push(clamp(e, 0, size[i]! - 1));
      }
      const out: number[] = [];
      // Interpolate each output over the 2^m corners (up to 4 inputs), else take the nearest sample
      for (let j = 0; j < n; j++) {
        let v = 0;
        if (m <= 4) {
          for (let corner = 0; corner < 1 << m; corner++) {
            let w = 1, idx = j;
            for (let i = 0; i < m; i++) {
              const f = Math.floor(pos[i]!), frac = pos[i]! - f, up = (corner >> i) & 1;
              w *= up ? frac : 1 - frac;
              idx += Math.min(size[i]! - 1, f + up) * strides[i]!;
            }
            if (w !== 0) v += w * at(idx);
          }
        } else {
          let idx = j;
          for (let i = 0; i < m; i++) idx += Math.round(pos[i]!) * strides[i]!;
          v = at(idx);
        }
        // Decode the sample into the output range
        out.push(decode[j * 2]! + (v / maxV) * (decode[j * 2 + 1]! - decode[j * 2]!));
      }
      return clipOutput(out, range);
    },
  };
}

/** A parsed calculator program: numbers, operator names, and nested blocks for `if` / `ifelse`. */
type Instr = number | string | { readonly then: readonly Instr[]; readonly otherwise?: readonly Instr[] };

/** Type 4: a PostScript calculator program. */
function calculator(doc: PdfDocument, s: PdfStream, domain: number[], range: number[] | undefined): PdfFunction | undefined {
  if (!range) return undefined;
  // The program is PostScript text, capped at 1 MiB before it is tokenised
  const text = new TextDecoder("latin1").decode(doc.bytes(s, 1 << 20));
  const tokens = text.match(/[{}]|[^\s{}]+/g) ?? [];
  let pos = 0;
  let nodes = 0;
  // Parses a block "{ … }" into instructions; `if` and `ifelse` take the preceding block(s)
  const block = (depth: number): Instr[] | undefined => {
    // A block must start with an opening brace and nest only a bounded number of levels
    if (depth > 32 || tokens[pos] !== "{") return undefined;
    pos++;
    const out: Instr[] = [];
    const blocks: Instr[][] = [];
    for (; pos < tokens.length; ) {
      if (++nodes > 10_000) return undefined;
      const t = tokens[pos]!;
      if (t === "}") { pos++; return out; }
      // A nested block waits for the if or ifelse that follows it
      if (t === "{") { const b = block(depth + 1); if (!b) return undefined; blocks.push(b); continue; }
      pos++;
      if (t === "if") { const b = blocks.pop(); if (!b) return undefined; out.push({ then: b }); continue; }
      if (t === "ifelse") { const b = blocks.pop(), a = blocks.pop(); if (!a || !b) return undefined; out.push({ then: a, otherwise: b }); continue; }
      const n = Number(t);
      // Anything numeric is a number; every other token is an operator name looked up when the program runs
      out.push(Number.isFinite(n) && /^[-+.\d]/.test(t) ? n : t);
    }
    return undefined;
  };
  // A program that does not parse as one balanced block is no function
  const program = block(0);
  if (!program) return undefined;
  const nOut = range.length / 2;
  return {
    nIn: domain.length / 2, nOut,
    eval(x) {
      // The inputs start on the stack; the program leaves the outputs on top
      const stack: number[] = clipInput(x, domain);
      let ops = 0;
      // Runs instructions; the shared counter bounds the whole evaluation
      const run = (code: readonly Instr[]): boolean => {
        for (const ins of code) {
          // One shared counter bounds the whole evaluation, nested branches included
          if (++ops > MAX_CALC_OPS || stack.length > 256) return false;
          if (typeof ins === "number") { stack.push(ins); continue; }
          if (typeof ins === "object") {
            // if/ifelse consume a condition: anything but 0 (false) selects the first branch
            const c = stack.pop();
            const branch = c !== 0 ? ins.then : ins.otherwise;
            if (branch && !run(branch)) return false;
            continue;
          }
          if (!op(ins, stack)) return false;
        }
        return true;
      };
      // Run the program once; a failure (underflow, budget) leaves whatever is on the stack
      run(program);
      // The last nOut stack values are the result (missing ones read as 0)
      const out = stack.slice(-nOut);
      while (out.length < nOut) out.unshift(0);
      return clipOutput(out, range);
    },
  };
}

/** Executes one calculator operator on the stack; false on underflow or an unknown operator. */
function op(name: string, st: number[]): boolean {
  const need = (n: number): boolean => st.length >= n;
  const bin = (f: (a: number, b: number) => number): boolean => { if (!need(2)) return false; const b = st.pop()!, a = st.pop()!; const r = f(a, b); st.push(Number.isFinite(r) ? r : 0); return true; };
  const un = (f: (a: number) => number): boolean => { if (!need(1)) return false; const a = st.pop()!; const r = f(a); st.push(Number.isFinite(r) ? r : 0); return true; };
  switch (name) {
    // Arithmetic operators: a zero divisor or a non-finite result reads as 0 so evaluation never throws
    case "abs": return un(Math.abs);
    case "add": return bin((a, b) => a + b);
    case "sub": return bin((a, b) => a - b);
    case "mul": return bin((a, b) => a * b);
    case "div": return bin((a, b) => (b === 0 ? 0 : a / b));
    case "idiv": return bin((a, b) => (Math.trunc(b) === 0 ? 0 : Math.trunc(Math.trunc(a) / Math.trunc(b))));
    case "mod": return bin((a, b) => (Math.trunc(b) === 0 ? 0 : Math.trunc(a) % Math.trunc(b)));
    case "neg": return un((a) => -a);
    // Trigonometry works in degrees, as PostScript does
    case "atan": return bin((a, b) => { const d = (Math.atan2(a, b) * 180) / Math.PI; return d < 0 ? d + 360 : d; });
    case "ceiling": return un(Math.ceil);
    case "floor": return un(Math.floor);
    case "round": return un((a) => Math.floor(a + 0.5));
    case "truncate": case "cvi": return un(Math.trunc);
    case "cvr": return true;
    case "cos": return un((a) => Math.cos((a * Math.PI) / 180));
    case "sin": return un((a) => Math.sin((a * Math.PI) / 180));
    case "exp": return bin(Math.pow);
    case "ln": return un((a) => (a > 0 ? Math.log(a) : 0));
    case "log": return un((a) => (a > 0 ? Math.log10(a) : 0));
    case "sqrt": return un((a) => (a >= 0 ? Math.sqrt(a) : 0));
    // Bitwise and boolean operators work on truncated integers (true = 1, false = 0)
    case "and": return bin((a, b) => (Math.trunc(a) & Math.trunc(b)));
    case "or": return bin((a, b) => (Math.trunc(a) | Math.trunc(b)));
    case "xor": return bin((a, b) => (Math.trunc(a) ^ Math.trunc(b)));
    case "not": return un((a) => (a === 0 ? 1 : a === 1 ? 0 : ~Math.trunc(a)));
    case "bitshift": return bin((a, b) => { const s = Math.trunc(b); return s >= 0 ? Math.trunc(a) << Math.min(31, s) : Math.trunc(a) >> Math.min(31, -s); });
    // Comparisons push 1 for true and 0 for false
    case "eq": return bin((a, b) => (a === b ? 1 : 0));
    case "ne": return bin((a, b) => (a !== b ? 1 : 0));
    case "gt": return bin((a, b) => (a > b ? 1 : 0));
    case "ge": return bin((a, b) => (a >= b ? 1 : 0));
    case "lt": return bin((a, b) => (a < b ? 1 : 0));
    case "le": return bin((a, b) => (a <= b ? 1 : 0));
    // Stack operators: an underflow (or an index outside the stack) fails the whole evaluation
    case "true": st.push(1); return true;
    case "false": st.push(0); return true;
    case "pop": if (!need(1)) return false; st.pop(); return true;
    case "exch": { if (!need(2)) return false; const b = st.pop()!, a = st.pop()!; st.push(b, a); return true; }
    case "dup": { if (!need(1)) return false; st.push(st[st.length - 1]!); return true; }
    case "copy": {
      if (!need(1)) return false;
      const n = Math.trunc(st.pop()!);
      // Copying n values must not exceed the stack or the cap
      if (n < 0 || n > st.length || st.length + n > 256) return false;
      st.push(...st.slice(st.length - n));
      return true;
    }
    case "index": {
      if (!need(1)) return false;
      const n = Math.trunc(st.pop()!);
      if (n < 0 || n >= st.length) return false;
      st.push(st[st.length - 1 - n]!);
      return true;
    }
    // roll: rotate the top n values by j places (positive j moves them towards the top)
    case "roll": {
      if (!need(2)) return false;
      const j = Math.trunc(st.pop()!), n = Math.trunc(st.pop()!);
      if (n < 0 || n > st.length) return false;
      if (n === 0) return true;
      // Roll the top n values by j positions (positive = towards the top)
      const part = st.splice(st.length - n, n);
      const k = ((j % n) + n) % n;
      st.push(...part.slice(n - k), ...part.slice(0, n - k));
      return true;
    }
    default: return false;
  }
}
