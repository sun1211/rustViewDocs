//! L0: the engine contract and the models every layer shares. A port of `$SRC` `packages/core`
//! (`interfaces/document-engine.ts`, `domain/`, `errors/`). Serialised names are `$SRC`'s, so oracle files and
//! IPC frames read the same.

mod control;
mod draw;
mod engine;
mod error;
mod ids;
mod models;
mod picture;
mod search;
mod shared;
mod sheet;
mod slides;
mod units;
mod view;

pub use control::{CancelToken, CivilDateTime, Deadline, Secret};
pub use draw::{DrawCrop, DrawFont, DrawItem, DrawXform, Drawing, TextAnchor};
pub use engine::{
    DesignHandle, DocumentEngine, ENGINE_API_VERSION, EngineCapabilities, EngineDocument, EngineOpenRequest,
    HandleBase, KindCapabilities, PageRect, PagedHandle, PdfHandle, SheetHandle, SlideShow, SlidesHandle, VectorHandle,
    WordHandle,
};
pub use error::{EngineError, ErrorDescription, ErrorParam};
pub use ids::{DocId, Origin};
pub use models::{
    AppTheme, Bitmap, DocumentInfo, DocumentKind, EngineDetection, FindHit, FindOptions, FontFile, FontStyle, Hit,
    LinkRegion, LinkTarget, OpenLimits, OutlineItem, OutlineKind, OutlineTarget, PageLayoutMode, PaperTheme, Pos,
    RecentFile, ShowAction, TextRun, TextTurn, ViewSettings, Warning, WarningCode,
};
pub use picture::{Picture, PictureItem, PictureList};
pub use search::{
    ChunkLocation, ChunkPart, DocumentCoverage, IndexState, PageRange, SearchFilters, SearchHit, SearchIndexInfo,
    SearchLimits, SearchRequest, SearchResponse, SearchScope, SearchSignal, Snippet, TextRange, ViewerFindOptions,
};
pub use shared::{
    DocumentClosed, DocumentOpened, DocumentRevised, EngineRestarted, EngineStatus, MemoryLevel, MemoryRelease,
    OpenDocument, OpenDocuments, RecentFiles, SettingsChanged, SharedHandle,
};
pub use sheet::{
    BorderEdge, Borders, CellAlign, CellFont, CellInfo, CellRange, CellView, CfBar, CfIcon, CfLook, Freeze,
    OutlineLine, SheetChart, SheetComment, SheetGeometry, SheetImage, SheetLink, SheetObjects, SheetOutline,
    SheetPicture, SheetSummary, SheetTable, SheetVisibility, Sparkline, SparklineKind, StyleRecord,
};
pub use slides::{
    MediaItem, MediaKind, ShowStartOptions, ShowStep, SlideComment, SlideInfo, SlideRenderRequest, TransitionInfo,
};
pub use units::{CSS_PER_INCH, PT_PER_INCH, PointCss, PointPt, PointPx, RectCss, RectPt, RectPx, SizePt, SizePx};
pub use view::{AreaRenderRequest, PageRenderRequest, PdfView, WordMode, WordView};
