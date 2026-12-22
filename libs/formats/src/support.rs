//! The supported formats as data (`$SRC` `formats/support.ts`). Every row is view-only.

use vd_contracts::DocumentKind;

/// One row of the format matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatSupport {
    pub ext: &'static str,
    pub kind: DocumentKind,
    /// The format id engines and logs use.
    pub format: &'static str,
    pub openable: bool,
    pub legacy: bool,
    pub password: bool,
}

const fn row(
    ext: &'static str,
    kind: DocumentKind,
    format: &'static str,
    openable: bool,
    legacy: bool,
    password: bool,
) -> FormatSupport {
    FormatSupport { ext, kind, format, openable, legacy, password }
}

/// Every extension the viewer knows, including those it refuses.
#[rustfmt::skip]
pub const SUPPORTED_FORMATS: &[FormatSupport] = &[
    row("docx", DocumentKind::Word, "docx", true, false, true),
    row("docm", DocumentKind::Word, "docx", true, false, true),
    row("dotx", DocumentKind::Word, "docx", true, false, true),
    row("dotm", DocumentKind::Word, "docx", true, false, true),
    row("doc", DocumentKind::Word, "doc", true, true, true),
    row("dot", DocumentKind::Word, "doc", true, true, true),
    row("rtf", DocumentKind::Word, "rtf", true, false, false),
    row("odt", DocumentKind::Word, "odt", true, false, false),
    row("html", DocumentKind::Word, "html", true, false, false),
    row("htm", DocumentKind::Word, "html", true, false, false),
    row("md", DocumentKind::Word, "md", true, false, false),
    row("txt", DocumentKind::Word, "txt", true, false, false),
    row("xlsx", DocumentKind::Sheet, "xlsx", true, false, true),
    row("xlsm", DocumentKind::Sheet, "xlsx", true, false, true),
    row("xltx", DocumentKind::Sheet, "xlsx", true, false, true),
    row("xlsb", DocumentKind::Sheet, "xlsb", true, false, false),
    row("xls", DocumentKind::Sheet, "xls", true, true, true),
    row("ods", DocumentKind::Sheet, "ods", true, false, false),
    row("csv", DocumentKind::Sheet, "csv", true, false, false),
    row("tsv", DocumentKind::Sheet, "tsv", true, false, false),
    row("pdf", DocumentKind::Pdf, "pdf", true, false, true),
    row("vectorcraft", DocumentKind::Vector, "vectorcraft", true, false, false),
    row("drawcraft", DocumentKind::Vector, "vectorcraft", true, false, false),
    row("figcraft", DocumentKind::Design, "figcraft", true, false, false),
    row("fig", DocumentKind::Design, "fig", true, false, false),
    row("pptx", DocumentKind::Slides, "pptx", true, false, false),
    row("ppsx", DocumentKind::Slides, "pptx", true, false, false),
    row("potx", DocumentKind::Slides, "pptx", true, false, false),
    row("ppt", DocumentKind::Slides, "ppt", false, true, false),
    row("odp", DocumentKind::Slides, "odp", false, false, false),
];

/// The row for a file name's extension; a name without a dot has none.
#[must_use]
pub fn format_for_extension(name: &str) -> Option<&'static FormatSupport> {
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_lowercase();
    SUPPORTED_FORMATS.iter().find(|f| f.ext == ext)
}

/// The extensions the file picker offers for these kinds.
#[must_use]
pub fn extensions_for(kinds: &[DocumentKind]) -> Vec<&'static str> {
    SUPPORTED_FORMATS.iter().filter(|f| f.openable && kinds.contains(&f.kind)).map(|f| f.ext).collect()
}
