//! What happens off the UI thread: looking at a file, reading it, opening it in the engine, asking the handle again.

use std::path::Path;
use std::sync::{Arc, Mutex};

use vd_contracts::{
    DocumentInfo, DocumentKind, EngineCapabilities, EngineDocument, EngineError, EngineOpenRequest, OpenLimits,
    PdfView, Secret, SharedHandle, SheetSummary, SizePt, ViewSettings, Warning, WarningCode, WordMode, WordView,
};
use vd_formats::{detect_kind, format_for_extension};
use vd_kernel::JobEnv;
use vd_paged_view::handles::page_count_of;
use vd_platform::{LogLevel, OpenedFile, WatchHandle};
use vd_redact::redact_file_name;

use crate::FileChanges;

/// Writes down why a file did not open: the ending of its name and the kind of the error, nothing else.
fn log_failure<T>(env: &JobEnv<'_>, name: &str, result: Result<T, EngineError>) -> Result<T, EngineError> {
    // A name can say much about a person, so it is cut to its ending
    if let Err(error) = &result {
        let line = format!("open failed: {} {}", redact_file_name(name), error.kind());
        env.platform.log.write(LogLevel::Warn, &line);
    }
    result
}

/// Name and size of the file. One over the hard limit is refused here, so it is never read into memory.
pub(crate) fn look(env: &JobEnv<'_>, path: &str, limits: &OpenLimits) -> Result<OpenedFile, (EngineError, bool)> {
    let file = env.platform.files.describe(Path::new(path));
    // A file that is not there cannot be tried again
    let file = log_failure(env, path, file).map_err(|error| (error, false))?;
    // The size of the listing is enough to refuse it
    let max = limits.max_file_bytes;
    let checked = if file.size > max {
        Err(EngineError::Limit { limit: "maxFileBytes".into(), value: Some(file.size), max: Some(max) })
    } else {
        Ok(())
    };
    log_failure(env, path, checked).map(|()| file).map_err(|error| (error, true))
}

/// The bytes of a file of a kind that the engine reads.
pub(crate) fn read(env: &JobEnv<'_>, file: &OpenedFile, limits: &OpenLimits) -> Result<Arc<[u8]>, EngineError> {
    // The size is checked again while reading: the file may have grown
    let bytes = env.platform.files.read(file, limits.max_file_bytes, env.cancel);
    let checked = bytes.and_then(|bytes| route(&bytes, &file.name, env.engine.capabilities()).map(|_| bytes.into()));
    log_failure(env, &file.name, checked)
}

/// The kind of a file by its content; the ending can lie. What the engine cannot read is refused before it is asked.
fn route(bytes: &[u8], name: &str, engine: &EngineCapabilities) -> Result<DocumentKind, EngineError> {
    // An engine that has not started has told nothing yet
    if *engine == EngineCapabilities::default() {
        return Err(EngineError::EngineUnavailable { engine: "engine".into() });
    }
    let unsupported = |format: String, legacy| Err(EngineError::UnsupportedFormat { format, legacy });
    let found = detect_kind(bytes, name);
    let by_name = format_for_extension(name);
    if found.encrypted {
        // The content is hidden, so the ending says the kind; a kind without passwords cannot be opened at all
        return match found.kind.or(by_name.map(|row| row.kind)) {
            Some(kind) if engine.of(kind).password => Ok(kind),
            _ => unsupported(format!("{}-encrypted", found.format.unwrap_or("unknown")), false),
        };
    }
    // Unknown content is refused with the ending as the only hint
    let (Some(kind), Some(format)) = (found.kind, found.format) else {
        return unsupported(by_name.map_or("unknown", |row| row.format).to_owned(), false);
    };
    // Known and not read, for example an old .ppt: say whether it is one of the old formats
    if engine.of(kind).formats.iter().all(|known| known != format) {
        let is_legacy = vd_formats::SUPPORTED_FORMATS.iter().any(|row| row.format == format && row.legacy);
        return unsupported(format.to_owned(), is_legacy);
    }
    Ok(kind)
}

/// What the engine is given to open.
pub(crate) struct ToOpen {
    pub file: OpenedFile,
    pub bytes: Arc<[u8]>,
    pub password: Option<Secret>,
    pub limits: OpenLimits,
    pub settings: ViewSettings,
    /// Told when the file changes.
    pub source: u64,
    pub changes: FileChanges,
}

/// A document that was just opened.
pub(crate) struct Opened {
    pub file: OpenedFile,
    pub handle: SharedHandle,
    pub info: DocumentInfo,
    pub missing_fonts: Vec<String>,
    /// The warnings the dialog lists.
    pub listed: Vec<Warning>,
    pub state: HandleState,
    pub view: Option<WordView>,
    pub opened_at: i64,
    /// The number a change of the file is reported with.
    pub source: u64,
    pub watch: Watch,
}

/// Watches while a copy of it lives. The lock only makes it shareable; nobody ever takes it.
#[derive(Clone)]
pub(crate) struct Watch(#[allow(dead_code)] Arc<Mutex<WatchHandle>>);

/// Opens the bytes, applies the saved view and reads what everyone may know.
pub(crate) fn open(env: &JobEnv<'_>, open: ToOpen) -> Result<Opened, EngineError> {
    let ToOpen { file, bytes, password, limits, settings, source, changes } = open;
    // The local time is for formulas like TODAY(): the engine has no clock
    let size = bytes.len();
    let today = env.platform.clock.local();
    let request = EngineOpenRequest { name: file.name.clone(), bytes, password, limits, today };
    let opened = env.engine.open(request, env.cancel).and_then(|mut document| {
        // Before the view is applied: laying out can find more, and that is late
        let listed = document.base().warnings();
        let view = apply_view(&mut document, &settings)?;
        Ok((listed, view, document))
    });
    // Asking for a password is a step of the way, not a failure
    let (listed, view, document) = match opened {
        Err(error @ (EngineError::NeedsPassword | EngineError::WrongPassword)) => return Err(error),
        other => log_failure(env, &file.name, other)?,
    };
    let state = HandleState::read(&document, &listed);
    let format = redact_file_name(&file.name);
    let line = format!("document opened: {:?} {format} {size} bytes", document.base().kind());
    env.platform.log.write(LogLevel::Info, &line);
    // From now on a change of the file is worth a notice
    let watch = env.platform.files.watch(&file, Box::new(move || changes.report(source)));
    Ok(Opened {
        file,
        info: document.base().info().clone(),
        missing_fonts: document.base().missing_fonts(),
        handle: SharedHandle::new(document),
        listed,
        state,
        view,
        opened_at: i64::try_from(env.platform.clock.now_ms()).unwrap_or(i64::MAX),
        source,
        watch: Watch(Arc::new(Mutex::new(watch))),
    })
}

/// Gives a new document the saved preferences. Slides and sheets have none.
fn apply_view(document: &mut EngineDocument, settings: &ViewSettings) -> Result<Option<WordView>, EngineError> {
    // Word opens as pages; the web view is chosen per document
    let view = WordView {
        mode: WordMode::Print,
        markup: settings.show_markup,
        field_codes: settings.show_field_codes,
        paper: settings.paper,
        web_width_pt: None,
    };
    // Kinds without markup and fields
    let paper = PdfView { paper: settings.paper };
    // Word gets the whole view, the other pages have a paper only
    match document {
        EngineDocument::Word(handle) => handle.set_view(view)?,
        EngineDocument::Pdf(handle) => handle.set_view(paper),
        EngineDocument::Vector(handle) => handle.set_view(paper),
        EngineDocument::Design(handle) => handle.set_view(paper),
        EngineDocument::Slides(_) | EngineDocument::Sheet(_) => return Ok(None),
    }
    Ok(Some(view))
}

/// The parts of a handle that can change while it is open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HandleState {
    pub count: u32,
    pub warnings: Vec<Warning>,
    pub late: Vec<Warning>,
    pub slide_size: Option<SizePt>,
    pub sheets: Vec<SheetSummary>,
}

impl HandleState {
    /// Asks the handle; `listed` is what the dialog after the open showed.
    pub(crate) fn read(document: &EngineDocument, listed: &[Warning]) -> Self {
        // The count first: a Word document lays out for it and may find a warning on the way
        let sheets = if let EngineDocument::Sheet(handle) = document { handle.sheets().to_vec() } else { Vec::new() };
        let count = page_count_of(document).unwrap_or_else(|| u32::try_from(sheets.len()).unwrap_or(u32::MAX));
        // A deck learns of its fonts and a PDF of its pictures as they are drawn, and that was never a notice
        let warnings = match document {
            EngineDocument::Word(_) | EngineDocument::Sheet(_) => document.base().warnings(),
            _ => listed.to_vec(),
        };
        let slide_size = if let EngineDocument::Slides(handle) = document { Some(handle.slide_size()) } else { None };
        Self { count, late: late(document, &warnings, listed), warnings, slide_size, sheets }
    }
}

/// The warnings that the dialog could not list.
fn late(document: &EngineDocument, now: &[Warning], listed: &[Warning]) -> Vec<Warning> {
    match document {
        // Any code the dialog did not have
        EngineDocument::Word(_) => {
            now.iter().filter(|w| listed.iter().all(|shown| shown.code != w.code)).copied().collect()
        }
        // Sheets are read when they are first shown: the ones skipped since the dialog
        EngineDocument::Sheet(_) => {
            let code = WarningCode::SheetSkipped;
            let skipped = |list: &[Warning]| list.iter().find(|w| w.code == code).map_or(0, |w| w.count);
            let count = skipped(now).saturating_sub(skipped(listed));
            if count > 0 { vec![Warning { code, count }] } else { Vec::new() }
        }
        _ => Vec::new(),
    }
}
