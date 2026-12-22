//! First-pass routing by content (`$SRC` `formats/detect-kind.ts`). The engine's own `detect` stays authoritative.

use crate::support::{FormatSupport, format_for_extension};
use crate::zip_directory::{list_zip_names, read_stored_entry};
use vd_contracts::DocumentKind;

/// The container family of the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Zip,
    Ole,
    Pdf,
    Rtf,
    Html,
    Json,
    Gzip,
    Fig,
    Text,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detection {
    pub container: Container,
    pub kind: Option<DocumentKind>,
    /// Format id when known ("docx", "xls", "odt", "csv").
    pub format: Option<&'static str>,
    /// An OLE container holding an encrypted OOXML package.
    pub encrypted: bool,
    /// The extension names a different kind than the content; the content wins.
    pub extension_mismatch: bool,
}

const OLE_SIGNATURE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
/// Readers accept junk before a PDF header within this many bytes.
const PDF_HEADER_WINDOW: usize = 1024;
/// How far into a JSON file the format member is looked for.
const JSON_HEADER_WINDOW: usize = 4096;
/// Central-directory entries read for routing.
const MAX_ZIP_ENTRIES: usize = 100_000;

/// A kind and its format, or nothing known.
type Found = Option<(DocumentKind, &'static str)>;

/// Offset of "%PDF-" and a digit within the first KiB.
fn pdf_header(bytes: &[u8]) -> Option<usize> {
    // A digit must follow, so the bare word in a text file does not count
    bytes
        .windows(6)
        .take(PDF_HEADER_WINDOW)
        .position(|w| w.starts_with(b"%PDF-") && w.get(5).is_some_and(u8::is_ascii_digit))
}

/// White space as `$SRC` sees it in bytes decoded as windows-1252.
fn is_space(byte: u8) -> bool {
    matches!(byte, 9..=13 | b' ' | 0xa0)
}

fn trim_start(bytes: &[u8]) -> &[u8] {
    let spaces = bytes.iter().take_while(|b| is_space(**b)).count();
    bytes.get(spaces..).unwrap_or_default()
}

/// The first `window` bytes without a UTF-8 byte-order mark and leading white space.
fn head(bytes: &[u8], window: usize) -> &[u8] {
    let head = bytes.get(..window.min(bytes.len())).unwrap_or_default();
    trim_start(head.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(head))
}

/// True when the bytes start a JSON object with `"format": "<one of names>"` in its first few KiB.
fn is_json_of(bytes: &[u8], names: &[&str]) -> bool {
    let text = head(bytes, JSON_HEADER_WINDOW);
    let key = b"\"format\"";
    // Not a JSON parser: only the header is looked at, as `$SRC`'s pattern does
    if !text.starts_with(b"{") {
        return false;
    }
    // Every place the key appears: white space, a colon, white space, the quoted name
    text.windows(key.len()).enumerate().filter(|(_, w)| *w == key).any(|(at, _)| {
        let rest = trim_start(text.get(at.saturating_add(key.len())..).unwrap_or_default());
        let Some(value) = rest.strip_prefix(b":").map(trim_start).and_then(|v| v.strip_prefix(b"\"")) else {
            return false;
        };
        names.iter().any(|n| value.strip_prefix(n.as_bytes()).is_some_and(|after| after.starts_with(b"\"")))
    })
}

/// True when the bytes hold `text` in UTF-16LE (OLE directory entry names).
fn contains_utf16(bytes: &[u8], text: &str) -> bool {
    let pattern: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    // A digit must follow, so the bare word in a text file does not count
    bytes.windows(pattern.len()).any(|w| w == pattern)
}

/// Kind and format from ZIP part names (OOXML, ODF, FigCraft, Figma).
fn from_zip(bytes: &[u8], names: &[String]) -> Found {
    use DocumentKind::{Design, Sheet, Slides, Word};
    // Part names are compared without case
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let has = |name: &str| lower.iter().any(|n| n == name);
    // The OOXML main parts are the strongest evidence
    let parts = [
        ("word/document.xml", Word, "docx"),
        ("xl/workbook.xml", Sheet, "xlsx"),
        ("xl/workbook.bin", Sheet, "xlsb"),
        ("ppt/presentation.xml", Slides, "pptx"),
    ];
    if let Some((_, kind, format)) = parts.into_iter().find(|p| has(p.0)) {
        return Some((kind, format));
    }
    // ODF names its type in the stored `mimetype` entry
    let mime = String::from_utf8_lossy(read_stored_entry(bytes, "mimetype").unwrap_or_default()).into_owned();
    let ends = |suffixes: &[&str]| suffixes.iter().any(|s| mime.ends_with(s));
    if ends(&["opendocument.text", "opendocument.text-template"]) {
        return Some((Word, "odt"));
    }
    if ends(&["opendocument.spreadsheet", "opendocument.spreadsheet-template"]) {
        return Some((Sheet, "ods"));
    }
    if ends(&["opendocument.presentation"]) {
        return Some((Slides, "odp"));
    }
    // FigCraft holds `document.json` at its root; Figma holds `canvas.fig` and no `document.json`
    if has("document.json") {
        return Some((Design, "figcraft"));
    }
    if has("canvas.fig") {
        return Some((Design, "fig"));
    }
    // A damaged package may still carry the format's folders
    lower.iter().find_map(|n| {
        [("word/", Word, "docx"), ("xl/", Sheet, "xlsx"), ("ppt/", Slides, "pptx")]
            .into_iter()
            .find(|f| n.starts_with(f.0))
            .map(|f| (f.1, f.2))
    })
}

/// Kind and format of an OLE file from its stream names; the flag marks an encrypted package.
fn from_ole(bytes: &[u8]) -> (Found, bool) {
    // Encrypted OOXML hides the real package in one stream
    if contains_utf16(bytes, "EncryptedPackage") {
        return (None, true);
    }
    // Legacy binaries are named by their main stream
    let found = if contains_utf16(bytes, "WordDocument") {
        Some((DocumentKind::Word, "doc"))
    } else if contains_utf16(bytes, "Workbook") || contains_utf16(bytes, "Book") {
        Some((DocumentKind::Sheet, "xls"))
    } else if contains_utf16(bytes, "PowerPoint Document") {
        Some((DocumentKind::Slides, "ppt"))
    } else {
        None
    };
    (found, false)
}

/// Routes bytes to a kind. `bytes` should be the whole file: ZIP directories sit at the end.
#[must_use]
pub fn detect_kind(bytes: &[u8], name: &str) -> Detection {
    // The extension is only a hint; the content decides
    let ext = format_for_extension(name);
    let of_ext = |e: &FormatSupport| (e.kind, e.format);
    let result = |container: Container, found: Found, encrypted: bool| Detection {
        container,
        kind: found.map(|f| f.0),
        format: found.map(|f| f.1),
        encrypted,
        extension_mismatch: found.zip(ext).is_some_and(|(f, e)| e.kind != f.0),
    };
    // 1. "PK": a ZIP container
    if bytes.len() >= 4 && bytes.starts_with(b"PK") {
        let found = list_zip_names(bytes, MAX_ZIP_ENTRIES).and_then(|names| from_zip(bytes, &names));
        // An unreadable zip named for FigCraft is a damaged design: the reader says so
        let damaged_design = found.is_none() && ext.is_some_and(|e| e.kind == DocumentKind::Design);
        return result(
            Container::Zip,
            if damaged_design { Some((DocumentKind::Design, "figcraft")) } else { found },
            false,
        );
    }
    // 1b. A bare Figma or FigJam canvas starts with "fig-"
    if bytes.len() >= 12 && bytes.starts_with(b"fig-") {
        return result(Container::Fig, Some((DocumentKind::Design, "fig")), false);
    }
    // 2. OLE: a legacy binary, or encrypted OOXML whose kind comes from the extension
    if bytes.starts_with(&OLE_SIGNATURE) {
        let (found, encrypted) = from_ole(bytes);
        let found = if encrypted { ext.map(of_ext) } else { found.or_else(|| ext.map(of_ext)) };
        return result(Container::Ole, found, encrypted);
    }
    // 3. PDF: the header at offset 0, or later only when the extension says PDF too
    let pdf = Some((DocumentKind::Pdf, "pdf"));
    if pdf_header(bytes).is_some_and(|at| at == 0 || ext.is_some_and(|e| e.format == "pdf")) {
        return result(Container::Pdf, pdf, false);
    }
    // 3b. JSON naming its format, or gzip when the extension says VectorCraft (the JSON is inside)
    if is_json_of(bytes, &["vectorcraft", "drawcraft"]) {
        return result(Container::Json, Some((DocumentKind::Vector, "vectorcraft")), false);
    }
    if is_json_of(bytes, &["figcraft"]) {
        return result(Container::Json, Some((DocumentKind::Design, "figcraft")), false);
    }
    if bytes.starts_with(&[0x1f, 0x8b]) && ext.is_some_and(|e| e.kind == DocumentKind::Vector) {
        return result(Container::Gzip, Some((DocumentKind::Vector, "vectorcraft")), false);
    }
    // A file named for VectorCraft or FigCraft that starts like JSON is damaged, not foreign
    let art = ext.filter(|e| matches!(e.kind, DocumentKind::Vector | DocumentKind::Design));
    if let Some(e) = art.filter(|_| head(bytes, 64).first().is_some_and(|b| matches!(b, b'{' | b'['))) {
        return result(Container::Json, Some(of_ext(e)), false);
    }
    // 4. Text formats, by their first bytes
    let start = head(bytes, 512).to_ascii_lowercase();
    if start.starts_with(b"{\\rtf") {
        return result(Container::Rtf, Some((DocumentKind::Word, "rtf")), false);
    }
    if start.starts_with(b"<!doctype html") || start.starts_with(b"<html") {
        return result(Container::Html, Some((DocumentKind::Word, "html")), false);
    }
    // 5. Plain text: the extension decides when the start holds no NUL
    let text = ext.filter(|e| matches!(e.format, "csv" | "tsv" | "md" | "txt"));
    if let Some(e) = text.filter(|_| !bytes.iter().take(4096).any(|b| *b == 0)) {
        return result(Container::Text, Some(of_ext(e)), false);
    }
    result(Container::Unknown, None, false)
}
