// Excel number-format engine (en-US), a TypeScript port of the behaviour documented for GridCraft `numfmt`.
// Supports: General, digit placeholders (0 # ?), thousands, scaling commas, percent, scientific,
// simple fractions, dates/times (incl. elapsed [h]), sections with conditions, colours, text (@).

export interface Formatted { text: string; color?: string | undefined }

const BUILTIN: Record<number, string> = {
  0: "General", 1: "0", 2: "0.00", 3: "#,##0", 4: "#,##0.00", 9: "0%", 10: "0.00%", 11: "0.00E+00",
  12: "# ?/?", 13: "# ??/??", 14: "m/d/yyyy", 15: "d-mmm-yy", 16: "d-mmm", 17: "mmm-yy",
  18: "h:mm AM/PM", 19: "h:mm:ss AM/PM", 20: "h:mm", 21: "h:mm:ss", 22: "m/d/yyyy h:mm",
  37: "#,##0 ;(#,##0)", 38: "#,##0 ;[Red](#,##0)", 39: "#,##0.00;(#,##0.00)", 40: "#,##0.00;[Red](#,##0.00)",
  41: '_(* #,##0_);_(* \\(#,##0\\);_(* "-"_);_(@_)', 42: '_($* #,##0_);_($* \\(#,##0\\);_($* "-"_);_(@_)',
  43: '_(* #,##0.00_);_(* \\(#,##0.00\\);_(* "-"??_);_(@_)', 44: '_($* #,##0.00_);_($* \\(#,##0.00\\);_($* "-"??_);_(@_)',
  45: "mm:ss", 46: "[h]:mm:ss", 47: "mmss.0", 48: "##0.0E+0", 49: "@",
};

export function builtinFormat(id: number): string | undefined { return BUILTIN[id]; }

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const COLORS: Record<string, string> = {
  black: "#000000", blue: "#0000ff", cyan: "#00ffff", green: "#00ff00", magenta: "#ff00ff", red: "#ff0000", white: "#ffffff", yellow: "#ffff00",
};

// ---- parsing a format code into sections ----

type Tok =
  | { k: "lit"; s: string }
  | { k: "ph"; c: "0" | "#" | "?" }
  | { k: "dot" } | { k: "comma" } | { k: "pct" } | { k: "slash" } | { k: "text" }
  | { k: "exp"; sign: boolean }
  | { k: "date"; c: string; n: number }       // y m d h s with run length
  | { k: "ampm"; long: boolean }
  | { k: "elapsed"; c: "h" | "m" | "s"; n: number }
  | { k: "frac"; n: number };                  // .0 / .00 after seconds

interface Section {
  toks: Tok[];
  color?: string | undefined;
  cond?: { op: string; value: number } | undefined;
  isDate: boolean;
  isText: boolean;
}

function splitSections(code: string): string[] {
  const out: string[] = [];
  // Split on ";" but not inside quotes, brackets ([Red], [$-409]) or after a backslash
  let cur = "", q = false, br = false;
  for (let i = 0; i < code.length; i++) {
    const ch = code[i]!;
    // A backslash escapes the next character, including ";"
    if (ch === "\\" && !q) { cur += ch + (code[i + 1] ?? ""); i++; continue; }
    if (ch === '"') q = !q;
    else if (!q && ch === "[") br = true;
    else if (!q && ch === "]") br = false;
    if (ch === ";" && !q && !br) { out.push(cur); cur = ""; } else cur += ch;
  }
  out.push(cur);
  return out;
}

function parseSection(src: string): Section {
  const toks: Tok[] = [];
  // Section state: colour tag, condition such as [>100], and whether the section formats dates or text
  let color: string | undefined, cond: Section["cond"], isDate = false, isText = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i]!;
    const lower = ch.toLowerCase();
    // Quoted text is copied literally
    if (ch === '"') {
      const e = src.indexOf('"', i + 1);
      const end = e < 0 ? src.length : e;
      toks.push({ k: "lit", s: src.slice(i + 1, end) });
      i = end;
    } else if (ch === "\\") { toks.push({ k: "lit", s: src[i + 1] ?? "" }); i++; }
    // "_x" reserves the width of x: a space is close enough for plain-text output
    else if (ch === "_") { toks.push({ k: "lit", s: " " }); i++; }
    // "*x" repeats x to fill the cell; fill is a painter concern, so it is skipped here
    else if (ch === "*") { i++; }
    // Bracket tags: colour names, conditions, elapsed time ([h]) and currency/locale ([$$-409])
    else if (ch === "[") {
      const e = src.indexOf("]", i);
      const body = e < 0 ? src.slice(i + 1) : src.slice(i + 1, e);
      i = e < 0 ? src.length : e;
      const lc = body.toLowerCase();
      if (COLORS[lc]) color = COLORS[lc];
      else if (/^color\s*\d+$/.test(lc)) color = undefined;
      else if (/^(h+|m+|s+)$/.test(lc)) { toks.push({ k: "elapsed", c: lc[0] as "h" | "m" | "s", n: lc.length }); isDate = true; }
      else {
        // Matches a condition such as [>=100] or [<0]
        const m = /^(<=|>=|<>|<|>|=)\s*(-?[\d.]+)$/.exec(body);
        if (m) cond = { op: m[1]!, value: Number(m[2]) };
        else if (body.startsWith("$")) { const cur = body.slice(1).split("-")[0] ?? ""; if (cur) toks.push({ k: "lit", s: cur }); }
      }
    }
    else if (ch === "0" || ch === "#" || ch === "?") toks.push({ k: "ph", c: ch });
    else if (ch === ".") toks.push({ k: "dot" });
    else if (ch === ",") toks.push({ k: "comma" });
    else if (ch === "%") toks.push({ k: "pct" });
    else if (ch === "/") toks.push({ k: "slash" });
    else if (ch === "@") { toks.push({ k: "text" }); isText = true; }
    // E+ / E- starts the exponent part of a scientific format (only after a digit placeholder)
    else if ((lower === "e") && (src[i + 1] === "+" || src[i + 1] === "-") && toks.some((t) => t.k === "ph")) {
      toks.push({ k: "exp", sign: src[i + 1] === "+" }); i++;
    }
    // AM/PM and A/P switch hours to the 12-hour clock
    else if (lower === "a" && /^a\/p/i.test(src.slice(i, i + 3))) { toks.push({ k: "ampm", long: false }); i += 2; isDate = true; }
    else if (lower === "a" && /^am\/pm/i.test(src.slice(i, i + 5))) { toks.push({ k: "ampm", long: true }); i += 4; isDate = true; }
    // Date/time letters: count the run length (yy vs yyyy, m vs mm vs mmm)
    else if ("ymdhs".includes(lower)) {
      let n = 1;
      while (src[i + n]?.toLowerCase() === lower) n++;
      toks.push({ k: "date", c: lower, n });
      i += n - 1;
      isDate = true;
    }
    else toks.push({ k: "lit", s: ch });
  }
  // A '.0' right after seconds is fractional seconds, not a decimal point.
  // A "." after seconds followed by zeros is fractional seconds, not a decimal point
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i]!;
    if (t.k === "dot" && isDate && toks[i - 1]?.k === "date" && (toks[i - 1] as { c: string }).c === "s") {
      let n = 0;
      while (toks[i + 1 + n]?.k === "ph") n++;
      if (n > 0) { toks.splice(i, 1 + n, { k: "frac", n }); }
    }
  }
  return { toks, color, cond, isDate, isText };
}

const cache = new Map<string, Section[]>();
function sections(code: string): Section[] {
  // Parsed sections are cached per format code
  let s = cache.get(code);
  if (!s) {
    s = splitSections(code).map(parseSection);
    // Bound the cache so a file with thousands of distinct codes cannot grow memory without limit
    if (cache.size > 2000) cache.clear();
    cache.set(code, s);
  }
  return s;
}

export function isDateFormat(code: string): boolean {
  if (code === "General") return false;
  const s = sections(code);
  return s.some((x) => x.isDate);
}

// ---- number rendering ----

function roundTo(x: number, d: number): string {
  if (!Number.isFinite(x)) return String(x);
  // Beyond 15 digits doubles carry no extra precision
  if (d > 15) return x.toFixed(15);
  // Decimal shift by exponent notation avoids binary errors: 1.005 -> 1.01 like Excel, where toFixed gives 1.00
  const r = Number(Math.round(Number(`${x}e${d}`)) + `e-${d}`);
  return (Number.isFinite(r) ? r : x).toFixed(d);
}

export function generalNumber(v: number): string {
  // Zero never uses scientific notation
  if (v === 0) return "0";
  if (!Number.isFinite(v)) return "#NUM!";
  const a = Math.abs(v);
  // General switches to scientific for very large or very small values
  if (a >= 1e11 || a < 1e-9) {
    const [m, e] = v.toExponential(5).split("e") as [string, string];
    const mant = m.includes(".") ? m.replace(/0+$/, "").replace(/\.$/, "") : m;
    const exp = Number(e);
    return `${mant}E${exp < 0 ? "-" : "+"}${Math.abs(exp).toString().padStart(2, "0")}`;
  }
  // General shows at most ~10 significant digits and no trailing zeros
  return String(Number(v.toPrecision(10)));
}

function group(intStr: string): string {
  return intStr.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

function formatNumberSection(sec: Section, value: number): string {
  const toks = sec.toks;
  // The sign is handled by the caller (section choice); work with the magnitude
  let v = Math.abs(value);
  // Each % multiplies the value by 100
  const pctCount = toks.filter((t) => t.k === "pct").length;
  v *= Math.pow(100, pctCount);
  const hasExp = toks.some((t) => t.k === "exp");
  const slashIdx = toks.findIndex((t) => t.k === "slash");

  // Scaling commas: commas after the last placeholder (before a dot or the end) divide by 1000 each.
  // Scaling commas (after the last digit placeholder) each divide by 1000: 0.0,, shows millions
  let lastPh = -1;
  toks.forEach((t, i) => { if (t.k === "ph") lastPh = i; });
  let scale = 0;
  for (let i = lastPh + 1; i < toks.length && toks[i]!.k === "comma"; i++) scale++;
  const dotIdx = toks.findIndex((t) => t.k === "dot");
  if (dotIdx >= 0) {
    // commas immediately before the dot, right after the last integer placeholder
    // Last digit placeholder before the decimal point: commas after it scale instead of separating
    let lastIntPh = -1;
    for (let i = 0; i < dotIdx; i++) if (toks[i]!.k === "ph") lastIntPh = i;
    let j = lastIntPh + 1, c = 0;
    while (j < dotIdx && toks[j]!.k === "comma") { c++; j++; }
    if (j === dotIdx) scale = Math.max(scale, c);
  }
  v /= Math.pow(1000, scale);
  // A comma between digit placeholders means "thousands separator"; one after them means scale
  const isScaleComma = (i: number): boolean => {
    // After every digit placeholder: a scaling comma
    if (i > lastPh && lastPh >= 0) return true;
    if (dotIdx >= 0 && i < dotIdx) {
      let lastIntPh = -1;
      for (let k = 0; k < dotIdx; k++) if (toks[k]!.k === "ph") lastIntPh = k;
      // A comma right after the integer digits (before the dot) is a scaling comma
      return i > lastIntPh;
    }
    return false;
  };
  const thousands = toks.some((t, i) => t.k === "comma" && !isScaleComma(i));

  // A slash between digit placeholders means a fraction format
  if (slashIdx >= 0 && !hasExp) return formatFraction(toks, slashIdx, v);

  // Scientific: split mantissa and exponent parts
  const expIdx = toks.findIndex((t) => t.k === "exp");
  const mantToks = hasExp ? toks.slice(0, expIdx) : toks;
  const expToks = hasExp ? toks.slice(expIdx + 1) : [];
  let expPart = "";
  if (hasExp) {
    const e = toks[expIdx] as { sign: boolean };
    const digits = expToks.filter((t) => t.k === "ph").length;
    let exp = v === 0 ? 0 : Math.floor(Math.log10(v));
    const mantInt = mantToks.slice(0, mantToks.findIndex((t) => t.k === "dot") < 0 ? undefined : mantToks.findIndex((t) => t.k === "dot")).filter((t) => t.k === "ph").length;
    // Engineering formats (##0.0E+0) use exponents that are multiples of the integer digit count
    if (mantInt > 1) exp = Math.floor(exp / mantInt) * mantInt; // engineering style ##0.0E+0
    v = v / Math.pow(10, exp);
    const decs = mantToks.slice(mantToks.findIndex((t) => t.k === "dot") + 1).filter((t) => t.k === "ph").length;
    // Rounding can carry (9.999 -> 10.00): renormalise the mantissa
    if (Number(roundTo(v, decs)) >= Math.pow(10, Math.max(mantInt, 1))) { v /= 10; exp += 1; }
    expPart = `E${exp < 0 ? "-" : e.sign ? "+" : ""}${Math.abs(exp).toString().padStart(Math.max(digits, 1), "0")}`;
  }

  const mdot = mantToks.findIndex((t) => t.k === "dot");
  const intToks = mdot < 0 ? mantToks : mantToks.slice(0, mdot);
  const decToks = mdot < 0 ? [] : mantToks.slice(mdot + 1);
  const decPh = decToks.filter((t) => t.k === "ph") as { c: string }[];
  // Round to the number of decimal placeholders, then split integer and fraction digits
  const fixed = roundTo(v, decPh.length);
  const [ip, fp = ""] = fixed.split(".") as [string, string?];
  // "#.00" shows .50 for 0.5: a zero integer part prints nothing unless a 0 placeholder demands it
  let intDigits = ip === "0" ? "" : ip;
  const intPh = intToks.filter((t) => t.k === "ph") as { c: string }[];
  const zeros = intPh.filter((p) => p.c === "0").length;
  const qs = intPh.filter((p) => p.c === "?").length;
  // "0" placeholders force leading zeros (000 -> 005)
  if (intDigits.length < zeros) intDigits = intDigits.padStart(zeros, "0");

  let out = "";
  // Literals between digit placeholders (phone numbers) need per-placeholder placement
  const sepBetween = intToks.some((t, i) => t.k === "lit" && intToks.slice(0, i).some((x) => x.k === "ph") && intToks.slice(i).some((x) => x.k === "ph"));
  // Per-placeholder mapping: digits are right-aligned onto the placeholders; extra digits go to the first
  if (sepBetween || intPh.length === 0) {
    // per-placeholder mapping (e.g. 000-0000)
    const digits = intDigits.padStart(intPh.length, " ");
    let di = digits.length - intPh.length;
    let first = true;
    for (const t of intToks) {
      if (t.k === "ph") {
        let ch: string;
        if (first) { ch = digits.slice(0, di + 1); first = false; di++; } else ch = digits[di++] ?? "";
        out += ch.trim() === "" ? (t.c === "?" ? " " : t.c === "0" ? "0" : "") : ch;
      } else out += tokText(t);
    }
  } else {
    // Common case: insert thousands separators, pad with spaces for "?" placeholders
    let s = thousands ? group(intDigits) : intDigits;
    if (qs > 0) s = s.padStart(zeros + qs, " ");
    let placed = false;
    for (const t of intToks) {
      if (t.k === "ph") { if (!placed) { out += s; placed = true; } }
      else if (t.k !== "comma") out += tokText(t);
    }
    if (!placed) out += s;
  }
  // Decimal part: "0" always prints, "#" drops trailing zeros, "?" pads trailing zeros with spaces
  if (mdot >= 0) {
    out += ".";
    let phIdx = 0;
    const fd = fp.split("");
    // trailing # and ? positions that are zero are dropped / padded
    // Index of the last non-zero decimal digit, to decide which trailing placeholders print
    const lastNonZero = (() => { for (let i = fd.length - 1; i >= 0; i--) if (fd[i] !== "0") return i; return -1; })();
    for (const t of decToks) {
      if (t.k === "ph") {
        const d = fd[phIdx] ?? "0";
        if (t.c === "0") out += d;
        else if (phIdx > lastNonZero) out += t.c === "?" ? " " : "";
        else out += d;
        phIdx++;
      } else if (t.k !== "comma") out += tokText(t);
    }
  }
  return out + expPart;
}

function tokText(t: Tok): string {
  // Literal tokens that print as themselves in a number format
  switch (t.k) {
    case "lit": return t.s;
    // Percent, dot and slash print as themselves
    case "pct": return "%";
    case "dot": return ".";
    case "slash": return "/";
    default: return "";
  }
}

function formatFraction(toks: Tok[], slashIdx: number, v: number): string {
  // The denominator is either digit placeholders (best fit up to that many digits) or a fixed number (e.g. ?/16)
  const after = toks.slice(slashIdx + 1);
  const denPh = after.filter((t) => t.k === "ph");
  const fixedDen = /^\d+$/.test(after.filter((t) => t.k === "lit").map((t) => (t as { s: string }).s).join("")) ? Number(after.filter((t) => t.k === "lit").map((t) => (t as { s: string }).s).join("")) : undefined;
  const maxDen = fixedDen ?? Math.pow(10, Math.max(1, denPh.length)) - 1;
  // Mixed number if there is an integer placeholder group separated from the numerator by a space literal.
  // A space before the numerator marks a mixed number ("# ?/?" -> 3 1/4)
  const spaceIdx = toks.findIndex((t, i) => i < slashIdx && t.k === "lit" && (t as { s: string }).s === " ");
  const mixed = spaceIdx >= 0;
  const whole = mixed ? Math.floor(v) : 0;
  let frac = mixed ? v - whole : v;
  let n = 0, d = 1;
  // Fixed denominator: just round the numerator
  if (fixedDen) { d = fixedDen; n = Math.round(frac * d); }
  else {
    let best = Infinity;
    // Otherwise search every denominator up to the limit for the closest fraction
    for (let den = 1; den <= maxDen; den++) {
      const num = Math.round(frac * den);
      const err = Math.abs(frac - num / den);
      if (err < best - 1e-12) { best = err; n = num; d = den; if (err < 1e-9) break; }
    }
  }
  let w = whole;
  // Rounding may produce a whole number (e.g. 3 4/4 -> 4)
  if (mixed && n >= d) { w += Math.floor(n / d); n = n % d; }
  const numW = toks.slice(spaceIdx >= 0 ? spaceIdx + 1 : 0, slashIdx).filter((t) => t.k === "ph").length;
  const denW = denPh.length;
  if (mixed) {
    if (n === 0) return `${w}${" ".repeat(numW + denW + 2)}`;
    return `${w} ${String(n).padStart(numW, " ")}/${String(d).padEnd(denW, " ")}`;
  }
  frac = n;
  return `${String(frac).padStart(numW, " ")}/${String(d).padEnd(denW, " ")}`;
}

// ---- date rendering ----

interface DateParts { y: number; mo: number; d: number; h: number; mi: number; s: number; ms: number; wd: number; serial: number }

function serialToParts(serial: number, date1904: boolean, roundSeconds: boolean): DateParts | undefined {
  // Valid Excel dates are 0..2958465 (year 9999)
  if (!Number.isFinite(serial) || serial < 0 || serial > 2958465.99999) return undefined;
  let days = Math.floor(serial);
  // The fraction of the day, in milliseconds
  let ms = Math.round((serial - days) * 86400000);
  // Excel rounds to whole seconds unless the format shows fractions of a second
  if (roundSeconds) ms = Math.round(ms / 1000) * 1000;
  if (ms >= 86400000) { ms -= 86400000; days += 1; }
  const h = Math.floor(ms / 3600000), mi = Math.floor(ms / 60000) % 60, s = Math.floor(ms / 1000) % 60;
  // Excel's 1900 system has a fake leap day (Feb 29, 1900); serial 60 must display as that date
  if (!date1904 && days === 60) return { y: 1900, mo: 2, d: 29, h, mi, s, ms: ms % 1000, wd: 3, serial };
  // 1900 system: serials before 60 are offset by one day because of the fake leap day
  const base = date1904 ? Date.UTC(1904, 0, 1) : days < 60 ? Date.UTC(1899, 11, 31) : Date.UTC(1899, 11, 30);
  const dt = new Date(base + days * 86400000);
  return { y: dt.getUTCFullYear(), mo: dt.getUTCMonth() + 1, d: dt.getUTCDate(), h, mi, s, ms: ms % 1000, wd: dt.getUTCDay(), serial };
}

function formatDateSection(sec: Section, value: number, date1904: boolean): string | undefined {
  const hasFrac = sec.toks.some((t) => t.k === "frac");
  // Break the serial into calendar and clock parts once
  const p = serialToParts(value, date1904, !hasFrac);
  if (!p) return undefined;
  const toks = sec.toks;
  const ampm = toks.some((t) => t.k === "ampm");
  let out = "";
  for (let i = 0; i < toks.length; i++) {
    const t = toks[i]!;
    if (t.k === "lit") out += t.s;
    else if (t.k === "slash") out += "/";
    else if (t.k === "dot") out += ".";
    else if (t.k === "comma") out += ",";
    else if (t.k === "ph") out += t.c;
    // [h]:mm style: hours/minutes/seconds counted from zero, not wrapped at 24/60
    else if (t.k === "elapsed") {
      const total = Math.floor(value * 86400 + 1e-6);
      const v = t.c === "h" ? Math.floor(total / 3600) : t.c === "m" ? Math.floor(total / 60) : total;
      out += String(v).padStart(t.n, "0");
    }
    else if (t.k === "ampm") out += p.h >= 12 ? (t.long ? "PM" : "P") : (t.long ? "AM" : "A");
    else if (t.k === "frac") out += "." + String(p.ms).padStart(3, "0").slice(0, t.n);
    else if (t.k === "date") {
      switch (t.c) {
        // yy -> two digits, yyyy -> four digits
        case "y": out += t.n <= 2 ? String(p.y % 100).padStart(2, "0") : String(p.y).padStart(4, "0"); break;
        // d, dd = day number; ddd, dddd = weekday name
        case "d": out += t.n === 1 ? String(p.d) : t.n === 2 ? String(p.d).padStart(2, "0") : t.n === 3 ? DAYS[p.wd]!.slice(0, 3) : DAYS[p.wd]!; break;
        // 12-hour clock when an AM/PM marker is present, else 24-hour
        case "h": { const h = ampm ? (p.h % 12 === 0 ? 12 : p.h % 12) : p.h; out += t.n === 1 ? String(h) : String(h).padStart(2, "0"); break; }
        case "s": out += t.n === 1 ? String(p.s) : String(p.s).padStart(2, "0"); break;
        // "m" is minutes next to hours or seconds, otherwise month (the classic Excel ambiguity)
        case "m": {
          // minutes if adjacent (skipping literals) to h before or s after, otherwise month
          let prev = i - 1; while (prev >= 0 && (toks[prev]!.k === "lit" || toks[prev]!.k === "ampm")) prev--;
          let next = i + 1; while (next < toks.length && toks[next]!.k === "lit") next++;
          const pt = toks[prev], nt = toks[next];
          // Check the nearest non-literal neighbours
          const minute = (pt && (pt.k === "elapsed" ? pt.c === "h" : pt.k === "date" && pt.c === "h")) || (nt && (nt.k === "elapsed" ? nt.c === "s" : nt.k === "date" && nt.c === "s"));
          if (minute) out += t.n === 1 ? String(p.mi) : String(p.mi).padStart(2, "0");
          else out += t.n === 1 ? String(p.mo) : t.n === 2 ? String(p.mo).padStart(2, "0") : t.n === 3 ? MONTHS[p.mo - 1]!.slice(0, 3) : t.n === 5 ? MONTHS[p.mo - 1]![0]! : MONTHS[p.mo - 1]!;
          break;
        }
      }
    }
  }
  return out;
}

// ---- section selection ----

function cmp(op: string, a: number, b: number): boolean {
  switch (op) { case "<": return a < b; case "<=": return a <= b; case ">": return a > b; case ">=": return a >= b; case "=": return a === b; case "<>": return a !== b; default: return false; }
}

export interface FormatOptions { date1904?: boolean }

export function formatValue(value: number | string | boolean, code: string, opts: FormatOptions = {}): Formatted {
  // Booleans always show TRUE/FALSE
  if (typeof value === "boolean") return { text: value ? "TRUE" : "FALSE" };
  // Parse (or fetch from cache) the sections of the format code
  const secs = sections(code || "General");
  // Text values use the text section (the one with @) if there is one
  if (typeof value === "string") {
    const tsec = secs.find((s) => s.isText);
    if (!tsec) return { text: value };
    return { text: tsec.toks.map((t) => (t.k === "text" ? value : tokText(t))).join(""), color: tsec.color };
  }
  // General is handled without section parsing
  if (code === "General" || code === "" || code === undefined) return { text: generalNumber(value) };

  // Choose the section: conditions first, otherwise 1 section = all, 2 = positive/negative, 3 = positive/negative/zero
  let idx: number;
  const numericSecs = secs.filter((s) => !s.isText);
  const anyCond = numericSecs.some((s) => s.cond);
  let negativeInSection2 = false;
  // With conditions, take the first section whose condition is true, else the first without one
  if (anyCond) {
    idx = numericSecs.findIndex((s) => s.cond && cmp(s.cond.op, value, s.cond.value));
    if (idx < 0) idx = numericSecs.findIndex((s) => !s.cond);
    if (idx < 0) idx = numericSecs.length - 1;
    // With a condition on the first section and a bare second section, the second handles negatives.
  } else if (numericSecs.length === 1) idx = 0;
  else if (numericSecs.length === 2) { idx = value < 0 ? 1 : 0; negativeInSection2 = value < 0; }
  else { idx = value > 0 ? 0 : value < 0 ? 1 : 2; negativeInSection2 = value < 0; }
  const sec = numericSecs[idx] ?? numericSecs[0] ?? secs[0]!;

  // Date/time sections interpret the number as a serial date
  if (sec.isDate) {
    const t = formatDateSection(sec, value, opts.date1904 ?? false);
    return t === undefined ? { text: "#".repeat(10), color: sec.color } : { text: t, color: sec.color };
  }
  let body = formatNumberSection(sec, value);
  const hasLiteralMinus = sec.toks.some((t) => t.k === "lit" && t.s.includes("-"));
  // A lone section shows its own minus sign; a dedicated negative section supplies its own literals
  if (value < 0 && !negativeInSection2 && !(anyCond && idx > 0) && !hasLiteralMinus && Number(body.replace(/[^\d.]/g, "")) !== 0) body = `-${body}`;
  else if (value < 0 && anyCond && idx === 0 && !hasLiteralMinus) body = `-${body}`;
  return { text: body, color: sec.color };
}
