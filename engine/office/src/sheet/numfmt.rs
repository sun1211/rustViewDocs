//! Excel number formats, en-US (`$SRC` `sheet/numfmt.ts`): General, digit placeholders, thousands and scaling commas,
//! percent, scientific, simple fractions, dates and times, sections with conditions, colours, text.

use vd_engine_base::js;

/// Fraction denominators are searched one by one; a code of nine `?` would mean a billion tries.
pub const MAX_FRACTION_DEN: f64 = 99_999.0;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// The format code of a built-in number format id.
#[must_use]
pub fn builtin_format(id: u32) -> Option<&'static str> {
    Some(match id {
        // Plain numbers and percent
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        // Dates and times
        // Ids 5 to 8 are locale currency formats the file must spell out
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        // Accounting
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        41 => "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)",
        42 => "_($* #,##0_);_($* \\(#,##0\\);_($* \"-\"_);_(@_)",
        43 => "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
        44 => "_($* #,##0.00_);_($* \\(#,##0.00\\);_($* \"-\"??_);_(@_)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mmss.0",
        48 => "##0.0E+0",
        49 => "@",
        // Unknown ids have no code of their own
        _ => return None,
    })
}

/// A formatted value: the text and, when the format names one, its colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub color: Option<&'static str>,
}

/// The value of a cell or chart point.
#[derive(Clone, Copy, Debug)]
pub enum Value<'a> {
    Number(f64),
    Text(&'a str),
    Bool(bool),
}

#[derive(Clone, Debug)]
enum Tok {
    Lit(String),
    /// `0`, `#` or `?`.
    Ph(char),
    Dot,
    Comma,
    Pct,
    Slash,
    Text,
    Exp {
        sign: bool,
    },
    /// y m d h s with the run length.
    Date {
        c: char,
        n: usize,
    },
    AmPm {
        long: bool,
    },
    Elapsed {
        c: char,
        n: usize,
    },
    /// `.0` / `.00` after seconds.
    Frac(usize),
}

#[derive(Clone, Debug, Default)]
struct Section {
    toks: Vec<Tok>,
    color: Option<&'static str>,
    cond: Option<(&'static str, f64)>,
    is_date: bool,
    is_text: bool,
}

/// A parsed format code; parse once when the same code formats many values.
#[derive(Clone, Debug)]
pub struct NumFormat {
    code: String,
    sections: Vec<Section>,
}

fn named_color(name: &str) -> Option<&'static str> {
    // The eight colour names of a format tag
    Some(match name {
        "black" => "#000000",
        "blue" => "#0000ff",
        "cyan" => "#00ffff",
        "green" => "#00ff00",
        "magenta" => "#ff00ff",
        "red" => "#ff0000",
        "white" => "#ffffff",
        "yellow" => "#ffff00",
        // Any other tag is read as something else
        _ => return None,
    })
}

/// Splits on `;` outside quotes, brackets and escapes.
fn split_sections(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quoted, mut bracket) = (String::new(), false, false);
    let mut chars = code.chars();
    while let Some(ch) = chars.next() {
        // A backslash escapes the next character, including ";"
        if ch == '\\' && !quoted {
            cur.push(ch);
            cur.extend(chars.next());
            continue;
        }
        // Quotes and brackets protect a semicolon
        if ch == '"' {
            quoted = !quoted;
        } else if !quoted && ch == '[' {
            bracket = true;
        } else if !quoted && ch == ']' {
            bracket = false;
        }
        if ch == ';' && !quoted && !bracket {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    // The last section has no semicolon
    out.push(cur);
    out
}

/// A condition such as `>=100`: the operator, then a number made of digits and points.
fn condition(body: &str) -> Option<(&'static str, f64)> {
    // Two-character operators first
    let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|op| body.starts_with(op))?;
    let rest = body.get(op.len()..)?.trim_start_matches(char::is_whitespace);
    let digits = rest.strip_prefix('-').unwrap_or(rest);
    let number = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.');
    number.then(|| (op, js::to_number(rest)))
}

/// A `[...]` tag: colour, elapsed time, condition or currency.
fn bracket_tag(body: &str, section: &mut Section) {
    let lower = body.to_lowercase();
    let run = |c: char| !lower.is_empty() && lower.chars().all(|x| x == c);
    if let Some(color) = named_color(&lower) {
        section.color = Some(color);
    } else if lower.strip_prefix("color").is_some_and(|r| {
        // [Color12] names a palette slot: not a colour here
        let r = r.trim_start_matches(char::is_whitespace);
        !r.is_empty() && r.chars().all(|c| c.is_ascii_digit())
    }) {
        section.color = None;
    } else if let Some(c) = ['h', 'm', 's'].into_iter().find(|&c| run(c)) {
        // [h] counts from zero instead of wrapping at 24
        section.toks.push(Tok::Elapsed { c, n: lower.len() });
        section.is_date = true;
    } else if let Some(cond) = condition(body) {
        section.cond = Some(cond);
    } else if let Some(currency) = body.strip_prefix('$') {
        // [$€-407] prints the symbol; the locale after the dash is dropped
        let symbol = currency.split('-').next().unwrap_or_default();
        if !symbol.is_empty() {
            section.toks.push(Tok::Lit(symbol.to_owned()));
        }
    }
}

/// Whether the characters at `i` spell `word`, ignoring ASCII case.
fn spells(chars: &[char], i: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(k, w)| chars.get(i.saturating_add(k)).is_some_and(|c| c.eq_ignore_ascii_case(&w)))
}

fn parse_section(source: &str) -> Section {
    let chars: Vec<char> = source.chars().collect();
    let mut s = Section::default();
    let mut i = 0usize;
    // One token per construct
    while let Some(&ch) = chars.get(i) {
        let lower = ch.to_ascii_lowercase();
        let next = chars.get(i.saturating_add(1)).copied();
        // The index of the closing character, or the end
        let close = |end: char| {
            let from = i.saturating_add(1);
            chars.iter().skip(from).position(|&c| c == end).map_or(chars.len(), |p| p.saturating_add(from))
        };
        let slice = |from: usize, to: usize| chars.get(from..to).unwrap_or_default().iter().collect::<String>();
        match ch {
            // Quoted text is literal
            '"' => {
                let end = close('"');
                s.toks.push(Tok::Lit(slice(i.saturating_add(1), end)));
                i = end;
            }
            '\\' => {
                s.toks.push(Tok::Lit(next.map(String::from).unwrap_or_default()));
                i = i.saturating_add(1);
            }
            // "_x" reserves the width of x: a space is close enough
            '_' => {
                s.toks.push(Tok::Lit(" ".to_owned()));
                i = i.saturating_add(1);
            }
            // "*x" fills the cell, which is the painter's concern
            '*' => i = i.saturating_add(1),
            '[' => {
                let end = close(']');
                bracket_tag(&slice(i.saturating_add(1), end), &mut s);
                i = end;
            }
            '0' | '#' | '?' => s.toks.push(Tok::Ph(ch)),
            '.' => s.toks.push(Tok::Dot),
            ',' => s.toks.push(Tok::Comma),
            '%' => s.toks.push(Tok::Pct),
            '/' => s.toks.push(Tok::Slash),
            '@' => {
                s.toks.push(Tok::Text);
                s.is_text = true;
            }
            // E+ or E- after a digit placeholder starts an exponent
            _ if lower == 'e' && matches!(next, Some('+' | '-')) && s.toks.iter().any(|t| matches!(t, Tok::Ph(_))) => {
                s.toks.push(Tok::Exp { sign: next == Some('+') });
                i = i.saturating_add(1);
            }
            // A/P and AM/PM switch to the 12-hour clock
            _ if lower == 'a' && spells(&chars, i, "a/p") => {
                s.toks.push(Tok::AmPm { long: false });
                i = i.saturating_add(2);
                s.is_date = true;
            }
            _ if lower == 'a' && spells(&chars, i, "am/pm") => {
                s.toks.push(Tok::AmPm { long: true });
                i = i.saturating_add(4);
                s.is_date = true;
            }
            // Date letters: the run length tells yy from yyyy
            _ if "ymdhs".contains(lower) => {
                let n = chars.iter().skip(i).take_while(|c| c.to_ascii_lowercase() == lower).count().max(1);
                s.toks.push(Tok::Date { c: lower, n });
                i = i.saturating_add(n).saturating_sub(1);
                s.is_date = true;
            }
            _ => s.toks.push(Tok::Lit(ch.to_string())),
        }
        i = i.saturating_add(1);
    }
    if s.is_date {
        fraction_seconds(&mut s.toks);
    }
    s
}

/// A point after seconds followed by zeros is fractional seconds, not a decimal point.
fn fraction_seconds(toks: &mut Vec<Tok>) {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut iter = std::mem::take(toks).into_iter().peekable();
    // The zeros are consumed with their point
    while let Some(tok) = iter.next() {
        // Only a point directly behind a seconds field counts
        if matches!(tok, Tok::Dot) && matches!(out.last(), Some(Tok::Date { c: 's', .. })) {
            let mut n = 0usize;
            while iter.next_if(|t| matches!(t, Tok::Ph(_))).is_some() {
                n = n.saturating_add(1);
            }
            if n > 0 {
                out.push(Tok::Frac(n));
                continue;
            }
        }
        // Everything else is kept as it was
        out.push(tok);
    }
    *toks = out;
}

/// Rounds in decimal like Excel: 1.005 gives 1.01.
fn round_to(x: f64, d: usize) -> String {
    if !x.is_finite() {
        return js::number_to_string(x);
    }
    // Beyond 15 digits doubles carry nothing more
    if d > 15 {
        return js::to_fixed(x, 15);
    }
    // Shifting by exponent notation avoids binary error
    let shifted = js::round(js::to_number(&format!("{}e{d}", js::number_to_string(x))));
    let back = js::to_number(&format!("{}e-{d}", js::number_to_string(shifted)));
    js::to_fixed(if back.is_finite() { back } else { x }, d)
}

/// The General format: about ten significant digits, scientific for very large and very small values.
#[must_use]
pub fn general_number(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    if !v.is_finite() {
        return "#NUM!".to_owned();
    }
    let a = v.abs();
    // Ten significant digits without trailing zeros
    if (1e-9..1e11).contains(&a) {
        return js::number_to_string(js::to_number(&js::to_precision(v, 10)));
    }
    // Six significant digits in scientific form
    let text = js::to_exponential(v, 5);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((text.as_str(), "0"));
    // Trailing zeros of the mantissa go, and then a bare point
    let mantissa = if mantissa.contains('.') { mantissa.trim_end_matches('0').trim_end_matches('.') } else { mantissa };
    let exp = js::to_number(exponent);
    let sign = if exp < 0.0 { "-" } else { "+" };
    format!("{mantissa}E{sign}{:0>2}", js::number_to_string(exp.abs()))
}

/// Thousands separators into a string of digits.
fn group(digits: &str) -> String {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = String::new();
    // Positions are counted from the right
    for (i, &c) in chars.iter().enumerate() {
        let left = chars.len().saturating_sub(i);
        // A separator goes before every third digit from the right, never at the front
        if i > 0
            && left.is_multiple_of(3)
            && c.is_ascii_digit()
            && chars.get(i.saturating_sub(1)).is_some_and(char::is_ascii_digit)
        {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn tok_text(tok: &Tok) -> &str {
    // Literal tokens print themselves
    match tok {
        Tok::Lit(s) => s,
        Tok::Pct => "%",
        Tok::Dot => ".",
        Tok::Slash => "/",
        // Placeholders and commas are handled by their callers
        _ => "",
    }
}

fn is_ph(tok: &Tok) -> bool {
    matches!(tok, Tok::Ph(_))
}

/// The text of the literal tokens.
fn literals(toks: &[Tok]) -> String {
    toks.iter().filter_map(|t| if let Tok::Lit(s) = t { Some(s.as_str()) } else { None }).collect()
}

fn format_fraction(toks: &[Tok], slash: usize, v: f64) -> String {
    // A fixed denominator (?/16) or the closest fraction up to the digit count
    let after = toks.get(slash.saturating_add(1)..).unwrap_or_default();
    let den_width = after.iter().filter(|t| is_ph(t)).count();
    let fixed_text = literals(after);
    let fixed =
        (!fixed_text.is_empty() && fixed_text.chars().all(|c| c.is_ascii_digit())).then(|| js::to_number(&fixed_text));
    // Digit placeholders bound the denominator, up to a limit
    let max_den = fixed.unwrap_or_else(|| {
        let digits = f64::from(u32::try_from(den_width.max(1)).unwrap_or(u32::MAX));
        (js::pow(10.0, digits) - 1.0).min(MAX_FRACTION_DEN)
    });
    // A space before the numerator makes a mixed number
    let space = toks.iter().take(slash).position(|t| matches!(t, Tok::Lit(s) if s == " "));
    let whole = if space.is_some() { v.floor() } else { 0.0 };
    let frac = if space.is_some() { v - whole } else { v };
    let (mut n, mut d) = (0.0, 1.0);
    match fixed.filter(|&f| f != 0.0) {
        Some(fixed) => {
            d = fixed;
            n = js::round(frac * d);
        }
        // Every denominator in turn until one is exact
        None => {
            let (mut best, mut den) = (f64::INFINITY, 1.0);
            while den <= max_den {
                let num = js::round(frac * den);
                let err = (frac - num / den).abs();
                if err < best - 1e-12 {
                    (best, n, d) = (err, num, den);
                    if err < 1e-9 {
                        break;
                    }
                }
                den += 1.0;
            }
        }
    }
    let mut w = whole;
    // 3 4/4 is 4
    if space.is_some() && n >= d {
        w += (n / d).floor();
        n %= d;
    }
    let from = space.map_or(0, |s| s.saturating_add(1));
    let num_width = toks.get(from..slash).unwrap_or_default().iter().filter(|t| is_ph(t)).count();
    // Numerator right aligned, denominator left aligned
    let part = format!("{:>num_width$}/{:<den_width$}", js::number_to_string(n), js::number_to_string(d),);
    if space.is_none() {
        return part;
    }
    if n == 0.0 {
        let blank = " ".repeat(num_width.saturating_add(den_width).saturating_add(2));
        return format!("{}{blank}", js::number_to_string(w));
    }
    format!("{} {part}", js::number_to_string(w))
}

/// Which commas scale by a thousand, and whether any of them separates thousands.
struct Commas {
    scale: usize,
    thousands: bool,
}

fn commas(toks: &[Tok]) -> Commas {
    let last_ph = toks.iter().rposition(is_ph);
    let dot = toks.iter().position(|t| matches!(t, Tok::Dot));
    let after_last = last_ph.map_or(0, |p| p.saturating_add(1));
    // Commas behind the last placeholder each divide by 1000
    let mut scale = toks.iter().skip(after_last).take_while(|t| matches!(t, Tok::Comma)).count();
    let last_int = dot.and_then(|d| toks.iter().take(d).rposition(is_ph));
    if let Some(dot) = dot {
        // So do commas right before the point
        let from = last_int.map_or(0, |p| p.saturating_add(1));
        let run = toks.iter().take(dot).skip(from).take_while(|t| matches!(t, Tok::Comma)).count();
        if from.saturating_add(run) == dot {
            scale = scale.max(run);
        }
    }
    let is_scale = |i: usize| {
        // Behind every placeholder, or between the integer digits and the point
        if last_ph.is_some_and(|p| i > p) {
            return true;
        }
        dot.is_some_and(|d| i < d && last_int.is_none_or(|p| i > p))
    };
    let thousands = toks.iter().enumerate().any(|(i, t)| matches!(t, Tok::Comma) && !is_scale(i));
    Commas { scale, thousands }
}

/// Splits off the exponent: the mantissa value and tokens, and the exponent text.
fn scientific(toks: &[Tok], at: usize, sign: bool, mut v: f64) -> (f64, &[Tok], String) {
    let mantissa = toks.get(..at).unwrap_or_default();
    let digits = toks.iter().skip(at.saturating_add(1)).filter(|t| is_ph(t)).count();
    let mut exp = if v == 0.0 { 0.0 } else { js::log10(v).floor() };
    let dot = mantissa.iter().position(|t| matches!(t, Tok::Dot));
    let int_places = mantissa.iter().take(dot.unwrap_or(mantissa.len())).filter(|t| is_ph(t)).count();
    let int_places = f64::from(u32::try_from(int_places).unwrap_or(u32::MAX));
    // ##0.0E+0 keeps the exponent a multiple of the integer digits
    if int_places > 1.0 {
        exp = (exp / int_places).floor() * int_places;
    }
    v /= js::pow(10.0, exp);
    let decimals = mantissa.iter().skip(dot.map_or(0, |d| d.saturating_add(1))).filter(|t| is_ph(t)).count();
    // Rounding can carry 9.999 to 10.00
    if js::to_number(&round_to(v, decimals)) >= js::pow(10.0, int_places.max(1.0)) {
        v /= 10.0;
        exp += 1.0;
    }
    // The sign of a positive exponent is written only for E+
    let mark = if exp < 0.0 {
        "-"
    } else if sign {
        "+"
    } else {
        ""
    };
    let width = digits.max(1);
    (v, mantissa, format!("E{mark}{:0>width$}", js::number_to_string(exp.abs())))
}

/// The integer digits laid onto the integer placeholders.
fn integer_part(toks: &[Tok], mut digits: String, thousands: bool) -> String {
    // The placeholders decide padding
    let places: Vec<char> = toks.iter().filter_map(|t| if let Tok::Ph(c) = t { Some(*c) } else { None }).collect();
    let zeros = places.iter().filter(|&&c| c == '0').count();
    let questions = places.iter().filter(|&&c| c == '?').count();
    // "000" forces leading zeros
    if digits.len() < zeros {
        digits = format!("{digits:0>zeros$}");
    }
    // Literals between placeholders (000-0000) need each digit placed on its own
    let first = toks.iter().position(is_ph);
    let last = toks.iter().rposition(is_ph);
    let between = toks
        .iter()
        .enumerate()
        .any(|(i, t)| matches!(t, Tok::Lit(_)) && first.is_some_and(|f| f < i) && last.is_some_and(|l| l >= i));
    let mut out = String::new();
    if between || places.is_empty() {
        let width = places.len();
        let padded: Vec<char> = format!("{digits:>width$}").chars().collect();
        // Digits beyond the placeholders all go to the first one
        let mut taken = padded.len().saturating_sub(width);
        let mut is_first = true;
        for tok in toks {
            let Tok::Ph(c) = tok else {
                out.push_str(tok_text(tok));
                continue;
            };
            let from = if is_first { 0 } else { taken };
            is_first = false;
            taken = taken.saturating_add(1);
            let chunk: String = padded.get(from..taken.min(padded.len())).unwrap_or_default().iter().collect();
            if !chunk.trim().is_empty() {
                out.push_str(&chunk);
            } else if *c != '#' {
                out.push(if *c == '?' { ' ' } else { '0' });
            }
        }
        return out;
    }
    // The usual case: separators, then spaces for "?"
    let mut text = if thousands { group(&digits) } else { digits };
    if questions > 0 {
        let width = zeros.saturating_add(questions);
        text = format!("{text:>width$}");
    }
    // Other literals keep their places around the number
    let mut placed = false;
    for tok in toks {
        // The whole number goes where the first placeholder is
        if is_ph(tok) {
            if !placed {
                out.push_str(&text);
                placed = true;
            }
        } else if !matches!(tok, Tok::Comma) {
            out.push_str(tok_text(tok));
        }
    }
    if !placed {
        out.push_str(&text);
    }
    out
}

/// The decimal digits: `0` always prints, `#` drops trailing zeros, `?` pads them with spaces.
fn decimal_part(toks: &[Tok], fraction: &str) -> String {
    // A missing digit counts as zero
    let digits: Vec<char> = fraction.chars().collect();
    let last_non_zero = digits.iter().rposition(|&c| c != '0');
    let mut out = String::from(".");
    let mut at = 0usize;
    // One digit per placeholder
    for tok in toks {
        let Tok::Ph(c) = tok else {
            if !matches!(tok, Tok::Comma) {
                out.push_str(tok_text(tok));
            }
            continue;
        };
        let digit = digits.get(at).copied().unwrap_or('0');
        // A trailing zero prints only for "0"
        if *c == '0' || last_non_zero.is_some_and(|l| at <= l) {
            out.push(digit);
        } else if *c == '?' {
            out.push(' ');
        }
        at = at.saturating_add(1);
    }
    out
}

fn format_number(section: &Section, value: f64) -> String {
    let toks = section.toks.as_slice();
    // The sign is the caller's concern
    let mut v = value.abs();
    // Each percent sign multiplies by 100
    let percents = toks.iter().filter(|t| matches!(t, Tok::Pct)).count();
    v *= js::pow(100.0, f64::from(u32::try_from(percents).unwrap_or(u32::MAX)));
    let exp = toks.iter().position(|t| matches!(t, Tok::Exp { .. }));
    let Commas { scale, thousands } = commas(toks);
    v /= js::pow(1000.0, f64::from(u32::try_from(scale).unwrap_or(u32::MAX)));
    let slash = toks.iter().position(|t| matches!(t, Tok::Slash));
    if let (Some(slash), None) = (slash, exp) {
        return format_fraction(toks, slash, v);
    }
    let (mut mantissa, mut exponent) = (toks, String::new());
    if let Some(at) = exp {
        let sign = matches!(toks.get(at), Some(Tok::Exp { sign: true }));
        (v, mantissa, exponent) = scientific(toks, at, sign, v);
    }
    let dot = mantissa.iter().position(|t| matches!(t, Tok::Dot));
    let ints = mantissa.get(..dot.unwrap_or(mantissa.len())).unwrap_or_default();
    let decimals = dot.map(|d| mantissa.get(d.saturating_add(1)..).unwrap_or_default());
    // Round to the decimal placeholders, then split
    let places = decimals.map_or(0, |d| d.iter().filter(|t| is_ph(t)).count());
    let fixed = round_to(v, places);
    let (int, fraction) = fixed.split_once('.').unwrap_or((fixed.as_str(), ""));
    // "#.00" shows .50: a zero integer part needs a "0" placeholder
    let int = if int == "0" { String::new() } else { int.to_owned() };
    let mut out = integer_part(ints, int, thousands);
    if let Some(decimals) = decimals {
        out.push_str(&decimal_part(decimals, fraction));
    }
    out.push_str(&exponent);
    out
}

struct DateParts {
    y: i64,
    mo: i64,
    d: i64,
    h: i64,
    mi: i64,
    s: i64,
    ms: i64,
    weekday: i64,
}

/// Year, month and day of a day count from 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    // Howard Hinnant's algorithm; the inputs are at most a few million days
    // Counted from the first of March so that the leap day comes last
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe.saturating_sub(doe / 1460).saturating_add(doe / 36_524).saturating_sub(doe / 146_096)) / 365;
    let doy = doe.saturating_sub((365_i64.saturating_mul(yoe)).saturating_add(yoe / 4).saturating_sub(yoe / 100));
    let mp = (5_i64.saturating_mul(doy).saturating_add(2)) / 153;
    let d = doy.saturating_sub((153_i64.saturating_mul(mp).saturating_add(2)) / 5).saturating_add(1);
    let m = if mp < 10 { mp.saturating_add(3) } else { mp.saturating_sub(9) };
    let y = yoe.saturating_add(era.saturating_mul(400)).saturating_add(i64::from(m <= 2));
    (y, m, d)
}

/// A float already known to be a small whole number.
#[expect(clippy::cast_possible_truncation, reason = "callers pass whole numbers within a few billion")]
fn int(x: f64) -> i64 {
    x as i64
}

fn serial_to_parts(serial: f64, date1904: bool, round_seconds: bool) -> Option<DateParts> {
    // Excel dates run from 0 to the end of 9999
    if !serial.is_finite() || !(0.0..=2_958_465.999_99).contains(&serial) {
        return None;
    }
    let mut days = serial.floor();
    let mut ms = js::round((serial - days) * 86_400_000.0);
    // Whole seconds unless the format shows fractions
    if round_seconds {
        ms = js::round(ms / 1000.0) * 1000.0;
    }
    if ms >= 86_400_000.0 {
        ms -= 86_400_000.0;
        days += 1.0;
    }
    let h = int((ms / 3_600_000.0).floor());
    let mi = int((ms / 60_000.0).floor()) % 60;
    let s = int((ms / 1000.0).floor()) % 60;
    let milli = int(ms) % 1000;
    let days = int(days);
    // The 1900 system has a leap day that never was
    if !date1904 && days == 60 {
        return Some(DateParts { y: 1900, mo: 2, d: 29, h, mi, s, ms: milli, weekday: 3 });
    }
    // Days from 1970 of 1904-01-01, 1899-12-31 and 1899-12-30
    let base: i64 = if date1904 {
        -24_107
    } else if days < 60 {
        -25_568
    } else {
        -25_569
    };
    let since = base.saturating_add(days);
    let (y, mo, d) = civil_from_days(since);
    Some(DateParts { y, mo, d, h, mi, s, ms: milli, weekday: since.saturating_add(4).rem_euclid(7) })
}

/// Whether the `m` at `i` means minutes: after hours or before seconds, skipping literals.
fn is_minute(toks: &[Tok], i: usize) -> bool {
    // The nearest tokens that are not literal text decide
    let before = toks.iter().take(i).rev().find(|t| !matches!(t, Tok::Lit(_) | Tok::AmPm { .. }));
    let after = toks.iter().skip(i.saturating_add(1)).find(|t| !matches!(t, Tok::Lit(_)));
    matches!(before, Some(Tok::Elapsed { c: 'h', .. } | Tok::Date { c: 'h', .. }))
        || matches!(after, Some(Tok::Elapsed { c: 's', .. } | Tok::Date { c: 's', .. }))
}

/// `n` digits wide when the field was written more than once.
fn two(value: i64, n: usize) -> String {
    if n == 1 { value.to_string() } else { format!("{value:02}") }
}

fn format_date(section: &Section, value: f64, date1904: bool) -> Option<String> {
    let toks = section.toks.as_slice();
    let has_fraction = toks.iter().any(|t| matches!(t, Tok::Frac(_)));
    // Calendar and clock parts once
    let p = serial_to_parts(value, date1904, !has_fraction)?;
    let ampm = toks.iter().any(|t| matches!(t, Tok::AmPm { .. }));
    // A day or month name out of range prints nothing
    let name =
        |list: &[&'static str], i: i64| usize::try_from(i).ok().and_then(|i| list.get(i)).copied().unwrap_or_default();
    let mut out = String::new();
    // Tokens print in the order they were written
    for (i, tok) in toks.iter().enumerate() {
        match tok {
            Tok::Lit(s) => out.push_str(s),
            Tok::Slash => out.push('/'),
            Tok::Dot => out.push('.'),
            Tok::Comma => out.push(','),
            Tok::Ph(c) => out.push(*c),
            // [h] counts hours from zero
            Tok::Elapsed { c, n } => {
                let total = (value * 86_400.0 + 1e-6).floor();
                let v = match c {
                    'h' => (total / 3600.0).floor(),
                    'm' => (total / 60.0).floor(),
                    _ => total,
                };
                // Padded to the number of letters in the tag
                let width = *n;
                out.push_str(&format!("{:0>width$}", js::number_to_string(v)));
            }
            Tok::AmPm { long } => out.push_str(match (p.h >= 12, *long) {
                (true, true) => "PM",
                (true, false) => "P",
                (false, true) => "AM",
                (false, false) => "A",
            }),
            Tok::Frac(n) => {
                out.push('.');
                out.extend(format!("{:03}", p.ms).chars().take(*n));
            }
            Tok::Date { c, n } => {
                let n = *n;
                match c {
                    // yy or yyyy
                    'y' if n <= 2 => out.push_str(&format!("{:02}", p.y % 100)),
                    'y' => out.push_str(&format!("{:04}", p.y)),
                    // Day number, then weekday names
                    'd' if n <= 2 => out.push_str(&two(p.d, n)),
                    'd' if n == 3 => out.extend(name(&DAYS, p.weekday).chars().take(3)),
                    'd' => out.push_str(name(&DAYS, p.weekday)),
                    'h' => {
                        let h = if ampm { if p.h % 12 == 0 { 12 } else { p.h % 12 } } else { p.h };
                        out.push_str(&two(h, n));
                    }
                    's' => out.push_str(&two(p.s, n)),
                    // Minutes beside hours or seconds, else the month
                    _ if is_minute(toks, i) => out.push_str(&two(p.mi, n)),
                    _ if n <= 2 => out.push_str(&two(p.mo, n)),
                    _ => {
                        let month = name(&MONTHS, p.mo.saturating_sub(1));
                        let take = match n {
                            3 => 3,
                            5 => 1,
                            _ => month.len(),
                        };
                        out.extend(month.chars().take(take));
                    }
                }
            }
            _ => {}
        }
    }
    Some(out)
}

fn holds(op: &str, a: f64, b: f64) -> bool {
    #[expect(clippy::float_cmp, reason = "a format condition compares the stored value exactly")]
    // The operator was matched when the code was parsed
    match op {
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        ">=" => a >= b,
        "=" => a == b,
        // Only `<>` is left
        _ => a != b,
    }
}

impl NumFormat {
    /// Parses a format code; an empty code is General.
    #[must_use]
    pub fn parse(code: &str) -> Self {
        let source = if code.is_empty() { "General" } else { code };
        Self { code: code.to_owned(), sections: split_sections(source).iter().map(|s| parse_section(s)).collect() }
    }

    /// Whether any section formats a date or a time.
    #[must_use]
    pub fn is_date(&self) -> bool {
        self.code != "General" && self.sections.iter().any(|s| s.is_date)
    }

    /// Formats one value; `date1904` picks the workbook's date system.
    #[must_use]
    pub fn format(&self, value: Value<'_>, date1904: bool) -> Formatted {
        // Booleans ignore the format
        let plain = |text: String| Formatted { text, color: None };
        // Only numbers reach the section choice
        let value = match value {
            Value::Bool(b) => return plain(if b { "TRUE" } else { "FALSE" }.to_owned()),
            // Text goes through the section holding "@", if there is one
            Value::Text(text) => {
                let Some(section) = self.sections.iter().find(|s| s.is_text) else {
                    return plain(text.to_owned());
                };
                let out =
                    section.toks.iter().map(|t| if matches!(t, Tok::Text) { text } else { tok_text(t) }).collect();
                return Formatted { text: out, color: section.color };
            }
            Value::Number(v) => v,
        };
        if self.code.is_empty() || self.code == "General" {
            return plain(general_number(value));
        }
        self.format_sections(value, date1904).unwrap_or_else(|| plain(general_number(value)))
    }

    /// Picks the section for a number and renders it.
    fn format_sections(&self, value: f64, date1904: bool) -> Option<Formatted> {
        let numeric: Vec<&Section> = self.sections.iter().filter(|s| !s.is_text).collect();
        let conditional = numeric.iter().any(|s| s.cond.is_some());
        let mut own_negative = false;
        // Conditions first; otherwise the sections are positive, negative and zero
        let index = if conditional {
            numeric
                .iter()
                .position(|s| s.cond.is_some_and(|(op, b)| holds(op, value, b)))
                .or_else(|| numeric.iter().position(|s| s.cond.is_none()))
                .unwrap_or_else(|| numeric.len().saturating_sub(1))
        } else if numeric.len() <= 1 {
            0
        } else {
            own_negative = value < 0.0;
            match () {
                () if value < 0.0 => 1,
                () if numeric.len() == 2 || value > 0.0 => 0,
                () => 2,
            }
        };
        let section = numeric.get(index).or_else(|| numeric.first()).copied().or_else(|| self.sections.first())?;
        // A date section reads the number as a serial date
        if section.is_date {
            let text = format_date(section, value, date1904).unwrap_or_else(|| "#".repeat(10));
            return Some(Formatted { text, color: section.color });
        }
        let mut body = format_number(section, value);
        let literal_minus = section.toks.iter().any(|t| matches!(t, Tok::Lit(s) if s.contains('-')));
        let digits: String = body.chars().filter(|&c| c.is_ascii_digit() || c == '.').collect();
        // A lone section shows the minus itself; a negative section writes its own
        let second_of_conditions = conditional && index > 0;
        let lone = !own_negative && !second_of_conditions && js::to_number(&digits) != 0.0;
        // The first conditional section always takes a minus for a negative value
        if value < 0.0 && !literal_minus && (lone || (conditional && index == 0)) {
            body.insert(0, '-');
        }
        Some(Formatted { text: body, color: section.color })
    }
}

/// Formats one value with a format code.
#[must_use]
pub fn format_value(value: Value<'_>, code: &str) -> Formatted {
    NumFormat::parse(code).format(value, false)
}
