//! What a request may ask for. Checked by the host before the engine sees it.
// Ported: $SRC packages/protocol/src/methods.ts (the zod schemas); a wrong type already fails to decode

use vd_contracts::{EngineError, FindOptions, Pos, SheetPicture};

use crate::message::{Call, Request};

/// Upper bound of any page, slide, row or column index.
pub const MAX_INDEX: u32 = 2_000_000;
/// Longest query, in UTF-16 units.
pub const MAX_TEXT: usize = 4096;
/// Most results one search may ask for.
pub const MAX_RESULTS: u32 = 100_000;
/// Largest device pixels per point.
pub const MAX_SCALE: f64 = 64.0;

fn index(values: &[u32]) -> bool {
    values.iter().all(|value| *value <= MAX_INDEX)
}

fn scale(value: f64) -> bool {
    // NaN fails both comparisons
    value > 0.0 && value <= MAX_SCALE
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|value| value.is_finite())
}

fn position(pos: &Pos) -> bool {
    index(&[pos.page, pos.run, pos.offset])
}

fn search(query: &str, options: &FindOptions) -> bool {
    query.encode_utf16().count() <= MAX_TEXT && options.max_results.is_none_or(|n| (1..=MAX_RESULTS).contains(&n))
}

fn is_valid(call: &Call) -> bool {
    // One arm per shape of argument; a call without any is always valid
    match call {
        Call::Render(r) => index(&[r.page]) && scale(r.scale),
        Call::RenderArea(r) => index(&[r.page]) && scale(r.scale) && finite(&[r.area.x, r.area.y, r.area.w, r.area.h]),
        Call::RenderSlide(r) => index(&[r.slide]) && scale(r.scale) && r.step.is_none_or(|step| index(&[step])),
        Call::ShowFrame { time_ms, scale: s } => time_ms.is_finite() && scale(*s),
        // Points and text positions
        Call::HitTest { page, point } => index(&[*page]) && finite(&[point.x, point.y]),
        Call::SelectionRects { from, to } => position(from) && position(to),
        Call::Text { range } => range.as_ref().is_none_or(|(from, to)| position(from) && position(to)),
        Call::Find { query, options } => search(query, options),
        // Plain indices
        Call::PageSize { page: i }
        | Call::TextRuns { page: i }
        | Call::Links { page: i }
        | Call::SlideInfo { slide: i }
        | Call::Media { slide: i }
        | Call::ShowGoto { slide: i }
        | Call::Geometry { sheet: i }
        | Call::Objects { sheet: i } => index(&[*i]),
        Call::Window { sheet, range: r } => index(&[*sheet, r.first_row, r.first_col, r.last_row, r.last_col]),
        Call::CellInfo { sheet, row, col } => index(&[*sheet, *row, *col]),
        Call::SheetPicture { sheet, picture: SheetPicture::Chart(at) | SheetPicture::Image(at), scale: s } => {
            index(&[*sheet, *at]) && scale(*s)
        }
        Call::Recalc { sheet } => sheet.is_none_or(|sheet| index(&[sheet])),
        Call::ShowStart(options) => {
            options.from_slide.is_none_or(|slide| index(&[slide]))
                && options.custom_show.as_ref().is_none_or(|name| name.encode_utf16().count() <= MAX_TEXT)
        }
        // `$SRC` bounds the width of the web layout
        Call::SetWordView(view) => view.web_width_pt.is_none_or(|w| (100.0..=10_000.0).contains(&w)),
        // No argument that could be out of range
        Call::Warnings
        | Call::MissingFonts
        | Call::Pages
        | Call::Outline
        | Call::SetPaper(_)
        | Call::ShowCurrent
        | Call::ShowNext
        | Call::ShowPrevious
        | Call::CustomShows
        | Call::Styles => true,
    }
}

/// Refuses a request whose arguments are out of range; nothing of them is quoted.
pub fn validate(request: &Request) -> Result<(), EngineError> {
    match request {
        // The other requests carry bytes and names, which the engine checks against its own limits
        Request::Call { call, .. } if !is_valid(call) => Err(EngineError::Validation { field: "arguments".into() }),
        _ => Ok(()),
    }
}
