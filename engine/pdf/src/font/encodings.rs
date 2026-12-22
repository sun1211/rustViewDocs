//! Character encodings and glyph names (ISO 32000-2 Annex D, Adobe glyph naming): StandardEncoding, WinAnsi, MacRoman,
//! the built-in encodings of Symbol and ZapfDingbats, glyph name to Unicode, and the CFF standard strings.
// Ported: $SRC packages/engine-ts/src/pdf/font/encodings.ts
// Engine: $PDFCRAFT fonts encodings.rs, hayro-interpret font/generated

use std::borrow::Cow;

/// ASCII glyph names for codes 0x20 to 0x7E, in order (code = Unicode).
#[rustfmt::skip]
const ASCII_NAMES: [&str; 95] = [
    "space", "exclam", "quotedbl", "numbersign", "dollar", "percent", "ampersand", "quotesingle",
    "parenleft", "parenright", "asterisk", "plus", "comma", "hyphen", "period", "slash",
    "zero", "one", "two", "three", "four", "five", "six", "seven",
    "eight", "nine", "colon", "semicolon", "less", "equal", "greater", "question",
    "at", "A", "B", "C", "D", "E", "F", "G",
    "H", "I", "J", "K", "L", "M", "N", "O",
    "P", "Q", "R", "S", "T", "U", "V", "W",
    "X", "Y", "Z", "bracketleft", "backslash", "bracketright", "asciicircum", "underscore",
    "grave", "a", "b", "c", "d", "e", "f", "g",
    "h", "i", "j", "k", "l", "m", "n", "o",
    "p", "q", "r", "s", "t", "u", "v", "w",
    "x", "y", "z", "braceleft", "bar", "braceright", "asciitilde",
];

/// Latin-1 supplement glyph names for codes 0xA0 to 0xFF, in order (code = Unicode).
#[rustfmt::skip]
const LATIN1_NAMES: [&str; 96] = [
    "space", "exclamdown", "cent", "sterling", "currency", "yen", "brokenbar", "section",
    "dieresis", "copyright", "ordfeminine", "guillemotleft", "logicalnot", "hyphen", "registered", "macron",
    "degree", "plusminus", "twosuperior", "threesuperior", "acute", "mu", "paragraph", "periodcentered",
    "cedilla", "onesuperior", "ordmasculine", "guillemotright", "onequarter", "onehalf", "threequarters", "questiondown",
    "Agrave", "Aacute", "Acircumflex", "Atilde", "Adieresis", "Aring", "AE", "Ccedilla",
    "Egrave", "Eacute", "Ecircumflex", "Edieresis", "Igrave", "Iacute", "Icircumflex", "Idieresis",
    "Eth", "Ntilde", "Ograve", "Oacute", "Ocircumflex", "Otilde", "Odieresis", "multiply",
    "Oslash", "Ugrave", "Uacute", "Ucircumflex", "Udieresis", "Yacute", "Thorn", "germandbls",
    "agrave", "aacute", "acircumflex", "atilde", "adieresis", "aring", "ae", "ccedilla",
    "egrave", "eacute", "ecircumflex", "edieresis", "igrave", "iacute", "icircumflex", "idieresis",
    "eth", "ntilde", "ograve", "oacute", "ocircumflex", "otilde", "odieresis", "divide",
    "oslash", "ugrave", "uacute", "ucircumflex", "udieresis", "yacute", "thorn", "ydieresis",
];

/// Names outside ASCII and Latin-1 with their Unicode values.
#[rustfmt::skip]
const EXTRA: [(&str, u32); 114] = [
    ("bullet", 0x2022), ("endash", 0x2013), ("emdash", 0x2014), ("quotedblleft", 0x201c), ("quotedblright", 0x201d), ("quoteleft", 0x2018),
    ("quoteright", 0x2019), ("quotesinglbase", 0x201a), ("quotedblbase", 0x201e), ("dagger", 0x2020), ("daggerdbl", 0x2021), ("ellipsis", 0x2026),
    ("perthousand", 0x2030), ("guilsinglleft", 0x2039), ("guilsinglright", 0x203a), ("fi", 0xfb01), ("fl", 0xfb02), ("ff", 0xfb00),
    ("ffi", 0xfb03), ("ffl", 0xfb04), ("florin", 0x192), ("circumflex", 0x2c6), ("tilde", 0x2dc), ("Scaron", 0x160),
    ("scaron", 0x161), ("Zcaron", 0x17d), ("zcaron", 0x17e), ("OE", 0x152), ("oe", 0x153), ("Ydieresis", 0x178),
    ("trademark", 0x2122), ("Euro", 0x20ac), ("fraction", 0x2044), ("dotlessi", 0x131), ("Lslash", 0x141), ("lslash", 0x142),
    ("breve", 0x2d8), ("caron", 0x2c7), ("dotaccent", 0x2d9), ("hungarumlaut", 0x2dd), ("ogonek", 0x2db), ("ring", 0x2da),
    ("minus", 0x2212), ("nbspace", 0xa0), ("sfthyphen", 0xad), ("middot", 0xb7), ("Delta", 0x2206), ("Omega", 0x2126),
    ("pi", 0x3c0), ("alpha", 0x3b1), ("beta", 0x3b2), ("gamma", 0x3b3), ("delta", 0x3b4), ("epsilon", 0x3b5),
    ("theta", 0x3b8), ("lambda", 0x3bb), ("sigma", 0x3c3), ("omega", 0x3c9), ("summation", 0x2211), ("product", 0x220f),
    ("radical", 0x221a), ("infinity", 0x221e), ("integral", 0x222b), ("approxequal", 0x2248), ("notequal", 0x2260), ("lessequal", 0x2264),
    ("greaterequal", 0x2265), ("partialdiff", 0x2202), ("lozenge", 0x25ca), ("apple", 0xf8ff), ("arrowleft", 0x2190), ("arrowup", 0x2191),
    ("arrowright", 0x2192), ("arrowdown", 0x2193), ("checkmark", 0x2713), ("Lcaron", 0x13d), ("lcaron", 0x13e), ("Cacute", 0x106),
    ("cacute", 0x107), ("Ccaron", 0x10c), ("ccaron", 0x10d), ("Dcaron", 0x10e), ("dcaron", 0x10f), ("Ecaron", 0x11a),
    ("ecaron", 0x11b), ("Nacute", 0x143), ("nacute", 0x144), ("Ncaron", 0x147), ("ncaron", 0x148), ("Rcaron", 0x158),
    ("rcaron", 0x159), ("Sacute", 0x15a), ("sacute", 0x15b), ("Tcaron", 0x164), ("tcaron", 0x165), ("Uring", 0x16e),
    ("uring", 0x16f), ("Zacute", 0x179), ("zacute", 0x17a), ("Zdotaccent", 0x17b), ("zdotaccent", 0x17c), ("Aogonek", 0x104),
    ("aogonek", 0x105), ("Eogonek", 0x118), ("eogonek", 0x119), ("Gbreve", 0x11e), ("gbreve", 0x11f), ("Idotaccent", 0x130),
    ("Scedilla", 0x15e), ("scedilla", 0x15f), ("Amacron", 0x100), ("amacron", 0x101), ("Abreve", 0x102), ("abreve", 0x103),
];

/// The upper-half codes StandardEncoding defines; every other code stays unmapped.
#[rustfmt::skip]
const STANDARD_HIGH: [(u8, &str); 54] = [
    (161, "exclamdown"), (162, "cent"), (163, "sterling"), (164, "fraction"), (165, "yen"), (166, "florin"),
    (167, "section"), (168, "currency"), (169, "quotesingle"), (170, "quotedblleft"), (171, "guillemotleft"), (172, "guilsinglleft"),
    (173, "guilsinglright"), (174, "fi"), (175, "fl"), (177, "endash"), (178, "dagger"), (179, "daggerdbl"),
    (180, "periodcentered"), (182, "paragraph"), (183, "bullet"), (184, "quotesinglbase"), (185, "quotedblbase"), (186, "quotedblright"),
    (187, "guillemotright"), (188, "ellipsis"), (189, "perthousand"), (191, "questiondown"), (193, "grave"), (194, "acute"),
    (195, "circumflex"), (196, "tilde"), (197, "macron"), (198, "breve"), (199, "dotaccent"), (200, "dieresis"),
    (202, "ring"), (203, "cedilla"), (205, "hungarumlaut"), (206, "ogonek"), (207, "caron"), (208, "emdash"),
    (225, "AE"), (227, "ordfeminine"), (232, "Lslash"), (233, "Oslash"), (234, "OE"), (235, "ordmasculine"),
    (241, "ae"), (245, "dotlessi"), (248, "lslash"), (249, "oslash"), (250, "oe"), (251, "germandbls"),
];

/// WinAnsi codes 0x80 to 0x9F: typographic punctuation; undefined slots show a bullet, as Acrobat does.
#[rustfmt::skip]
const WIN_ANSI_HIGH: [&str; 32] = [
    "Euro", "bullet", "quotesinglbase", "florin", "quotedblbase", "ellipsis", "dagger", "daggerdbl",
    "circumflex", "perthousand", "Scaron", "guilsinglleft", "OE", "bullet", "Zcaron", "bullet",
    "bullet", "quoteleft", "quoteright", "quotedblleft", "quotedblright", "bullet", "endash", "emdash",
    "tilde", "trademark", "scaron", "guilsinglright", "oe", "bullet", "zcaron", "Ydieresis",
];

/// Mac OS Roman, codes 0x80 to 0xFF as Unicode.
const MAC_ROMAN_HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»… ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/// The Adobe Symbol font, codes 0x20 to 0x7E.
const SYMBOL_LOW: &str =
    " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";

/// The Adobe Symbol font from 0xA0: symbols, arrows, set theory, big operators.
const SYMBOL_HIGH: &str = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ 〉∫⌠⎮⌡";

/// CFF standard strings 96 to 228.
#[rustfmt::skip]
const CFF_REST: [&str; 133] = [
    "exclamdown", "cent", "sterling", "fraction", "yen", "florin", "section", "currency",
    "quotesingle", "quotedblleft", "guillemotleft", "guilsinglleft", "guilsinglright", "fi", "fl", "endash",
    "dagger", "daggerdbl", "periodcentered", "paragraph", "bullet", "quotesinglbase", "quotedblbase", "quotedblright",
    "guillemotright", "ellipsis", "perthousand", "questiondown", "grave", "acute", "circumflex", "tilde",
    "macron", "breve", "dotaccent", "dieresis", "ring", "cedilla", "hungarumlaut", "ogonek",
    "caron", "emdash", "AE", "ordfeminine", "Lslash", "Oslash", "OE", "ordmasculine",
    "ae", "dotlessi", "lslash", "oslash", "oe", "germandbls", "onesuperior", "logicalnot",
    "mu", "trademark", "Eth", "onehalf", "plusminus", "Thorn", "onequarter", "divide",
    "brokenbar", "degree", "thorn", "threequarters", "twosuperior", "registered", "minus", "eth",
    "multiply", "threesuperior", "copyright", "Aacute", "Acircumflex", "Adieresis", "Agrave", "Aring",
    "Atilde", "Ccedilla", "Eacute", "Ecircumflex", "Edieresis", "Egrave", "Iacute", "Icircumflex",
    "Idieresis", "Igrave", "Ntilde", "Oacute", "Ocircumflex", "Odieresis", "Ograve", "Otilde",
    "Scaron", "Uacute", "Ucircumflex", "Udieresis", "Ugrave", "Yacute", "Ydieresis", "Zcaron",
    "aacute", "acircumflex", "adieresis", "agrave", "aring", "atilde", "ccedilla", "eacute",
    "ecircumflex", "edieresis", "egrave", "iacute", "icircumflex", "idieresis", "igrave", "ntilde",
    "oacute", "ocircumflex", "odieresis", "ograve", "otilde", "scaron", "uacute", "ucircumflex",
    "udieresis", "ugrave", "yacute", "ydieresis", "zcaron",
];

/// Longest glyph name that is given a meaning (real names are far shorter; `$SRC` has no limit).
pub const MAX_GLYPH_NAME_BYTES: usize = 1024;

/// An encoding: character code to glyph name, `None` for unmapped codes.
pub type Encoding = [Option<Cow<'static, str>>; 256];

/// An encoding with no code mapped.
pub(crate) fn empty_encoding() -> Encoding {
    std::array::from_fn(|_| None)
}

/// Puts `names` at consecutive codes from `first`.
fn fill(e: &mut Encoding, first: usize, names: &[&'static str]) {
    for (slot, &name) in e.iter_mut().skip(first).zip(names) {
        *slot = Some(Cow::Borrowed(name));
    }
}

/// `StandardEncoding` (Annex D.2): the Type 1 built-in default.
#[must_use]
pub fn standard_encoding() -> Encoding {
    let mut e = empty_encoding();
    fill(&mut e, 0x20, &ASCII_NAMES);
    // Quotes differ from ASCII: 0x27 is quoteright and 0x60 is quoteleft
    fill(&mut e, 0x27, &["quoteright"]);
    fill(&mut e, 0x60, &["quoteleft"]);
    // Only the upper-half codes that StandardEncoding defines
    for (code, name) in STANDARD_HIGH {
        fill(&mut e, usize::from(code), &[name]);
    }
    e
}

/// `WinAnsiEncoding` (Windows code page 1252 as PDF defines it).
fn win_ansi_encoding() -> Encoding {
    let mut e = empty_encoding();
    // ASCII, the delete slot, typographic punctuation, then Latin-1
    fill(&mut e, 0x20, &ASCII_NAMES);
    fill(&mut e, 0x7f, &["bullet"]);
    fill(&mut e, 0x80, &WIN_ANSI_HIGH);
    fill(&mut e, 0xa0, &LATIN1_NAMES);
    e
}

/// `MacRomanEncoding`: the high half is listed as Unicode, its names come from the reverse table.
fn mac_roman_encoding() -> Encoding {
    let mut e = empty_encoding();
    // The low half is ASCII
    fill(&mut e, 0x20, &ASCII_NAMES);
    // At most the 128 codes above ASCII
    for (slot, ch) in e.iter_mut().skip(0x80).zip(MAC_ROMAN_HIGH.chars()) {
        *slot = Some(match name_of(u32::from(ch)) {
            Some(name) => Cow::Borrowed(name),
            None => Cow::Owned(unicode_to_glyph_name(u32::from(ch))),
        });
    }
    e
}

/// The base encoding named by `/Encoding` or `/BaseEncoding`; `None` for other names.
#[must_use]
pub fn base_encoding_by_name(name: &str) -> Option<Encoding> {
    // Only three base encodings are carried; Mac Expert and others are not
    match name {
        "WinAnsiEncoding" => Some(win_ansi_encoding()),
        "MacRomanEncoding" => Some(mac_roman_encoding()),
        "StandardEncoding" => Some(standard_encoding()),
        _ => None,
    }
}

/// CFF standard strings 0 to 228 (ISOAdobe); higher ids belong to Expert sets and are not listed.
#[must_use]
pub fn cff_standard_string(sid: usize) -> Option<&'static str> {
    let Some(ascii) = sid.checked_sub(1) else { return Some(".notdef") };
    // Ids 1 to 95 are the ASCII names, with the curly quote names where ASCII has the straight ones
    match ASCII_NAMES.get(ascii) {
        Some(&"quotesingle") => Some("quoteright"),
        Some(&"grave") => Some("quoteleft"),
        Some(&name) => Some(name),
        // Ids 96 to 228
        None => CFF_REST.get(ascii.saturating_sub(ASCII_NAMES.len())).copied(),
    }
}

/// The table value of a name: ASCII first, then Latin-1, then the explicit list.
fn table_unicode(name: &str) -> Option<u32> {
    // The position in a list is the offset from its first code point
    let at = |list: &[&str], first: u32| list.iter().zip(first..).find(|(n, _)| **n == name).map(|(_, code)| code);
    at(&ASCII_NAMES, 0x20)
        .or_else(|| at(&LATIN1_NAMES, 0xa0))
        .or_else(|| EXTRA.iter().find(|(n, _)| *n == name).map(|&(_, code)| code))
}

/// The preferred table name of a code point: the first registered wins, so ASCII does.
fn name_of(cp: u32) -> Option<&'static str> {
    // The two ordered lists are indexed by code point
    let at =
        |list: &'static [&'static str], first: u32| cp.checked_sub(first).and_then(|i| list.get(i as usize)).copied();
    at(&ASCII_NAMES, 0x20)
        .or_else(|| at(&LATIN1_NAMES, 0xa0))
        .or_else(|| EXTRA.iter().find(|&&(_, code)| code == cp).map(|&(name, _)| name))
}

/// Hex digits as the glyph naming rules want them: upper case only.
fn upper_hex(text: &str) -> Option<u32> {
    let is_digit = |b: u8| b.is_ascii_digit() || (b'A'..=b'F').contains(&b);
    text.bytes().all(is_digit).then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

/// Unicode text of a glyph name: table, `uniXXXX…`, `uXXXX…`, ligature parts `f_i`, suffixes `.alt`.
#[must_use]
pub fn glyph_name_to_unicode(name: &str) -> Option<String> {
    if name.len() > MAX_GLYPH_NAME_BYTES {
        return None;
    }
    // Strip a variant suffix ("a.sc" is "a")
    let base = match name.find('.') {
        Some(dot) if !name.starts_with('.') => name.get(..dot).unwrap_or(name),
        _ => name,
    };
    // Ligature components: every part needs a meaning (a part has no '_', so this recurses once)
    if base.contains('_') {
        return base.split('_').map(glyph_name_to_unicode).collect();
    }
    if let Some(known) = table_unicode(base) {
        return char::from_u32(known).map(String::from);
    }
    // uniXXXX: groups of four hex digits, each one UTF-16 unit
    if let Some(digits) = base.strip_prefix("uni")
        && !digits.is_empty()
        && digits.len().is_multiple_of(4)
        && digits.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    {
        let units: Vec<u16> = digits
            .as_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .filter_map(|g| std::str::from_utf8(g).ok().and_then(upper_hex))
            .filter_map(|v| u16::try_from(v).ok())
            .collect();
        // A lone surrogate cannot be kept in a Rust string: it becomes U+FFFD (still one unit)
        return Some(String::from_utf16_lossy(&units));
    }
    // uXXXX to uXXXXXX: one code point; surrogates and values past U+10FFFF name nothing
    let digits = base.strip_prefix('u').filter(|d| (4..=6).contains(&d.len()))?;
    upper_hex(digits).and_then(char::from_u32).map(String::from)
}

/// The glyph name for a code point (`uniXXXX` when the table has none).
#[must_use]
pub fn unicode_to_glyph_name(cp: u32) -> String {
    name_of(cp).map_or_else(|| format!("uni{cp:04X}"), str::to_owned)
}

/// Unicode for a code of a non-embedded Symbol font.
#[must_use]
pub fn symbol_unicode(code: u32) -> Option<char> {
    // Two runs: 0x20 to 0x7E and from 0xA0
    let (table, first) = if code < 0xa0 { (SYMBOL_LOW, 0x20) } else { (SYMBOL_HIGH, 0xa0) };
    table.chars().nth(code.checked_sub(first)? as usize)
}

/// Unicode for a code of a non-embedded `ZapfDingbats` font.
#[must_use]
pub fn dingbats_unicode(code: u32) -> Option<char> {
    // Mostly sequential from U+2701, with a few codes pointing at older blocks
    let cp = match code {
        0x25 => 0x260e,
        0x2a => 0x261b,
        0x2b => 0x261e,
        0x6c => 0x25cf,
        0x6e => 0x25a0,
        0x73 => 0x25b2,
        0x74 => 0x25bc,
        0x75 => 0x25c6,
        0x77 => 0x25d7,
        0x21..=0x7e => code.saturating_add(0x26e0),
        // Arrows and numbered circles
        0xa1..=0xef => code.saturating_add(0x26c0),
        _ => return None,
    };
    char::from_u32(cp)
}
