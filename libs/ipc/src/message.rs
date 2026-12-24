//! What the two sides say: requests to the engine and answers. A body is `[u32 length][JSON]`, then each binary part as
//! `[u64 length][bytes]`: pixels, files and fonts never pass through JSON.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{
    AreaRenderRequest, CellInfo, CellRange, CellView, CivilDateTime, DocumentInfo, DrawItem, EngineCapabilities,
    EngineDetection, EngineError, FindHit, FindOptions, FontFile, FontStyle, Hit, KindCapabilities, LinkRegion,
    MediaItem, OpenLimits, OutlineItem, PageRect, PageRenderRequest, PdfView, PointPt, Pos, RectPt, Secret,
    SheetGeometry, SheetObjects, SheetPicture, SheetSummary, ShowStartOptions, ShowStep, SizePt, SlideInfo,
    SlideRenderRequest, StyleRecord, TextRun, Warning, WordView,
};

/// Bytes that travel beside the JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blob(#[serde(skip)] pub Arc<[u8]>);

/// A password on its way; overwritten when dropped, and never printed.
#[derive(Serialize, Deserialize)]
pub struct WirePassword(String);

impl From<&Secret> for WirePassword {
    fn from(secret: &Secret) -> Self {
        Self(secret.expose().to_owned())
    }
}

impl From<WirePassword> for Secret {
    fn from(password: WirePassword) -> Self {
        // The text wipes itself at the end of this function
        Self::new(&password.0)
    }
}

impl Drop for WirePassword {
    fn drop(&mut self) {
        wipe(&mut std::mem::take(&mut self.0).into_bytes());
    }
}

/// A document to open: bytes and limits, never a path.
#[derive(Serialize, Deserialize)]
pub struct OpenRequest {
    pub name: String,
    pub bytes: Blob,
    pub password: Option<WirePassword>,
    pub limits: OpenLimits,
    #[serde(with = "CivilDateTimeWire")]
    pub today: CivilDateTime,
}

#[derive(Serialize, Deserialize)]
pub struct WireFont {
    pub id: String,
    pub family: String,
    pub style: FontStyle,
    pub bytes: Blob,
}

impl From<&FontFile> for WireFont {
    fn from(font: &FontFile) -> Self {
        // The bytes are shared, not copied
        Self { id: font.id.clone(), family: font.family.clone(), style: font.style, bytes: Blob(font.bytes.clone()) }
    }
}

impl From<WireFont> for FontFile {
    fn from(font: WireFont) -> Self {
        Self { id: font.id, family: font.family, style: font.style, bytes: font.bytes.0 }
    }
}

/// App to engine.
#[derive(Serialize, Deserialize)]
pub enum Request {
    /// The first request: the versions must agree.
    Hello {
        version: u32,
    },
    RegisterFonts {
        fonts: Vec<WireFont>,
    },
    Detect {
        head: Blob,
        name: String,
    },
    Open(Box<OpenRequest>),
    /// The document is not needed any more.
    Close {
        doc: u32,
    },
    ReleaseMemory,
    Stats,
    Call {
        doc: u32,
        call: Call,
    },
}

/// A call to an open document, one per handle method of the engine contract.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Call {
    Warnings,
    MissingFonts,
    /// Paged documents. `Pages` = the sizes of all of them at once.
    Pages,
    PageSize {
        page: u32,
    },
    Render(PageRenderRequest),
    RenderArea(AreaRenderRequest),
    HitTest {
        page: u32,
        point: PointPt,
    },
    SelectionRects {
        from: Pos,
        to: Pos,
    },
    TextRuns {
        page: u32,
    },
    Text {
        range: Option<(Pos, Pos)>,
    },
    Find {
        query: String,
        options: FindOptions,
    },
    Outline,
    Links {
        page: u32,
    },
    SetWordView(WordView),
    SetPaper(PdfView),
    /// Slides.
    SlideInfo {
        slide: u32,
    },
    RenderSlide(SlideRenderRequest),
    Media {
        slide: u32,
    },
    ShowStart(ShowStartOptions),
    ShowCurrent,
    ShowNext,
    ShowPrevious,
    ShowGoto {
        slide: u32,
    },
    ShowFrame {
        time_ms: f64,
        scale: f64,
    },
    CustomShows,
    /// Sheets.
    Styles,
    Geometry {
        sheet: u32,
    },
    Window {
        sheet: u32,
        range: CellRange,
    },
    Objects {
        sheet: u32,
    },
    CellInfo {
        sheet: u32,
        row: u32,
        col: u32,
    },
    Recalc {
        sheet: Option<u32>,
    },
    SheetPicture {
        sheet: u32,
        picture: SheetPicture,
        scale: f64,
    },
}

impl Call {
    /// The name of a call that runs under a deadline, for its `Timeout`. `$SRC` has one on these and on open.
    #[must_use]
    pub fn timed_operation(&self) -> Option<&'static str> {
        match self {
            // Every other call has no deadline of its own; the app still ends an engine that never answers
            Self::Find { .. } => Some("find"),
            Self::Recalc { .. } => Some("recalc"),
            _ => None,
        }
    }
}

/// What an open document tells once, so the app does not ask again for every frame.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Opened {
    pub doc: u32,
    pub info: DocumentInfo,
    pub shape: Shape,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// A page whose size cannot be told is `None`; asking for it gives the error.
    Paged {
        pages: Vec<Option<SizePt>>,
    },
    Slides {
        count: u32,
        size: SizePt,
    },
    Sheet {
        sheets: Vec<SheetSummary>,
    },
}

/// What the engine holds now, for the resource harness and the soak run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineStats {
    pub documents: u32,
    /// Bytes of decoded pictures.
    pub picture_bytes: u64,
    /// Bytes of inflated media of open decks.
    pub media_bytes: u64,
}

/// Engine to app.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub enum Answer {
    Hello {
        version: u32,
        api_version: u32,
        capabilities: Box<WireCapabilities>,
    },
    Done,
    Detection(Option<EngineDetection>),
    Opened(Box<Opened>),
    Stats(EngineStats),
    Bitmap {
        width: u32,
        height: u32,
        rgba: Blob,
    },
    Pages(Vec<Option<SizePt>>),
    Size(SizePt),
    Hit(Option<Hit>),
    Rects(Vec<WireRect>),
    Runs(Vec<TextRun>),
    Text(String),
    Hits(Vec<FindHit>),
    Outline(Vec<OutlineItem>),
    Links(Vec<LinkRegion>),
    Warnings(Vec<Warning>),
    Names(Vec<String>),
    SlideInfo(Box<SlideInfo>),
    Media(Vec<MediaItem>),
    Step(Option<ShowStep>),
    Styles(Vec<StyleRecord>),
    /// Column widths and row heights are two arrays of `f32`, little endian; the geometry holds none.
    Geometry {
        geometry: Box<SheetGeometry>,
        col_widths: Blob,
        row_heights: Blob,
    },
    Cells(Vec<CellView>),
    Objects(Box<SheetObjects>),
    CellInfo(CellInfo),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct WireCapabilities(#[serde(with = "EngineCapabilitiesWire")] pub EngineCapabilities);

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct WireRect {
    pub page: u32,
    pub rect: RectPt,
}

impl From<PageRect> for WireRect {
    fn from(rect: PageRect) -> Self {
        Self { page: rect.page, rect: rect.rect }
    }
}

impl From<WireRect> for PageRect {
    fn from(rect: WireRect) -> Self {
        Self { page: rect.page, rect: rect.rect }
    }
}

fn floats_to_blob(values: &[f32]) -> Blob {
    Blob(values.iter().flat_map(|value| value.to_le_bytes()).collect())
}

fn blob_to_floats(blob: &Blob) -> Vec<f32> {
    // Four bytes each; a rest that is no whole number is dropped
    blob.0.as_chunks().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
}

impl Answer {
    /// The geometry with its two long arrays as bytes.
    #[must_use]
    pub fn geometry(mut geometry: SheetGeometry) -> Self {
        let col_widths = floats_to_blob(&std::mem::take(&mut geometry.col_widths_css));
        let row_heights = floats_to_blob(&std::mem::take(&mut geometry.row_heights_css));
        Self::Geometry { geometry: Box::new(geometry), col_widths, row_heights }
    }

    /// The geometry put together again; `None` for another answer.
    #[must_use]
    pub fn into_geometry(self) -> Option<SheetGeometry> {
        // The reverse of `geometry`
        let Self::Geometry { mut geometry, col_widths, row_heights } = self else { return None };
        geometry.col_widths_css = blob_to_floats(&col_widths);
        geometry.row_heights_css = blob_to_floats(&row_heights);
        Some(*geometry)
    }
}

/// The binary parts of a message, always in the same order.
pub trait Payload {
    fn blobs(&mut self) -> Vec<&mut Arc<[u8]>>;
}

impl Payload for Request {
    fn blobs(&mut self) -> Vec<&mut Arc<[u8]>> {
        match self {
            // The only requests with bytes
            Self::RegisterFonts { fonts } => fonts.iter_mut().map(|font| &mut font.bytes.0).collect(),
            Self::Detect { head, .. } => vec![&mut head.0],
            Self::Open(open) => vec![&mut open.bytes.0],
            _ => Vec::new(),
        }
    }
}

impl Payload for Answer {
    fn blobs(&mut self) -> Vec<&mut Arc<[u8]>> {
        match self {
            // Pixels, media, numbers and the pictures of a sheet
            Self::Bitmap { rgba, .. } => vec![&mut rgba.0],
            Self::Media(items) => items.iter_mut().map(|item| &mut item.bytes).collect(),
            Self::Geometry { col_widths, row_heights, .. } => vec![&mut col_widths.0, &mut row_heights.0],
            Self::Objects(objects) => {
                let images = objects.images.iter_mut().map(|image| &mut image.bytes);
                // Charts can hold pictures too
                let drawn = objects.charts.iter_mut().flat_map(|chart| &mut chart.drawing.items);
                let pictures = drawn.filter_map(|item| match item {
                    DrawItem::Image { bytes, .. } => Some(bytes),
                    _ => None,
                });
                images.chain(pictures).collect()
            }
            _ => Vec::new(),
        }
    }
}

impl<T: Payload> Payload for Result<T, WireError> {
    fn blobs(&mut self) -> Vec<&mut Arc<[u8]>> {
        self.as_mut().map(T::blobs).unwrap_or_default()
    }
}

/// `EngineError` as it crosses: every error is typed, so nothing but its own fields travels.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct WireError(#[serde(with = "EngineErrorWire")] pub EngineError);

/// Room for the JSON of a request: a password in it is then never left behind in a buffer that was outgrown.
const JSON_ROOM: usize = 64 * 1024;

/// A message ready to be written.
pub struct Encoded {
    json: Vec<u8>,
    lengths: Vec<[u8; 8]>,
    json_length: [u8; 4],
    blobs: Vec<Arc<[u8]>>,
}

impl Encoded {
    /// The body in parts, for `write_frame`.
    #[must_use]
    pub fn parts(&self) -> Vec<&[u8]> {
        // JSON first, then each binary part behind its length
        let mut parts: Vec<&[u8]> = vec![&self.json_length, &self.json];
        for (length, blob) in self.lengths.iter().zip(&self.blobs) {
            parts.extend([length.as_slice(), blob]);
        }
        parts
    }
}

impl Drop for Encoded {
    fn drop(&mut self) {
        // An open request holds the password
        wipe(&mut self.json);
    }
}

/// Overwrites bytes that held a password; `black_box` keeps the compiler from leaving the write out.
fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(bytes);
}

/// Turns a message into a body; its binary parts are moved out of it, not copied.
pub fn encode<T: Payload + Serialize>(mut message: T) -> Result<Encoded, EngineError> {
    let blobs: Vec<Arc<[u8]>> = message.blobs().into_iter().map(std::mem::take).collect();
    // Serialised after its bytes were taken out
    let mut json = Vec::with_capacity(JSON_ROOM);
    let failed = || EngineError::Engine { message: "a message could not be written".into() };
    serde_json::to_writer(&mut json, &message).map_err(|_| failed())?;
    // Lengths first, so the reader never searches for an end
    let json_length = u32::try_from(json.len()).map_err(|_| failed())?.to_le_bytes();
    let lengths = blobs.iter().map(|blob| (blob.len() as u64).to_le_bytes()).collect();
    Ok(Encoded { json, lengths, json_length, blobs })
}

/// Splits `length` bytes off the front; `None` when there are fewer.
fn split<'a>(rest: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (part, tail) = rest.split_at_checked(length)?;
    *rest = tail;
    Some(part)
}

fn decode<T: Payload + for<'de> Deserialize<'de>>(body: &[u8]) -> Option<T> {
    let mut rest = body;
    let length = u32::from_le_bytes(split(&mut rest, 4)?.try_into().ok()?);
    // The serde error is dropped: it can quote a value
    let mut message: T = serde_json::from_slice(split(&mut rest, length as usize)?).ok()?;
    for blob in message.blobs() {
        let length = u64::from_le_bytes(split(&mut rest, 8)?.try_into().ok()?);
        *blob = split(&mut rest, usize::try_from(length).ok()?)?.into();
    }
    // Bytes left over mean the two sides disagree about the message
    rest.is_empty().then_some(message)
}

/// Reads a request and wipes its body, which may hold a password.
#[must_use]
pub fn decode_request(mut body: Vec<u8>) -> Option<Request> {
    let request = decode(&body);
    // Only the JSON can hold it, and it stands in front
    let json_end = body.len().min(JSON_ROOM);
    wipe(&mut body[..json_end]);
    request
}

/// Reads an answer; one that cannot be read is an engine error.
pub fn decode_answer(body: &[u8]) -> Result<Answer, EngineError> {
    let unreadable = || EngineError::Engine { message: "the engine sent an answer that cannot be read".into() };
    decode::<Result<Answer, WireError>>(body).ok_or_else(unreadable)?.map_err(|error| error.0)
}

// The contract types without serde, field for field: a change of one fails to compile here.

#[derive(Serialize, Deserialize)]
#[serde(remote = "CivilDateTime")]
struct CivilDateTimeWire {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "KindCapabilities")]
struct KindCapabilitiesWire {
    formats: Vec<String>,
    password: bool,
    legacy: Vec<String>,
    recalc: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "EngineCapabilities")]
struct EngineCapabilitiesWire {
    #[serde(with = "KindCapabilitiesWire")]
    word: KindCapabilities,
    #[serde(with = "KindCapabilitiesWire")]
    sheet: KindCapabilities,
    #[serde(with = "KindCapabilitiesWire")]
    slides: KindCapabilities,
    #[serde(with = "KindCapabilitiesWire")]
    pdf: KindCapabilities,
    #[serde(with = "KindCapabilitiesWire")]
    vector: KindCapabilities,
    #[serde(with = "KindCapabilitiesWire")]
    design: KindCapabilities,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "EngineError")]
enum EngineErrorWire {
    UnsupportedFormat { format: String, legacy: bool },
    NeedsPassword,
    WrongPassword,
    CorruptDocument { reason: String },
    Limit { limit: String, value: Option<u64>, max: Option<u64> },
    Timeout { operation: String },
    OutOfMemory,
    Engine { message: String },
    EngineUnavailable { engine: String },
    UnsupportedOnPlatform { feature: String },
    NotFound { what: String },
    Permission,
    Validation { field: String },
    Storage { message: String },
    Cancelled,
}
