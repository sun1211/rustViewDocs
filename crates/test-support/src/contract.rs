//! What every `DocumentEngine` must do, on the same files, whether it runs in this process or behind a pipe.
// Ported: $SRC packages/core/src/testing/document-engine.contract.ts

use vd_contracts::{
    CancelToken, CellRange, CivilDateTime, DocumentEngine, DocumentKind, ENGINE_API_VERSION, EngineDocument,
    EngineError, EngineOpenRequest, PageRenderRequest, PagedHandle, Secret, SheetHandle, SlideRenderRequest,
    SlidesHandle, TextRun,
};

use vd_formats::{LimitsProfile, limits_for};

use crate::{fixtures, read};

/// The scale of the drawn page or slide.
const SCALE: f64 = 0.5;
/// Rows and columns of a sheet whose text is read.
const SHEET_PART: (u32, u32) = (500, 100);

/// One file with what an engine must report for it.
#[derive(Clone, Copy, Debug)]
pub struct ContractFile {
    pub name: &'static str,
    /// Below `fixtures/corpus`: the bytes `$SRC`'s builders gave its own suite.
    path: &'static str,
    kind: DocumentKind,
    format: &'static str,
    /// Text that must appear in the document.
    text: &'static str,
    /// Pages, slides or sheets, where the suite names them.
    count: Option<u32>,
    password: Option<&'static str>,
}

const fn file(name: &'static str, path: &'static str, kind: DocumentKind, text: &'static str) -> ContractFile {
    // The format is the ending of every one of these names
    ContractFile { name, path, kind, format: ending(name), text, count: None, password: None }
}

/// What follows the last dot.
const fn ending(name: &'static str) -> &'static str {
    let mut left = name;
    // `split_once` cannot be used in a constant
    while let Some((first, rest)) = left.as_bytes().split_first() {
        // ASCII names only, so every cut is a text
        let Ok(rest) = std::str::from_utf8(rest) else { return "" };
        left = rest;
        if *first == b'.' {
            break;
        }
    }
    left
}

impl ContractFile {
    const fn count(self, count: u32) -> Self {
        Self { count: Some(count), ..self }
    }

    const fn password(self, password: &'static str) -> Self {
        Self { password: Some(password), ..self }
    }
}

use DocumentKind::{Design, Pdf, Sheet, Slides, Vector, Word};

/// Every format the engine reads, and two encrypted files.
pub const FILES: [ContractFile; 18] = [
    file("a.docx", "word/a-ab5c44b9.docx", Word, "Quarterly Report"),
    file("a.xlsx", "sheet/a-2efae2b8.xlsx", Sheet, "Alpha").count(2),
    file("a.pptx", "slides/a-af2757ae.pptx", Slides, "Welcome to ViewDocs").count(3),
    file("a.odt", "word/a-97ca0e31.odt", Word, "ODT Heading"),
    file("a.ods", "sheet/a-883ac8eb.ods", Sheet, "Item").count(1),
    file("a.rtf", "word/a-9ca2f18a.rtf", Word, "RTF Heading"),
    file("a.html", "word/a-a18a64b6.html", Word, "HTML Heading"),
    file("a.md", "word/a-6807a048.md", Word, "MD Heading"),
    file("a.txt", "word/a-849eb0c2.txt", Word, "Plain text line one"),
    file("a.csv", "sheet/a-e98c7e8f.csv", Sheet, "Smith, J").count(1),
    file("a.doc", "word/a-79f07b67.doc", Word, "Legacy doc text"),
    file("a.xls", "sheet/a-b8fdcf69.xls", Sheet, "Hello").count(1),
    file("a.xlsb", "other/a-3cb12e1d.xlsb", Sheet, "Bin text").count(1),
    file("secret.docx", "word/secret-311b3942.docx", Word, "Quarterly Report").password("pw"),
    file("a.pdf", "pdf/a-ee2748ae.pdf", Pdf, "Hello PDF world").count(1),
    file("a.vectorcraft", "vector/a-8f1db11a.vectorcraft", Vector, "Hello vector world").count(1),
    file("a.figcraft", "design/a-3b60b701.figcraft", Design, "Hello design world").count(1),
    file("secret.pdf", "pdf/secret-9c6b2878.pdf", Pdf, "Hello PDF world").count(1).password("pw"),
];

/// Why an engine does not keep the contract.
pub type Broken = String;

/// One case of the suite.
#[derive(Clone, Copy, Debug)]
pub enum Case {
    VersionAndCapabilities,
    NotADocument,
    DamagedPackage,
    Detects(&'static ContractFile),
    Opens(&'static ContractFile),
    Cancelled(&'static ContractFile),
    Truncated(&'static ContractFile),
    /// Only for files with a password.
    AsksForPassword(&'static ContractFile),
}

/// Every case, in the order of `$SRC`. That no engine can write is checked on the source: `crates/contracts`.
#[must_use]
pub fn cases() -> Vec<Case> {
    let mut all = vec![Case::VersionAndCapabilities, Case::NotADocument];
    for file in &FILES {
        all.extend([Case::Detects(file), Case::Opens(file), Case::Cancelled(file), Case::Truncated(file)]);
        // Two of the files are encrypted
        all.extend(file.password.map(|_| Case::AsksForPassword(file)));
    }
    // Last, as in `$SRC`
    all.push(Case::DamagedPackage);
    all
}

/// The file of this name.
#[must_use]
pub fn file_named(name: &str) -> Option<&'static ContractFile> {
    FILES.iter().find(|file| file.name == name)
}

/// Runs the whole suite. What comes back is empty when the engine keeps the contract.
#[must_use]
pub fn document_engine_contract(engine: &dyn DocumentEngine) -> Vec<Broken> {
    let run = |case: Case| case.run(engine).err().map(|broken| format!("{case:?}: {broken}"));
    cases().into_iter().filter_map(run).collect()
}

/// `Err` with the words when `holds` is false.
fn ensure(holds: bool, broken: impl FnOnce() -> Broken) -> Result<(), Broken> {
    if holds { Ok(()) } else { Err(broken()) }
}

/// An open request at the limits of the suite.
fn request(name: &str, bytes: &[u8], password: Option<&str>) -> EngineOpenRequest {
    let limits = limits_for(LimitsProfile::Desktop);
    // The day of the oracle
    let today = CivilDateTime { year: 2026, month: 1, day: 15, hour: 12, minute: 0, second: 0 };
    EngineOpenRequest { name: name.to_owned(), bytes: bytes.into(), password: password.map(Secret::new), limits, today }
}

/// The class of the error, or that there was none.
fn class_of(opened: Result<EngineDocument, EngineError>) -> &'static str {
    opened.err().map_or("opened", |error| error.class_name())
}

impl Case {
    /// Runs this case against `engine`.
    ///
    /// # Errors
    /// What the engine did instead.
    pub fn run(self, engine: &dyn DocumentEngine) -> Result<(), Broken> {
        // Each case reads its own copy of the file
        match self {
            Self::VersionAndCapabilities => version_and_capabilities(engine),
            Self::NotADocument => not_a_document(engine),
            Self::DamagedPackage => damaged_package(engine),
            // The five cases about one file
            Self::Detects(file) => detects(engine, file, &bytes_of(file)?),
            Self::Opens(file) => opens(engine, file, &bytes_of(file)?),
            Self::Cancelled(file) => cancelled(engine, file, &bytes_of(file)?),
            Self::Truncated(file) => truncated(engine, file, &bytes_of(file)?),
            Self::AsksForPassword(file) => asks_for_password(engine, file, &bytes_of(file)?),
        }
    }
}

fn bytes_of(file: &ContractFile) -> Result<Vec<u8>, Broken> {
    read(&fixtures().join("corpus").join(file.path)).map_err(|error| error.to_string())
}

fn open(
    engine: &dyn DocumentEngine,
    name: &str,
    bytes: &[u8],
    password: Option<&str>,
) -> Result<EngineDocument, EngineError> {
    engine.open(request(name, bytes, password), &CancelToken::default())
}

fn version_and_capabilities(engine: &dyn DocumentEngine) -> Result<(), Broken> {
    // The app is built against one version
    let version = engine.api_version();
    ensure(version == ENGINE_API_VERSION, || format!("version {version}"))?;
    // Every format the suite opens is announced under its kind
    for file in &FILES {
        let listed = engine.capabilities().of(file.kind);
        ensure(listed.formats.iter().any(|format| format == file.format), || format!("{} not listed", file.format))?;
        ensure(file.password.is_none() || listed.password, || format!("{:?}: no password", file.kind))?;
    }
    Ok(())
}

fn not_a_document(engine: &dyn DocumentEngine) -> Result<(), Broken> {
    let class = class_of(open(engine, "x.docx", b"plain text, not a zip", None));
    ensure(class == "UnsupportedFormatError", || class.to_owned())
}

/// The signature of a ZIP file and nothing behind it.
fn damaged_package(engine: &dyn DocumentEngine) -> Result<(), Broken> {
    // A local file header, 64 bytes in all
    let mut bytes = [0; 64];
    bytes[..4].copy_from_slice(b"PK\x03\x04");
    let class = class_of(open(engine, "a.docx", &bytes, None));
    ensure(matches!(class, "CorruptDocumentError" | "UnsupportedFormatError"), || class.to_owned())
}

fn detects(engine: &dyn DocumentEngine, file: &ContractFile, bytes: &[u8]) -> Result<(), Broken> {
    let found = engine.detect(bytes, file.name).ok_or("not detected")?;
    // The exact source format too, and whether a password will be asked
    ensure((found.kind, found.format.as_str()) == (file.kind, file.format), || format!("{found:?}"))
}

/// Opens it, reads its text and counts, and draws the first page at the wanted size.
fn opens(engine: &dyn DocumentEngine, file: &ContractFile, bytes: &[u8]) -> Result<(), Broken> {
    let document = open(engine, file.name, bytes, file.password).map_err(|error| error.to_string())?;
    // Words, counts and pixels depend on the kind
    let (text, count) = match &document {
        EngineDocument::Word(h) => (h.text(None), drawn_page(&**h)?),
        EngineDocument::Pdf(h) => (h.text(None), drawn_page(&**h)?),
        EngineDocument::Vector(h) => (h.text(None), drawn_page(&**h)?),
        EngineDocument::Design(h) => (h.text(None), drawn_page(&**h)?),
        EngineDocument::Slides(h) => (slides_text(&**h), drawn_slide(&**h)?),
        EngineDocument::Sheet(h) => (sheets_text(&**h)?, styled_sheets(&**h)?),
    };
    ensure(kind_of(&document) == file.kind, || format!("opened as {:?}", kind_of(&document)))?;
    // One question at a time, so the answer says what is wrong
    ensure(text.contains(file.text), || format!("{:?} is not in the text", file.text))?;
    ensure(file.count.is_none_or(|wanted| wanted == count), || format!("{count} parts, not {:?}", file.count))
}

/// The kind by the handle itself, not by what it says.
fn kind_of(document: &EngineDocument) -> DocumentKind {
    // One arm for each kind
    match document {
        EngineDocument::Word(_) => Word,
        EngineDocument::Pdf(_) => Pdf,
        EngineDocument::Vector(_) => Vector,
        EngineDocument::Design(_) => Design,
        // These two have no pages
        EngineDocument::Slides(_) => Slides,
        EngineDocument::Sheet(_) => Sheet,
    }
}

/// Draws the first page; answers how many there are.
fn drawn_page<H: PagedHandle + ?Sized>(handle: &H) -> Result<u32, Broken> {
    let size = handle.page_size(0).map_err(|error| error.to_string())?;
    let request = PageRenderRequest { page: 0, scale: SCALE };
    let bitmap = handle.render(&request, &CancelToken::default()).map_err(|error| error.to_string())?;
    // Rounded up, so nothing at the right and lower edge is lost
    has_size((bitmap.width, bitmap.height), bitmap.rgba.len(), (size.w, size.h))?;
    Ok(handle.page_count())
}

fn drawn_slide(handle: &dyn SlidesHandle) -> Result<u32, Broken> {
    let size = handle.slide_size();
    let request = SlideRenderRequest { slide: 0, scale: SCALE, step: None };
    let bitmap = handle.render(&request, &CancelToken::default()).map_err(|error| error.to_string())?;
    // All slides have one size
    has_size((bitmap.width, bitmap.height), bitmap.rgba.len(), (size.w, size.h))?;
    Ok(handle.slide_count())
}

/// Whether a bitmap has the size of a page of `page` points at the scale of the suite.
fn has_size((width, height): (u32, u32), bytes: usize, page: (f64, f64)) -> Result<(), Broken> {
    let wanted = ((page.0 * SCALE).ceil(), (page.1 * SCALE).ceil());
    ensure((f64::from(width), f64::from(height)) == wanted, || format!("{width} × {height}, not {wanted:?}"))?;
    // Four bytes for each pixel
    let pixels = u64::from(width) * u64::from(height);
    ensure(bytes as u64 == pixels * 4, || format!("{bytes} bytes for {pixels} pixels"))
}

fn slides_text(handle: &dyn SlidesHandle) -> String {
    let runs = |slide| handle.text_runs(slide).into_iter().map(|run: TextRun| run.text).collect::<Vec<_>>().join(" ");
    (0..handle.slide_count()).map(runs).collect::<Vec<_>>().join("\n")
}

fn sheets_text(handle: &dyn SheetHandle) -> Result<String, Broken> {
    let mut parts = Vec::new();
    // The indices of the sheets, as the app asks for them
    for (sheet, _) in (0_u32..).zip(handle.sheets()) {
        let used = handle.geometry(sheet).map_err(|error| error.to_string())?;
        // An empty sheet has no last row
        let (Some(last_row), Some(last_col)) =
            (used.used_rows.min(SHEET_PART.0).checked_sub(1), used.used_cols.min(SHEET_PART.1).checked_sub(1))
        else {
            continue;
        };
        let range = CellRange { first_row: 0, first_col: 0, last_row, last_col };
        let cells = handle.window(sheet, range).map_err(|error| error.to_string())?;
        parts.extend(cells.into_iter().map(|cell| cell.text));
    }
    Ok(parts.join(" "))
}

/// Sheets are drawn by the app: the engine gives styles instead of pixels.
fn styled_sheets(handle: &dyn SheetHandle) -> Result<u32, Broken> {
    ensure(!handle.styles().is_empty(), || "no styles".to_owned())?;
    u32::try_from(handle.sheets().len()).map_err(|error| error.to_string())
}

/// A request given up before it starts is not worked on.
fn cancelled(engine: &dyn DocumentEngine, file: &ContractFile, bytes: &[u8]) -> Result<(), Broken> {
    let cancel = CancelToken::default();
    cancel.cancel();
    // No password either: cancelling comes before everything else
    let class = class_of(engine.open(request(file.name, bytes, None), &cancel));
    ensure(class == "CancelledError", || class.to_owned())
}

/// Cut off at several places, a file opens or fails with an error that says what is wrong with it.
fn truncated(engine: &dyn DocumentEngine, file: &ContractFile, bytes: &[u8]) -> Result<(), Broken> {
    for cut in [0, 1, 30, bytes.len() / 2, bytes.len().saturating_sub(10)] {
        // A short file gives the same part twice
        let part = bytes.get(..cut).unwrap_or(bytes);
        // These four are about the document; anything else is a fault of the engine
        let class = class_of(open(engine, file.name, part, None));
        let typed = ["opened", "CorruptDocumentError", "UnsupportedFormatError", "NeedsPasswordError", "LimitError"];
        ensure(typed.contains(&class), || format!("cut at {cut}: {class}"))?;
    }
    Ok(())
}

fn asks_for_password(engine: &dyn DocumentEngine, file: &ContractFile, bytes: &[u8]) -> Result<(), Broken> {
    let class = class_of(open(engine, file.name, bytes, None));
    ensure(class == "NeedsPasswordError", || format!("without a password: {class}"))?;
    // The right one with a letter too many
    let wrong = format!("{}x", file.password.unwrap_or_default());
    let class = class_of(open(engine, file.name, bytes, Some(&wrong)));
    ensure(class == "WrongPasswordError", || format!("with a wrong password: {class}"))
}
