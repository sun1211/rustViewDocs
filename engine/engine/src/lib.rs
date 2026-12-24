//! L1: RustEngine, the only implementation of DocumentEngine.
// Documents are hostile input (ARCHITECTURE §12): no unsafe, and nothing that can panic on a bad value
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};

use vd_contracts::{
    CancelToken, DocumentEngine, DocumentKind, ENGINE_API_VERSION, EngineCapabilities, EngineDetection, EngineDocument,
    EngineError, EngineOpenRequest, FontFile, KindCapabilities,
};
use vd_engine_base::crypto::ooxml::decrypt_ooxml;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_base::package::cfb::CompoundFile;
use vd_engine_base::package::opc::{Media, OpcPackage};
use vd_engine_base::scene::{DEFAULT_PICTURE_BYTES, ImageCache};
use vd_engine_design::{DesignDeps, open_design};
use vd_engine_office::formats::doc::read_doc;
use vd_engine_office::formats::html::read_html;
use vd_engine_office::formats::markdown::read_markdown;
use vd_engine_office::formats::odt::read_odt;
use vd_engine_office::formats::rtf::read_rtf;
use vd_engine_office::formats::text::read_text;
use vd_engine_office::sheet::open::{SheetOpen, open_sheet};
use vd_engine_office::slides::handle::{SlidesDeps, open_slides};
use vd_engine_office::word::docx::read_docx;
use vd_engine_office::word::handle::WordDeps;
use vd_engine_office::word::open_model;
use vd_engine_pdf::{PdfDeps, open_pdf_with};
use vd_engine_vector::{VectorDeps, open_vector};
use vd_formats::{Container, Detection, detect_kind};

/// The formats that have a reader. A format is listed, detected and opened only once it is here.
fn finished_formats() -> EngineCapabilities {
    // A kind lists the formats that have a reader
    let word = KindCapabilities {
        formats: ["docx", "doc", "rtf", "odt", "html", "md", "txt"].map(str::to_owned).to_vec(),
        password: true,
        legacy: vec!["doc".to_owned()],
        ..KindCapabilities::default()
    };
    let slides = KindCapabilities { formats: vec!["pptx".to_owned()], password: true, ..KindCapabilities::default() };
    let pdf = KindCapabilities { formats: vec!["pdf".to_owned()], password: true, ..KindCapabilities::default() };
    let formats = ["vectorcraft", "drawcraft"].map(str::to_owned).to_vec();
    let vector = KindCapabilities { formats, ..KindCapabilities::default() };
    // `FigCraft` and Figma files share one reader crate
    let design =
        KindCapabilities { formats: vec!["figcraft".to_owned(), "fig".to_owned()], ..KindCapabilities::default() };
    // Old .xls files can ask for a password
    let sheet = KindCapabilities {
        formats: ["xlsx", "xlsb", "xls", "ods", "csv", "tsv"].map(str::to_owned).to_vec(),
        password: true,
        legacy: vec!["xls".to_owned()],
        recalc: true,
    };
    // Only .doc and .xls can ask for a password among the old formats
    EngineCapabilities { word, slides, sheet, pdf, vector, design }
}

/// Everything registered, and the database built from it.
#[derive(Default)]
struct Fonts {
    files: Vec<FontFile>,
    db: Arc<FontDb>,
}

/// The document engine. Documents share its fonts and its decoded-picture budget.
pub struct RustEngine {
    capabilities: EngineCapabilities,
    fonts: RwLock<Fonts>,
    pictures: Arc<Mutex<PictureCache>>,
    /// The inflated pictures the packages of open documents keep until released.
    media: Mutex<Vec<Weak<Media>>>,
}

impl Default for RustEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RustEngine {
    #[must_use]
    // Only finished readers are advertised, so the app never offers a file that would fail to open
    pub fn new() -> Self {
        Self {
            // One picture budget for every document, so memory stays bounded however many are open
            capabilities: finished_formats(),
            fonts: RwLock::default(),
            pictures: Arc::new(Mutex::new(PictureCache::new(DEFAULT_PICTURE_BYTES))),
            media: Mutex::default(),
        }
    }

    /// Bytes of inflated media the open documents hold now: a probe for tests and the soak run.
    #[must_use]
    pub fn media_bytes(&self) -> u64 {
        // The sum over the packages of the documents still open
        let media = self.media.lock().unwrap_or_else(PoisonError::into_inner);
        media.iter().filter_map(Weak::upgrade).map(|media| media.bytes()).fold(0, u64::saturating_add)
    }

    /// Remembers the kept pictures of a document that is open now.
    fn track(&self, opened: Weak<Media>) {
        let mut media = self.media.lock().unwrap_or_else(PoisonError::into_inner);
        // Closed documents are forgotten as new ones arrive
        media.retain(|media| media.strong_count() > 0);
        media.push(opened);
    }

    /// Bytes of decoded pictures the engine holds now: a probe for tests and the soak run.
    #[must_use]
    pub fn picture_bytes(&self) -> u64 {
        self.pictures.lock().unwrap_or_else(PoisonError::into_inner).bytes()
    }

    /// The format id of a detection whose reader exists.
    fn supported(&self, detection: &Detection) -> Option<(DocumentKind, &'static str)> {
        // A file the router cannot name has no reader
        let (kind, format) = (detection.kind?, detection.format?);
        let c = &self.capabilities;
        let listed = match kind {
            DocumentKind::Word => &c.word,
            DocumentKind::Sheet => &c.sheet,
            DocumentKind::Slides => &c.slides,
            DocumentKind::Pdf => &c.pdf,
            DocumentKind::Vector => &c.vector,
            DocumentKind::Design => &c.design,
        };
        // Listed means a reader arm exists in `open`
        listed.formats.iter().any(|f| f == format).then_some((kind, format))
    }
}

/// What to call a file no reader takes. Old binary containers are flagged: converting them would help.
fn unsupported(detection: &Detection) -> EngineError {
    let legacy = detection.container == Container::Ole && !detection.encrypted;
    // Without a format id the container is the best name there is
    let fallback = match detection.container {
        Container::Zip => "zip",
        Container::Ole => "ole",
        _ => "unknown",
    };
    // A recognised format is named, so the message can say which
    EngineError::UnsupportedFormat { format: detection.format.unwrap_or(fallback).to_owned(), legacy }
}

impl DocumentEngine for RustEngine {
    fn api_version(&self) -> u32 {
        ENGINE_API_VERSION
    }

    fn capabilities(&self) -> &EngineCapabilities {
        &self.capabilities
    }

    fn detect(&self, head: &[u8], name: &str) -> Option<EngineDetection> {
        let detection = detect_kind(head, name);
        let (kind, format) = self.supported(&detection)?;
        Some(EngineDetection { kind, format: format.to_owned(), encrypted: detection.encrypted })
    }

    fn open(&self, request: EngineOpenRequest, cancel: &CancelToken) -> Result<EngineDocument, EngineError> {
        // Nothing is parsed for a request already given up
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        // The size is checked before any byte is read
        let size = u64::try_from(request.bytes.len()).unwrap_or(u64::MAX);
        let max = request.limits.max_file_bytes;
        if size > max {
            return Err(EngineError::Limit { limit: "maxFileBytes".into(), value: Some(size), max: Some(max) });
        }
        // The content decides the reader; the name is only a hint
        let mut detection = detect_kind(&request.bytes, &request.name);
        let mut bytes = request.bytes.to_vec();
        // An encrypted OOXML file is an OLE wrapper around the ZIP: decrypt, then route what is inside
        let encrypted = detection.container == Container::Ole && detection.encrypted;
        if encrypted {
            let cf = CompoundFile::parse(bytes, request.limits.max_part_bytes)?;
            bytes = decrypt_ooxml(&cf, request.password.as_ref().map(|p| p.expose()), request.limits.max_total_bytes)?;
            detection = detect_kind(&bytes, &request.name);
            // One layer only: a wrapper inside a wrapper is damage
            if detection.container == Container::Ole && detection.encrypted {
                return Err(EngineError::CorruptDocument { reason: "nested encryption".into() });
            }
        }
        if let Some((DocumentKind::Slides, _)) = self.supported(&detection) {
            let deps = SlidesDeps {
                fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
                images: ImageCache::new(self.pictures.clone(), true),
                max_media_bytes: request.limits.max_media_bytes,
                max_search_results: request.limits.max_search_results,
                encrypted,
            };
            let (handle, media) = open_slides(OpcPackage::open(bytes, request.limits)?, deps)?;
            self.track(media);
            return Ok(EngineDocument::Slides(handle));
        }
        if let Some((DocumentKind::Pdf, _)) = self.supported(&detection) {
            // A PDF carries its own encryption: the password goes to the reader, which keeps nothing of it
            let password = request.password.as_ref().map(|p| p.expose());
            let deps = PdfDeps {
                // The engine's fonts and picture budget, as the other paged readers get them
                fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
                pictures: self.pictures.clone(),
                reduced_jpeg: true,
            };
            return Ok(EngineDocument::Pdf(open_pdf_with(bytes.into(), password, &request.limits, deps)?));
        }
        if let Some((DocumentKind::Vector, _)) = self.supported(&detection) {
            let deps = VectorDeps {
                fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
                pictures: self.pictures.clone(),
            };
            return Ok(EngineDocument::Vector(open_vector(&bytes, &request.limits, deps)?));
        }
        if let Some((DocumentKind::Design, _)) = self.supported(&detection) {
            let deps = DesignDeps {
                fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
                pictures: self.pictures.clone(),
            };
            return Ok(EngineDocument::Design(open_design(bytes, &request.limits, deps, cancel)?));
        }
        // Workbooks have their own readers and handle
        if let Some((DocumentKind::Sheet, format)) = self.supported(&detection) {
            let password = request.password.as_ref().map(|p| p.expose());
            let open = SheetOpen {
                limits: request.limits,
                password,
                encrypted,
                now: request.today,
                // Charts and pictures are drawn here, the cells by the app
                fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
                pictures: self.pictures.clone(),
            };
            let (handle, media) = open_sheet(format, bytes, open)?;
            media.into_iter().for_each(|media| self.track(media));
            return Ok(EngineDocument::Sheet(handle));
        }
        // Everything that is left is read as Word text, or refused
        let model = match self.supported(&detection) {
            Some((DocumentKind::Word, "docx")) => {
                let package = OpcPackage::open(bytes, request.limits)?;
                let media = Arc::downgrade(package.media());
                let model = read_docx(package, &request.limits)?;
                // Drawings of an open document read their pictures later
                self.track(media);
                model
            }
            Some((DocumentKind::Word, "odt")) => read_odt(&mut OpcPackage::open(bytes, request.limits)?)?,
            Some((DocumentKind::Word, "doc")) => {
                let cf = CompoundFile::parse(bytes, request.limits.max_part_bytes)?;
                read_doc(&cf, request.password.as_ref().map(|p| p.expose()))?
            }
            Some((DocumentKind::Word, "rtf")) => read_rtf(&bytes),
            Some((DocumentKind::Word, "html")) => read_html(&bytes),
            Some((DocumentKind::Word, "md")) => read_markdown(&bytes),
            Some((DocumentKind::Word, "txt")) => read_text(&bytes),
            _ => {
                // A damaged old binary file is reported as damage, not as a format without a reader
                if detection.container == Container::Ole {
                    CompoundFile::parse(bytes, request.limits.max_part_bytes)?;
                }
                return Err(unsupported(&detection));
            }
        };
        let deps = WordDeps {
            fonts: self.fonts.read().unwrap_or_else(PoisonError::into_inner).db.clone(),
            images: ImageCache::new(self.pictures.clone(), true),
            max_pages: request.limits.max_pages,
            encrypted,
        };
        Ok(EngineDocument::Word(open_model(model, deps)))
    }

    /// Documents opened from now on see the added faces; ones already open keep the set they were laid out with.
    fn register_fonts(&self, fonts: &[FontFile]) -> Result<(), EngineError> {
        let mut held = self.fonts.write().unwrap_or_else(PoisonError::into_inner);
        // One database over everything, not a layer on the old one: a layer answers only for its own family names, so
        // substitutes (Calibri by Carlito) would be lost
        let mut db = FontDb::new();
        db.add(&held.files);
        for font in fonts {
            // Kept once for each id, and only when it can be read: every later call reads the kept ones again
            if db.add(std::slice::from_ref(font)) == 1 {
                held.files.push(font.clone());
            }
        }
        held.db = Arc::new(db);
        Ok(())
    }

    fn release_memory(&self) {
        self.pictures.lock().unwrap_or_else(PoisonError::into_inner).clear();
        // The media bytes open documents kept go too; they are read again when needed
        let mut media = self.media.lock().unwrap_or_else(PoisonError::into_inner);
        media.retain(|media| media.strong_count() > 0);
        media.iter().filter_map(Weak::upgrade).for_each(|media| media.release());
    }
}
