//! Text. Positions and lengths count UTF-16 units, as in Excel and in `$SRC`.

use vd_doc_rules::find::is_js_space;
use vd_engine_base::js;

use super::Fun;
use super::args::{Args, Res, Rounding, check, flag, flat, floor, num, num_or, one, round, search, txt, whole};
use crate::sheet::formula::eval::{Ctx, MAX_TEXT, text};
use crate::sheet::formula::value::{Scalar, VALUE, to_num, to_text};
use crate::sheet::numfmt::{NumFormat, Value as Shown};

/// Longest text `REPT` builds, Excel's limit for a cell.
const MAX_REPEAT: f64 = 32_767.0;

/// Joins pieces with a separator, and stops as soon as the result is too long.
fn join<'a>(pieces: impl IntoIterator<Item = &'a str>, separator: &str) -> Res<String> {
    // The separator stands between the pieces only
    let mut out = String::new();
    for (i, piece) in pieces.into_iter().enumerate() {
        if i > 0 {
            out.push_str(separator);
        }
        out.push_str(piece);
        // Each piece is within the limit, so this cannot overshoot far
        if out.len() > MAX_TEXT {
            return Err(VALUE.into());
        }
    }
    Ok(out)
}

/// The arguments from `from` on as texts.
fn texts(a: Args<'_>, from: usize, c: &Ctx<'_>) -> Res<Vec<std::rc::Rc<str>>> {
    flat(a.get(from..).unwrap_or_default(), c)?.into_iter().map(|v| to_text(&check(v)?)).collect()
}

fn text_join(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (separator, skip) = (txt(a, 0, c)?, flag(a, 1, c, true)?);
    let parts = texts(a, 2, c)?;
    // Empty pieces are left out unless the second argument says otherwise
    text(join(parts.iter().map(AsRef::as_ref).filter(|p: &&str| !skip || !p.is_empty()), &separator)?)
}

/// `LEFT` and `RIGHT`: `n` units from one end.
fn end(a: Args<'_>, c: &Ctx<'_>, right: bool) -> Res {
    let n = num_or(a, 1, c, 1.0)?;
    let s = txt(a, 0, c)?;
    // A negative count is an error
    if n < 0.0 {
        return Ok(VALUE.into());
    }
    // From the right a count below one, but not 0, reads as the start of the text, as `slice(-0.5)` does
    match (right, n == 0.0) {
        (false, _) => text(js::slice(&s, 0, Some(whole(n)))),
        (true, true) => text(String::new()),
        (true, false) => text(js::slice(&s, whole(-n), None)),
    }
}

fn mid(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (s, start, n) = (txt(a, 0, c)?, num(a, 1, c)?, num(a, 2, c)?);
    // Positions count from 1
    if start < 1.0 || n < 0.0 {
        return Ok(VALUE.into());
    }
    let from = whole(start - 1.0);
    text(js::slice(&s, from, Some(from.saturating_add(whole(n)))))
}

/// Puts a text in the place of `n` units.
fn replace(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (s, start, n) = (txt(a, 0, c)?, num(a, 1, c)?, num(a, 2, c)?);
    // Positions count from 1
    if start < 1.0 || n < 0.0 {
        return Ok(VALUE.into());
    }
    let (head, tail) = (js::slice(&s, 0, Some(whole(start - 1.0))), js::slice(&s, whole(start - 1.0 + n), None));
    text(format!("{head}{}{tail}", txt(a, 3, c)?))
}

/// Every place of a text, or with a fourth argument only that one.
fn substitute(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (s, from, to) = (txt(a, 0, c)?, txt(a, 1, c)?, txt(a, 2, c)?);
    // There is nothing to look for
    if from.is_empty() {
        return text(s.as_ref().to_owned());
    }
    // Without a number every occurrence is replaced
    if a.get(3).is_none() {
        return text(join(s.split(from.as_ref()), &to)?);
    }
    let wanted = num(a, 3, c)?;
    let mut out = String::new();
    for (i, part) in s.split(from.as_ref()).enumerate() {
        // The text before part `i` is occurrence `i`
        if i > 0 {
            out.push_str(if i as f64 == wanted { &to } else { &from });
        }
        out.push_str(part);
    }
    text(out)
}

/// A capital after every character that is no letter.
fn proper(s: &str) -> String {
    // Letters with accents count as letters
    let letter = |c: char| c.is_ascii_alphabetic() || ('\u{c0}'..='\u{24f}').contains(&c);
    let small = |c: char| c.is_ascii_lowercase() || ('\u{e0}'..='\u{24f}').contains(&c);
    let mut out = String::with_capacity(s.len());
    let mut before = None;
    for c in s.to_lowercase().chars() {
        // The start of the text counts as no letter
        if small(c) && !before.is_some_and(letter) {
            out.extend(c.to_uppercase())
        } else {
            out.push(c)
        }
        before = Some(c);
    }
    out
}

/// Runs of spaces become one, and white space at the ends goes.
fn trim(s: &str) -> String {
    // Runs of spaces become one
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    // White space of any kind goes at both ends
    out.trim_matches(is_js_space).to_owned()
}

/// Where a text stands in another, case and all.
fn find_text(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let hay: Vec<u16> = txt(a, 1, c)?.encode_utf16().collect();
    let needle: Vec<u16> = txt(a, 0, c)?.encode_utf16().collect();
    // A start before or past the text is moved to its end
    let from = (num_or(a, 2, c, 1.0)? - 1.0).max(0.0) as usize;
    let from = from.min(hay.len());
    let rest = hay.get(from..).unwrap_or_default();
    // Case matters here, and nothing is a wildcard
    let found = if needle.is_empty() { Some(0) } else { rest.windows(needle.len()).position(|w| w == needle) };
    Ok(found.map_or_else(|| VALUE.into(), |at| (at.saturating_add(from) as f64 + 1.0).into()))
}

/// As `FIND`, without case and with wildcards.
fn search_text(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let (pattern, s, start) = (txt(a, 0, c)?, txt(a, 1, c)?, num_or(a, 2, c, 1.0)? - 1.0);
    let found = search(&pattern, &js::slice(&s, whole(start), None), c)?;
    Ok(found.map_or_else(|| VALUE.into(), |at| (at as f64 + start + 1.0).into()))
}

fn repeat(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let n = floor(a, 1, c)?;
    let s = txt(a, 0, c)?;
    // Checked before anything is built
    let length = js::utf16_len(&s) as f64;
    // Nothing repeated is nothing, however often
    if n < 0.0 || n * length > MAX_REPEAT {
        return Ok(VALUE.into());
    }
    text(if s.is_empty() { String::new() } else { s.repeat(n as usize) })
}

/// The character of a number from 1 to `last`.
fn character(a: Args<'_>, c: &Ctx<'_>, last: u32) -> Res {
    let n = floor(a, 0, c)?;
    if !(1.0..=f64::from(last)).contains(&n) {
        return Ok(VALUE.into());
    }
    // Half of a surrogate pair is no character
    text(char::from_u32(n as u32).unwrap_or(char::REPLACEMENT_CHARACTER).to_string())
}

/// The number of the first character.
fn code(a: Args<'_>, c: &Ctx<'_>, of: impl Fn(&str) -> Option<u32>) -> Res {
    Ok(of(&txt(a, 0, c)?).map_or_else(|| VALUE.into(), |n| f64::from(n).into()))
}

/// A value through a number format.
fn formatted(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let v = check(one(a, 0, c)?)?;
    // The format is parsed like that of a cell
    let format = NumFormat::parse(&txt(a, 1, c)?);
    let date1904 = c.grid.date1904();
    text(match v {
        Scalar::Num(n) => format.format(Shown::Number(n), date1904).text,
        // Anything else is formatted as its text
        v => format.format(Shown::Text(&to_text(&v)?), date1904).text,
    })
}

/// Commas between groups of three digits. The digits after the point are grouped too when there are more than three,
/// as `$SRC`'s expression does.
fn grouped(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        // Between two digits, where the digits left are a multiple of three
        let before = i.checked_sub(1).and_then(|at| bytes.get(at)).is_some_and(u8::is_ascii_alphanumeric);
        let left = bytes.get(i..).unwrap_or_default().iter().take_while(|b| b.is_ascii_digit()).count();
        // The digits left end at the point, so the ones before and after it are grouped apart
        if before && left > 0 && left % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn fixed(a: Args<'_>, c: &Ctx<'_>) -> Res {
    let places = num_or(a, 1, c, 2.0)?;
    let x = round(num(a, 0, c)?, places, Rounding::Near);
    // JavaScript prints at most 100 places
    if places > 100.0 {
        return Ok(VALUE.into());
    }
    // Thousands are grouped unless the third argument is true
    let s = js::to_fixed(x, places.max(0.0) as usize);
    text(if flag(a, 2, c, false)? { s } else { grouped(&s) })
}

pub fn find(name: &str) -> Option<Fun> {
    Some(match name {
        // Joining and cutting
        "CONCATENATE" => |a, c| {
            let parts = (0..a.len()).map(|i| txt(a, i, c)).collect::<Res<Vec<_>>>()?;
            text(join(parts.iter().map(AsRef::as_ref), "")?)
        },
        "CONCAT" => |a, c| text(join(texts(a, 0, c)?.iter().map(AsRef::as_ref), "")?),
        "TEXTJOIN" => text_join,
        "LEN" => |a, c| Ok((js::utf16_len(&txt(a, 0, c)?) as f64).into()),
        "LEFT" => |a, c| end(a, c, false),
        "RIGHT" => |a, c| end(a, c, true),
        "MID" => mid,
        // Changing
        "UPPER" => |a, c| text(txt(a, 0, c)?.to_uppercase()),
        "LOWER" => |a, c| text(txt(a, 0, c)?.to_lowercase()),
        "PROPER" => |a, c| text(proper(&txt(a, 0, c)?)),
        "TRIM" => |a, c| text(trim(&txt(a, 0, c)?)),
        "CLEAN" => |a, c| text(txt(a, 0, c)?.chars().filter(|ch| *ch >= ' ').collect()),
        "SUBSTITUTE" => substitute,
        "REPLACE" => replace,
        "REPT" => repeat,
        // Looking into a text
        "FIND" => find_text,
        "SEARCH" => search_text,
        "EXACT" => |a, c| Ok((txt(a, 0, c)? == txt(a, 1, c)?).into()),
        // Characters and their numbers
        "CHAR" => |a, c| character(a, c, 255),
        "UNICHAR" => |a, c| character(a, c, 0x10_ffff),
        "CODE" => |a, c| code(a, c, |s| js::char_code_at(s, 0).map(u32::from)),
        "UNICODE" => |a, c| code(a, c, |s| s.chars().next().map(u32::from)),
        // Between text and number
        "VALUE" => |a, c| Ok(to_num(&check(one(a, 0, c)?)?)?.into()),
        "T" => |a, c| match one(a, 0, c)? {
            Scalar::Text(t) => Ok(Scalar::Text(t).into()),
            _ => text(String::new()),
        },
        "N" => |a, c| match one(a, 0, c)? {
            Scalar::Num(n) => Ok(n.into()),
            v => Ok(if v == Scalar::Bool(true) { 1.0 } else { 0.0 }.into()),
        },
        "TEXT" => formatted,
        "FIXED" => fixed,
        _ => return None,
    })
}
