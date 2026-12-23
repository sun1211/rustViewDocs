//! One picture from the engine. Runs on a pool thread.

use vd_contracts::{
    AreaRenderRequest, Bitmap, CancelToken, EngineDocument, EngineError, OpenLimits, PageRenderRequest, PagedHandle,
    PictureItem, RectPt, SharedHandle, SizePt, SlideRenderRequest,
};
use vd_paged_view::coordinates::bitmap_size;
use vd_paged_view::handles::{page_count_of, page_size_of};

/// Everything a job needs to draw.
#[derive(Clone)]
pub(crate) struct Work {
    pub handle: SharedHandle,
    pub item: PictureItem,
    pub limits: OpenLimits,
}

fn invalid(field: &str) -> EngineError {
    EngineError::Validation { field: field.into() }
}

fn over(limit: &str, value: f64, max: f64) -> EngineError {
    EngineError::Limit { limit: limit.into(), value: Some(value as u64), max: Some(max as u64) }
}

impl Work {
    pub(crate) fn draw(self, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        // Requests of one document wait here for each other; one that scrolled away meanwhile is not begun
        let document = self.handle.lock();
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let size = self.check(&document)?;
        let PictureItem { index: page, scale, area, step, .. } = self.item;
        // Before anything is allocated
        self.check_pixels(size, area)?;
        // Slides have steps, the others have tiles
        let paged: &dyn PagedHandle = match &*document {
            EngineDocument::Slides(slides) => {
                return slides.render(&SlideRenderRequest { slide: page, scale, step }, cancel);
            }
            EngineDocument::Word(handle) => &**handle,
            EngineDocument::Pdf(handle) => &**handle,
            EngineDocument::Vector(handle) => &**handle,
            EngineDocument::Design(handle) => &**handle,
            EngineDocument::Sheet(_) => return Err(invalid("kind")),
        };
        match area {
            Some(area) => paged.render_area(&AreaRenderRequest { page, scale, area }, cancel),
            None => paged.render(&PageRenderRequest { page, scale }, cancel),
        }
    }

    /// The page exists and the scale is allowed; returns the size of the page.
    fn check(&self, document: &EngineDocument) -> Result<SizePt, EngineError> {
        // Sheets have no pages, and slides no tiles
        let count = page_count_of(document).ok_or_else(|| invalid("kind"))?;
        if self.item.area.is_some() && matches!(document, EngineDocument::Slides(_)) {
            return Err(invalid("kind"));
        }
        if self.item.index >= count {
            return Err(invalid("index"));
        }
        // Written so that NaN is refused too
        let (scale, max) = (self.item.scale, self.limits.max_render_scale);
        if !(scale > 0.0 && scale <= max) {
            return Err(over("maxRenderScale", scale, max));
        }
        page_size_of(document, self.item.index).ok_or_else(|| invalid("kind"))?
    }

    fn check_pixels(&self, page: SizePt, area: Option<RectPt>) -> Result<(), EngineError> {
        let (w, h) = area.map_or((page.w, page.h), |area| (area.w, area.h));
        let size = bitmap_size(w, h, self.item.scale);
        // A square of the longest side is the most a picture can take
        let (side, max) = (size.w.max(size.h), self.limits.max_bitmap_side);
        if side > max { Err(over("maxBitmapSide", side.into(), max.into())) } else { Ok(()) }
    }
}
