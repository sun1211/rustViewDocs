//! PDF object model (ISO 32000-2 §7.3). Immutable, cheap to clone; PDF `null` is `PdfObj::Null`.
// Ported: $SRC packages/engine-ts/src/pdf/objects.ts
// Engine: $PDFCRAFT cos::object (Object, Dict, Stream), hayro-syntax object/*

use std::ops::Deref;
use std::sync::Arc;

use indexmap::IndexMap;

/// A dictionary: names (without slash) to objects, in file order (a repeated key keeps its first place).
pub type PdfDict = IndexMap<String, PdfObj>;

/// An indirect reference (`12 0 R`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PdfRef {
    pub num: i64,
    pub gen_num: i64,
}

/// Bytes shared with the buffer they were cut from, so streams never copy the file.
#[derive(Clone, Debug)]
pub struct Bytes {
    buf: Arc<[u8]>,
    start: usize,
    end: usize,
}

impl Bytes {
    /// The window `start..end` of `buf`, clamped into it.
    #[must_use]
    pub fn slice(buf: &Arc<[u8]>, start: usize, end: usize) -> Self {
        // Offsets come from the file: clamp so the window is always inside the buffer
        let end = end.min(buf.len());
        Self { buf: buf.clone(), start: start.min(end), end }
    }
}

impl<T: Into<Arc<[u8]>>> From<T> for Bytes {
    fn from(value: T) -> Self {
        let buf = value.into();
        let end = buf.len();
        Self { buf, start: 0, end }
    }
}

impl Deref for Bytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.buf.get(self.start..self.end).unwrap_or_default()
    }
}

/// A stream: its dictionary and its still-encoded bytes (decrypted already when the file is encrypted).
#[derive(Clone, Debug)]
pub struct PdfStream {
    pub dict: Arc<PdfDict>,
    pub raw: Bytes,
    pub num: i64,
    pub gen_num: i64,
}

impl PdfStream {
    #[must_use]
    pub fn new(dict: PdfDict, raw: impl Into<Bytes>, num: i64, gen_num: i64) -> Self {
        Self { dict: Arc::new(dict), raw: raw.into(), num, gen_num }
    }
}

/// Any PDF object. Names and keywords keep one character per byte.
#[derive(Clone, Debug, Default)]
pub enum PdfObj {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Name(Arc<str>),
    String(Arc<[u8]>),
    Ref(PdfRef),
    Stream(Arc<PdfStream>),
    Keyword(Arc<str>),
    Array(Arc<[PdfObj]>),
    Dict(Arc<PdfDict>),
}

impl PdfObj {
    /// A name object.
    #[must_use]
    pub fn name_of(text: &str) -> Self {
        Self::Name(text.into())
    }

    /// The dictionary of a dictionary or of a stream.
    #[must_use]
    pub fn as_dict(&self) -> Option<&Arc<PdfDict>> {
        // A stream answers with its own dictionary
        match self {
            Self::Dict(d) => Some(d),
            Self::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }

    /// The elements of an array.
    #[must_use]
    pub fn as_array(&self) -> Option<&[PdfObj]> {
        // No other object counts as an array
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The text of a name object.
    #[must_use]
    pub fn as_name(&self) -> Option<&str> {
        // Strings are not names
        match self {
            Self::Name(n) => Some(n),
            _ => None,
        }
    }

    /// The bytes of a string object.
    #[must_use]
    pub fn as_string(&self) -> Option<&[u8]> {
        // Names are not strings
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// A finite number.
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        // Overflowed numbers are treated as absent
        match self {
            Self::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }

    /// A finite whole number.
    #[must_use]
    pub fn int(&self) -> Option<f64> {
        self.number().filter(|n| n.fract() == 0.0)
    }

    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
}

/// The entry of a dictionary, `Null` when it is absent.
#[must_use]
pub fn entry<'a>(dict: &'a PdfDict, key: &str) -> &'a PdfObj {
    static NULL: PdfObj = PdfObj::Null;
    dict.get(key).unwrap_or(&NULL)
}

/// Decodes a string object as a PDF text string: UTF-16 or UTF-8 by byte-order mark, else PDFDocEncoding.
#[must_use]
pub fn text_of(bytes: &[u8]) -> String {
    // Two bytes per unit after the mark; a lone trailing byte is dropped
    let utf16 = |rest: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&pair| read(pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        // Little-endian is not in the spec, but some tools write it
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        // UTF-8 with a byte-order mark (PDF 2.0)
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // PDFDocEncoding: Latin-1 except where typographic punctuation sits
        _ => bytes.iter().map(|&b| pdf_doc_char(b)).collect(),
    }
}

/// PDFDocEncoding code points that differ from Latin-1 (ISO 32000-2 Annex D.2).
fn pdf_doc_char(byte: u8) -> char {
    // 0x18..=0x1f: the spacing accents
    const LOW: [u16; 8] = [0x2d8, 0x2c7, 0x2c6, 0x2d9, 0x2dd, 0x2db, 0x2da, 0x2dc];
    // 0x80..=0x9e: punctuation, ligatures and extended letters
    const HIGH: [u16; 31] = [
        0x2022, 0x2020, 0x2021, 0x2026, 0x2014, 0x2013, 0x192, 0x2044, 0x2039, 0x203a, 0x2212, 0x2030, 0x201e, 0x201c,
        0x201d, 0x2018, 0x2019, 0x201a, 0x2122, 0xfb01, 0xfb02, 0x141, 0x152, 0x160, 0x178, 0x17d, 0x131, 0x142, 0x153,
        0x161, 0x17e,
    ];
    let mapped = match byte {
        0x18..=0x1f => LOW.get(usize::from(byte.wrapping_sub(0x18))).copied(),
        0x80..=0x9e => HIGH.get(usize::from(byte.wrapping_sub(0x80))).copied(),
        // The euro sign sits apart from the rest
        0xa0 => Some(0x20ac),
        _ => None,
    };
    mapped.and_then(|c| char::from_u32(u32::from(c))).unwrap_or(char::from(byte))
}
