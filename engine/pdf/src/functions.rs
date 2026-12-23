//! PDF functions (ISO 32000-2 §7.10): sampled (0), exponential (2), stitching (3) and PostScript calculator (4).
//! Evaluation is total: bad parameters give no function at parse time, never an error at run time.
// Ported: $SRC packages/engine-ts/src/pdf/functions.ts
// Engine: hayro-interpret function/{mod,type0,type2,type3,type4}.rs (MAX_FUNCTION_DEPTH 64, MAX_FUNCTION_NODES 10,000,
// MAX_CALCULATOR_OPS 10,000, MAX_SAMPLE_VALUES 2^23)

use vd_contracts::EngineError;
use vd_engine_base::js;

use crate::document::PdfDocument;
use crate::objects::{PdfDict, PdfObj, PdfStream};

/// Nesting limit for stitching functions.
const MAX_DEPTH: u32 = 64;
/// Most functions one function may be made of. `$SRC` has no limit, so self-referencing arrays never end there.
pub const MAX_FUNCTION_NODES: u32 = 10_000;
/// Calculator operations per evaluation.
const MAX_CALC_OPS: u32 = 10_000;
/// Calculator stack depth.
const MAX_STACK: usize = 256;
/// Sample values a sampled function may hold.
const MAX_SAMPLES: f64 = 8_388_608.0;

/// An evaluable function.
#[derive(Debug)]
pub struct PdfFunction {
    pub n_in: usize,
    pub n_out: usize,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    /// One-output functions side by side.
    Side(Vec<PdfFunction>),
    Exponential {
        domain: Vec<f64>,
        range: Option<Vec<f64>>,
        c0: Vec<f64>,
        c1: Vec<f64>,
        n: f64,
    },
    Stitching {
        domain: Vec<f64>,
        range: Option<Vec<f64>>,
        parts: Vec<PdfFunction>,
        bounds: Vec<f64>,
        encode: Vec<f64>,
    },
    Sampled(Box<Sampled>),
    Calculator {
        domain: Vec<f64>,
        range: Vec<f64>,
        program: Vec<Instr>,
    },
}

#[derive(Debug)]
struct Sampled {
    domain: Vec<f64>,
    range: Vec<f64>,
    size: Vec<f64>,
    bps: usize,
    encode: Vec<f64>,
    decode: Vec<f64>,
    data: Vec<u8>,
    strides: Vec<f64>,
}

/// Item `i`, NaN when there is none (JavaScript's `undefined` in arithmetic).
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

/// Clamps `x` into [lo, hi]; a bound that is not a number does not clamp.
fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    // Written with comparisons so that a NaN bound has no effect
    if x < lo {
        lo
    // The upper end
    } else if x > hi {
        hi
    } else {
        x
    }
}

/// An array of numbers from a dictionary entry; anything else makes the parameter unusable.
fn numbers(doc: &PdfDocument, d: &PdfDict, key: &str) -> Result<Option<Vec<f64>>, EngineError> {
    Ok(doc.array(d, key)?.and_then(|a| a.iter().map(PdfObj::number).collect()))
}

/// Parses one function, or an array of one-output functions combined into one. `None` when unusable.
///
/// # Errors
/// A typed error from loading the function's objects.
pub fn parse_function(doc: &PdfDocument, obj: &PdfObj) -> Result<Option<PdfFunction>, EngineError> {
    let mut nodes = MAX_FUNCTION_NODES;
    parse(doc, obj, 0, &mut nodes)
}

fn parse(doc: &PdfDocument, obj: &PdfObj, depth: u32, nodes: &mut u32) -> Result<Option<PdfFunction>, EngineError> {
    // Depth and total size are both bounded
    if depth > MAX_DEPTH || *nodes == 0 {
        return Ok(None);
    }
    *nodes = nodes.saturating_sub(1);
    let o = doc.resolve(obj)?;
    // An array of functions is one function whose outputs are theirs, side by side
    if let Some(items) = o.as_array() {
        let mut list = Vec::new();
        for item in items {
            let Some(f) = parse(doc, item, depth.saturating_add(1), nodes)? else { return Ok(None) };
            list.push(f);
        }
        let Some(n_in) = list.first().map(|f| f.n_in) else { return Ok(None) };
        return Ok(Some(PdfFunction { n_in, n_out: list.len(), kind: Kind::Side(list) }));
    }
    let Some(d) = o.as_dict() else { return Ok(None) };
    // The domain is required and bounded (it sizes every later table); the range only for types 0 and 4
    let kind = doc.num(d, "FunctionType")?;
    let Some(domain) = numbers(doc, d, "Domain")? else { return Ok(None) };
    if domain.len() < 2 || !domain.len().is_multiple_of(2) || domain.len() > 64 {
        return Ok(None);
    }
    let range = numbers(doc, d, "Range")?;
    // The type selects the family
    match (kind, &o) {
        (Some(0.0), PdfObj::Stream(s)) => sampled(doc, s, domain, range),
        (Some(2.0), _) => exponential(doc, d, domain, range),
        (Some(3.0), _) => stitching(doc, d, domain, range, depth, nodes),
        (Some(4.0), PdfObj::Stream(s)) => calculator(doc, s, domain, range),
        _ => Ok(None),
    }
}

/// Type 2: C0 + x^N · (C1 − C0).
fn exponential(
    doc: &PdfDocument,
    d: &PdfDict,
    domain: Vec<f64>,
    range: Option<Vec<f64>>,
) -> Result<Option<PdfFunction>, EngineError> {
    // C0 and C1 default to a ramp from 0 to 1; both must have the same small length
    let c0 = numbers(doc, d, "C0")?.unwrap_or_else(|| vec![0.0]);
    let c1 = numbers(doc, d, "C1")?.unwrap_or_else(|| vec![1.0]);
    let n = doc.num(d, "N")?.unwrap_or(1.0);
    if c0.is_empty() || c0.len() != c1.len() || c0.len() > 32 {
        return Ok(None);
    }
    // The function takes one input whatever the domain says
    let n_out = c0.len();
    Ok(Some(PdfFunction { n_in: 1, n_out, kind: Kind::Exponential { domain, range, c0, c1, n } }))
}

/// Type 3: several functions over consecutive subdomains, each with its own encoding of the input.
fn stitching(
    doc: &PdfDocument,
    d: &PdfDict,
    domain: Vec<f64>,
    range: Option<Vec<f64>>,
    depth: u32,
    nodes: &mut u32,
) -> Result<Option<PdfFunction>, EngineError> {
    // One function per subdomain, one bound fewer, and two encode values per function
    let fa = doc.array(d, "Functions")?;
    let bounds = numbers(doc, d, "Bounds")?.unwrap_or_default();
    let encode = numbers(doc, d, "Encode")?.unwrap_or_default();
    let Some(fa) = fa else { return Ok(None) };
    if fa.is_empty() || fa.len() > 256 || bounds.len() != fa.len().saturating_sub(1) {
        return Ok(None);
    }
    if encode.len() < fa.len().saturating_mul(2) {
        return Ok(None);
    }
    // The sub-functions are parsed one level deeper, so nesting is bounded
    let mut parts = Vec::new();
    for f in &fa {
        let Some(f) = parse(doc, f, depth.saturating_add(1), nodes)? else { return Ok(None) };
        parts.push(f);
    }
    // The outputs are those of the first part
    let n_out = parts.first().map_or(0, |f| f.n_out);
    Ok(Some(PdfFunction { n_in: 1, n_out, kind: Kind::Stitching { domain, range, parts, bounds, encode } }))
}

/// Type 0: sampled values with multilinear interpolation (beyond four inputs, the nearest sample).
fn sampled(
    doc: &PdfDocument,
    s: &PdfStream,
    domain: Vec<f64>,
    range: Option<Vec<f64>>,
) -> Result<Option<PdfFunction>, EngineError> {
    let size = numbers(doc, &s.dict, "Size")?;
    let bps = doc.num(&s.dict, "BitsPerSample")?.unwrap_or(8.0);
    let m = domain.len() / 2;
    let (Some(range), Some(size)) = (range, size) else { return Ok(None) };
    if size.len() != m || ![1.0, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0].contains(&bps) {
        return Ok(None);
    }
    let n_out = range.len() / 2;
    // The table size is a product of file-supplied numbers: bound it before touching the data
    let mut total = range.len() as f64 / 2.0;
    for &sz in &size {
        if sz.fract() != 0.0 || sz < 1.0 {
            return Ok(None);
        }
        total *= sz;
        if total > MAX_SAMPLES {
            return Ok(None);
        }
    }
    // /Encode defaults to the table's indices, /Decode to the range
    let encode = numbers(doc, &s.dict, "Encode")?;
    let encode = encode.unwrap_or_else(|| size.iter().flat_map(|&sz| [0.0, sz - 1.0]).collect());
    let decode = numbers(doc, &s.dict, "Decode")?.unwrap_or_else(|| range.clone());
    if encode.len() < m.saturating_mul(2) || decode.len() < range.len() {
        return Ok(None);
    }
    // The stream is read only after the table size passed the cap
    let data = doc.bytes(s)?;
    // Strides: the first input varies fastest, as the samples are stored
    let mut strides = Vec::new();
    let mut acc = range.len() as f64 / 2.0;
    for &sz in &size {
        strides.push(acc);
        acc *= sz;
    }
    let table = Sampled { domain, range, size, bps: bps as usize, encode, decode, data, strides };
    Ok(Some(PdfFunction { n_in: m, n_out, kind: Kind::Sampled(Box::new(table)) }))
}

impl Sampled {
    /// Sample number `index` of all samples in order.
    fn sample(&self, index: f64) -> f64 {
        let bit = (index as usize).saturating_mul(self.bps);
        let byte = |i: usize| self.data.get(i).copied().unwrap_or(0);
        // Whole bytes for 8, 16, 24 and 32 bits; sub-byte and 12-bit samples are assembled bit by bit
        if self.bps >= 8 && self.bps.is_multiple_of(8) {
            let o = bit >> 3;
            return (0..self.bps / 8).fold(0.0, |v, i| v * 256.0 + f64::from(byte(o.saturating_add(i))));
        }
        // Bits are taken most significant first
        let v = (0..self.bps).fold(0u32, |v, i| {
            let b = bit.saturating_add(i);
            (v << 1) | u32::from((byte(b >> 3) >> (7_usize.saturating_sub(b & 7))) & 1)
        });
        f64::from(v)
    }

    fn eval(&self, x: &[f64]) -> Vec<f64> {
        // Inputs are clipped to the domain, then encoded to fractional sample positions
        let pos: Vec<f64> = clip_input(x, &self.domain)
            .iter()
            .zip(&self.size)
            .enumerate()
            .map(|(i, (&v, &size))| {
                let (d0, d1) =
                    (at(&self.domain, i.saturating_mul(2)), at(&self.domain, i.saturating_mul(2).saturating_add(1)));
                let (e0, e1) =
                    (at(&self.encode, i.saturating_mul(2)), at(&self.encode, i.saturating_mul(2).saturating_add(1)));
                let e = if d1 == d0 { e0 } else { e0 + ((v - d0) / (d1 - d0)) * (e1 - e0) };
                clamp(e, 0.0, size - 1.0)
            })
            .collect();
        // One corner per combination of rounding each input down or up
        let m = pos.len();
        let max = if self.bps == 32 { 4_294_967_295.0 } else { js::pow(2.0, self.bps as f64) - 1.0 };
        // Interpolate each output over the 2^m corners (up to 4 inputs), else take the nearest sample
        let value = |j: usize| {
            if m > 4 {
                let idx = pos.iter().zip(&self.strides).fold(j as f64, |idx, (&p, &s)| idx + js::round(p) * s);
                return self.sample(idx);
            }
            let mut v = 0.0;
            // A corner of zero weight is not read
            for corner in 0..1usize << m {
                let (mut w, mut idx) = (1.0, j as f64);
                for (i, ((&p, &size), &stride)) in pos.iter().zip(&self.size).zip(&self.strides).enumerate() {
                    let f = p.floor();
                    let (frac, up) = (p - f, (corner >> i) & 1);
                    w *= if up == 1 { frac } else { 1.0 - frac };
                    idx += (f + up as f64).min(size - 1.0) * stride;
                }
                if w != 0.0 {
                    v += w * self.sample(idx);
                }
            }
            v
        };
        // Decode each sample into the output range
        let out = (0..self.range.len() / 2).map(|j| {
            let (lo, hi) =
                (at(&self.decode, j.saturating_mul(2)), at(&self.decode, j.saturating_mul(2).saturating_add(1)));
            lo + (value(j) / max) * (hi - lo)
        });
        clip_output(out.collect(), Some(&self.range))
    }
}

/// One instruction of a calculator program.
#[derive(Debug)]
enum Instr {
    Number(f64),
    Name(String),
    /// `if` and `ifelse` with their blocks.
    Branch(Vec<Instr>, Option<Vec<Instr>>),
}

/// White space as JavaScript's `\s` sees a Latin-1 character.
fn is_js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}')
}

/// The program text cut into braces and words.
fn tokenise(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    // Braces are tokens of their own; everything else splits at white space
    for word in text.split(is_js_space) {
        let mut rest = word;
        // The text before the brace, then the brace itself
        while let Some(i) = rest.find(['{', '}']) {
            tokens.extend([rest.get(..i), rest.get(i..=i)].into_iter().flatten().filter(|t| !t.is_empty()));
            rest = rest.get(i.saturating_add(1)..).unwrap_or_default();
        }
        if !rest.is_empty() {
            tokens.push(rest);
        }
    }
    tokens
}

/// The token stream of one program with its size budget.
struct Blocks<'a> {
    tokens: Vec<&'a str>,
    pos: usize,
    nodes: u32,
}

impl Blocks<'_> {
    /// Parses a block `{ … }`; `if` and `ifelse` take the preceding block(s).
    fn block(&mut self, depth: u32) -> Option<Vec<Instr>> {
        // A block starts with a brace and nests only a bounded number of levels
        if depth > 32 || self.tokens.get(self.pos) != Some(&"{") {
            return None;
        }
        self.pos = self.pos.saturating_add(1);
        let mut out = Vec::new();
        let mut blocks: Vec<Vec<Instr>> = Vec::new();
        // One token at a time up to the closing brace
        while let Some(&t) = self.tokens.get(self.pos) {
            self.nodes = self.nodes.saturating_add(1);
            if self.nodes > 10_000 {
                return None;
            }
            if t == "}" {
                self.pos = self.pos.saturating_add(1);
                return Some(out);
            }
            // A nested block waits for the if or ifelse that follows it
            if t == "{" {
                blocks.push(self.block(depth.saturating_add(1))?);
                continue;
            }
            self.pos = self.pos.saturating_add(1);
            out.push(match t {
                "if" => Instr::Branch(blocks.pop()?, None),
                // The second block popped is the one for true
                "ifelse" => {
                    let (b, a) = (blocks.pop(), blocks.pop());
                    Instr::Branch(a?, Some(b?))
                }
                // Anything numeric is a number; every other token is an operator looked up when the program runs
                _ => {
                    let n = js::to_number(t);
                    let numeric = t.starts_with(|c: char| c.is_ascii_digit() || "-+.".contains(c));
                    if n.is_finite() && numeric { Instr::Number(n) } else { Instr::Name(t.to_owned()) }
                }
            });
        }
        None
    }
}

/// Type 4: a PostScript calculator program.
fn calculator(
    doc: &PdfDocument,
    s: &PdfStream,
    domain: Vec<f64>,
    range: Option<Vec<f64>>,
) -> Result<Option<PdfFunction>, EngineError> {
    let Some(range) = range else { return Ok(None) };
    // The program is PostScript text, capped at 1 MiB before it is tokenised; one character per byte
    let text: String = doc.bytes_up_to(s, 1 << 20)?.into_iter().map(char::from).collect();
    let mut blocks = Blocks { tokens: tokenise(&text), pos: 0, nodes: 0 };
    // A program that does not parse as one balanced block is no function
    let Some(program) = blocks.block(0) else { return Ok(None) };
    let (n_in, n_out) = (domain.len() / 2, range.len() / 2);
    Ok(Some(PdfFunction { n_in, n_out, kind: Kind::Calculator { domain, range, program } }))
}

/// Clips the inputs to the domain.
fn clip_input(x: &[f64], domain: &[f64]) -> Vec<f64> {
    let pairs = domain.as_chunks::<2>().0;
    pairs.iter().enumerate().map(|(i, &[lo, hi])| clamp(x.get(i).copied().unwrap_or(0.0), lo, hi)).collect()
}

/// Clips the outputs to the range (when given); missing outputs read as 0.
fn clip_output(y: Vec<f64>, range: Option<&[f64]>) -> Vec<f64> {
    // Without a range the outputs are left as computed
    let Some(range) = range else { return y };
    // One output per pair
    (0..range.len().div_ceil(2))
        .map(|i| {
            clamp(
                y.get(i).copied().unwrap_or(0.0),
                at(range, i.saturating_mul(2)),
                at(range, i.saturating_mul(2).saturating_add(1)),
            )
        })
        .collect()
}

impl PdfFunction {
    /// Evaluates the function; inputs are clipped to the domain, outputs to the range when one is given.
    #[must_use]
    pub fn eval(&self, x: &[f64]) -> Vec<f64> {
        match &self.kind {
            Kind::Side(list) => list.iter().map(|f| f.eval(x).first().copied().unwrap_or(0.0)).collect(),
            Kind::Exponential { domain, range, c0, c1, n } => {
                // x^N; a non-finite power (a negative base with a fractional exponent) reads as 0
                let t = clip_input(x, domain).first().copied().unwrap_or(0.0);
                let p = if *n == 1.0 { t } else { js::pow(t, *n) };
                let f = if p.is_finite() { p } else { 0.0 };
                clip_output(c0.iter().zip(c1).map(|(&a, &b)| a + f * (b - a)).collect(), range.as_deref())
            }
            Kind::Stitching { domain, range, parts, bounds, encode } => {
                let (lo, hi) = (at(domain, 0), at(domain, 1));
                let t = clamp(x.first().copied().unwrap_or(0.0), lo, hi);
                // Find the subdomain k with bounds[k-1] <= t < bounds[k]
                let k = bounds.iter().take_while(|&&b| t >= b).count();
                let a = if k == 0 { lo } else { at(bounds, k.saturating_sub(1)) };
                let b = if k == bounds.len() { hi } else { at(bounds, k) };
                let (e0, e1) = (at(encode, k.saturating_mul(2)), at(encode, k.saturating_mul(2).saturating_add(1)));
                // Map t from [a, b] onto the encoding interval of the chosen function
                let u = if b == a { e0 } else { e0 + ((t - a) / (b - a)) * (e1 - e0) };
                let y = parts.get(k).map_or_else(Vec::new, |f| f.eval(&[u]));
                clip_output(y, range.as_deref())
            }
            Kind::Sampled(table) => table.eval(x),
            Kind::Calculator { domain, range, program } => {
                // The inputs start on the stack; the program leaves the outputs on top
                let mut stack = clip_input(x, domain);
                let mut ops = 0;
                // A failure (underflow, budget) leaves whatever is on the stack
                run(program, &mut stack, &mut ops);
                let n = range.len() / 2;
                let kept = stack.split_off(stack.len().saturating_sub(n));
                let mut out = vec![0.0; n.saturating_sub(kept.len())];
                out.extend(kept);
                clip_output(out, Some(range))
            }
        }
    }
}

/// Runs instructions; the shared counter bounds the whole evaluation, nested branches included.
fn run(code: &[Instr], stack: &mut Vec<f64>, ops: &mut u32) -> bool {
    // Every instruction counts, those inside branches included
    for ins in code {
        *ops = ops.saturating_add(1);
        if *ops > MAX_CALC_OPS || stack.len() > MAX_STACK {
            return false;
        }
        let ok = match ins {
            Instr::Number(n) => {
                stack.push(*n);
                true
            }
            // Anything but 0 (false) selects the first branch; an empty stack counts as not 0, as in $SRC
            Instr::Branch(then, otherwise) => {
                let c = stack.pop();
                let branch = if c == Some(0.0) { otherwise.as_deref() } else { Some(then.as_slice()) };
                branch.is_none_or(|b| run(b, stack, ops))
            }
            Instr::Name(name) => operator(name, stack),
        };
        // The first failure ends the whole program
        if !ok {
            return false;
        }
    }
    true
}

/// Replaces the top two values by `f` of them; a non-finite result reads as 0.
fn binary(st: &mut Vec<f64>, f: impl Fn(f64, f64) -> f64) -> bool {
    // Underflow fails the program
    let [.., a, b] = st.as_slice() else { return false };
    let r = f(*a, *b);
    st.truncate(st.len().saturating_sub(2));
    st.push(if r.is_finite() { r } else { 0.0 });
    true
}

/// Replaces the top value by `f` of it.
fn unary(st: &mut [f64], f: impl Fn(f64) -> f64) -> bool {
    // Underflow fails the program
    let Some(top) = st.last_mut() else { return false };
    let r = f(*top);
    *top = if r.is_finite() { r } else { 0.0 };
    true
}

/// A truth value as the calculator keeps it.
fn flag(v: bool) -> f64 {
    if v { 1.0 } else { 0.0 }
}

/// The integer bits of a value, as JavaScript's bitwise operators see its truncation.
fn bits(v: f64) -> i32 {
    js::to_i32(v.trunc())
}

/// Executes one arithmetic or comparison operator; false on underflow or an unknown operator.
fn operator(name: &str, st: &mut Vec<f64>) -> bool {
    use std::f64::consts::PI;
    // A zero divisor or a non-finite result reads as 0, so evaluation never fails on arithmetic
    match name {
        "abs" => unary(st, f64::abs),
        "add" => binary(st, |a, b| a + b),
        "sub" => binary(st, |a, b| a - b),
        "mul" => binary(st, |a, b| a * b),
        "div" => binary(st, |a, b| if b == 0.0 { 0.0 } else { a / b }),
        "idiv" => binary(st, |a, b| if b.trunc() == 0.0 { 0.0 } else { (a.trunc() / b.trunc()).trunc() }),
        "mod" => binary(st, |a, b| if b.trunc() == 0.0 { 0.0 } else { a.trunc() % b.trunc() }),
        "neg" => unary(st, |a| -a),
        // Trigonometry works in degrees, as PostScript does
        "atan" => binary(st, |a, b| {
            let d = (js::atan2(a, b) * 180.0) / PI;
            if d < 0.0 { d + 360.0 } else { d }
        }),
        // Rounding and conversion operators
        "ceiling" => unary(st, f64::ceil),
        "floor" => unary(st, f64::floor),
        "round" => unary(st, |a| (a + 0.5).floor()),
        "truncate" | "cvi" => unary(st, f64::trunc),
        "cvr" => true,
        "cos" => unary(st, |a| js::cos((a * PI) / 180.0)),
        "sin" => unary(st, |a| js::sin((a * PI) / 180.0)),
        // Powers and logarithms are 0 where they are not defined
        "exp" => binary(st, js::pow),
        "ln" => unary(st, |a| if a > 0.0 { js::ln(a) } else { 0.0 }),
        "log" => unary(st, |a| if a > 0.0 { js::log10(a) } else { 0.0 }),
        "sqrt" => unary(st, |a| if a >= 0.0 { a.sqrt() } else { 0.0 }),
        // Bitwise and boolean operators work on truncated integers (true = 1, false = 0)
        "and" => binary(st, |a, b| f64::from(bits(a) & bits(b))),
        "or" => binary(st, |a, b| f64::from(bits(a) | bits(b))),
        "xor" => binary(st, |a, b| f64::from(bits(a) ^ bits(b))),
        "not" => unary(st, |a| match () {
            () if a == 0.0 => 1.0,
            () if a == 1.0 => 0.0,
            () => f64::from(!bits(a)),
        }),
        "bitshift" => binary(st, |a, b| {
            let s = b.trunc();
            let shift = |by: f64| by.min(31.0) as u32;
            f64::from(if s >= 0.0 { bits(a).wrapping_shl(shift(s)) } else { bits(a).wrapping_shr(shift(-s)) })
        }),
        // Comparisons push 1 for true and 0 for false
        "eq" => binary(st, |a, b| flag(a == b)),
        "ne" => binary(st, |a, b| flag(a != b)),
        "gt" => binary(st, |a, b| flag(a > b)),
        "ge" => binary(st, |a, b| flag(a >= b)),
        "lt" => binary(st, |a, b| flag(a < b)),
        "le" => binary(st, |a, b| flag(a <= b)),
        _ => stack_operator(name, st),
    }
}

/// The stack operators: an underflow (or an index outside the stack) fails the whole evaluation.
fn stack_operator(name: &str, st: &mut Vec<f64>) -> bool {
    // The top value as a count, truncated
    let pop_int = |st: &mut Vec<f64>| st.pop().map(f64::trunc);
    match name {
        // Constants and simple moves
        "true" | "false" => st.push(flag(name == "true")),
        "pop" => return st.pop().is_some(),
        "exch" => {
            let len = st.len();
            if len < 2 {
                return false;
            }
            st.swap(len.saturating_sub(1), len.saturating_sub(2));
        }
        "dup" => {
            let Some(&top) = st.last() else { return false };
            st.push(top);
        }
        // Copying n values must not exceed the stack or the cap
        "copy" => {
            let Some(n) = pop_int(st) else { return false };
            if n < 0.0 || n > st.len() as f64 || st.len() as f64 + n > MAX_STACK as f64 {
                return false;
            }
            st.extend_from_within(st.len().saturating_sub(n as usize)..);
        }
        // An index counts down from the top and must be on the stack
        "index" => {
            let Some(n) = pop_int(st) else { return false };
            if n < 0.0 || n >= st.len() as f64 {
                return false;
            }
            let value = st.get(st.len().saturating_sub(1).saturating_sub(n as usize)).copied();
            st.extend(value);
        }
        // Rotate the top n values by j places (positive j moves them towards the top)
        // Both counts are taken off before the range check
        "roll" => {
            if st.len() < 2 {
                return false;
            }
            let (j, n) = (pop_int(st).unwrap_or(0.0), pop_int(st).unwrap_or(0.0));
            if n < 0.0 || n > st.len() as f64 {
                return false;
            }
            if n == 0.0 {
                return true;
            }
            let k = ((j % n) + n) % n;
            let from = st.len().saturating_sub(n as usize);
            if let Some(part) = st.get_mut(from..) {
                part.rotate_right((k as usize).min(part.len()));
            }
        }
        _ => return false,
    }
    true
}
