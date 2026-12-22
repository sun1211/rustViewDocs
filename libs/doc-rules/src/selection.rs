//! Selection geometry over text runs (`$SRC` `features/selection`). The engine's handles and the app use the same
//! rules, so a highlight always matches the copied text.

use vd_contracts::{PageRect, PointPt, Pos, RectPt, TextRun, TextTurn};

/// The two positions with the earlier one first.
#[must_use]
pub fn order_positions(a: Pos, b: Pos) -> (Pos, Pos) {
    if (a.page, a.run, a.offset) <= (b.page, b.run, b.offset) { (a, b) } else { (b, a) }
}

/// A point turned `deg` degrees clockwise (y down) about (cx, cy).
fn turn_point(x: f64, y: f64, deg: f64, cx: f64, cy: f64) -> PointPt {
    // `libm`, the same source as the engine's maths (ARCHITECTURE §17.3)
    let a = (deg * std::f64::consts::PI) / 180.0;
    let (cos, sin) = (libm::cos(a), libm::sin(a));
    PointPt { x: cx + (x - cx) * cos - (y - cy) * sin, y: cy + (x - cx) * sin + (y - cy) * cos }
}

/// A rectangle of a turned run's frame as it appears on the page: the box around its turned corners.
fn page_rect(r: RectPt, turn: Option<TextTurn>) -> RectPt {
    let Some(t) = turn else { return r };
    // Exact for quarter turns, which is the usual case
    let corners = [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)];
    // Then the bounds of the turned corners
    let points = corners.map(|(x, y)| turn_point(x, y, t.deg, t.cx, t.cy));
    let low = |v: [f64; 4]| v.into_iter().fold(f64::INFINITY, f64::min);
    let high = |v: [f64; 4]| v.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let (xs, ys) = (points.map(|p| p.x), points.map(|p| p.y));
    RectPt { x: low(xs), y: low(ys), w: high(xs) - low(xs), h: high(ys) - low(ys) }
}

/// The character boundary of one page's runs that is nearest to a point.
#[must_use]
pub fn position_at(page: u32, runs: &[TextRun], point: PointPt) -> Option<Pos> {
    let mut best: Option<(Pos, f64)> = None;
    for (run, r) in runs.iter().enumerate() {
        // A turned run is hit-tested in its own frame: the point is turned back
        let pt = r.turn.map_or(point, |t| turn_point(point.x, point.y, -t.deg, t.cx, t.cy));
        // Vertical distance from the line box, 0 inside it
        let bottom = r.rect.y + r.rect.h;
        let dy = if pt.y < r.rect.y {
            r.rect.y - pt.y
        } else if pt.y > bottom {
            pt.y - bottom
        } else {
            0.0
        };
        // The boundary before the first character whose middle is right of the point; the last one otherwise
        let offset = r
            .edges_pt
            .windows(2)
            .position(|pair| pt.x < pair.iter().sum::<f64>() / 2.0)
            .unwrap_or_else(|| r.edges_pt.len().saturating_sub(1));
        let x = r.edges_pt.get(offset).copied().unwrap_or(r.rect.x);
        // Lines win over horizontal closeness: vertical distance weighs far more
        let distance = dy * 1000.0 + (pt.x - x).abs();
        if best.is_none_or(|(_, d)| distance < d) {
            let pos = Pos {
                page,
                run: u32::try_from(run).unwrap_or(u32::MAX),
                offset: u32::try_from(offset).unwrap_or(u32::MAX),
            };
            best = Some((pos, distance));
        }
    }
    best.map(|(pos, _)| pos)
}

/// Calls `visit` with each run slice of the selection: the page, the run and its UTF-16 bounds.
fn each_slice(
    from: Pos,
    to: Pos,
    runs_of: &dyn Fn(u32) -> Vec<TextRun>,
    mut visit: impl FnMut(u32, &TextRun, usize, usize),
) {
    let (a, b) = order_positions(from, to);
    for page in a.page..=b.page {
        let runs = runs_of(page);
        // First and last run of the selection on this page
        let first = if page == a.page { a.run as usize } else { 0 };
        let end = if page == b.page { (b.run as usize).saturating_add(1) } else { runs.len() };
        for (i, run) in runs.iter().enumerate().take(end).skip(first) {
            // The first and last run are clipped at the selection ends
            let c0 = if page == a.page && i == a.run as usize { a.offset as usize } else { 0 };
            let c1 =
                if page == b.page && i == b.run as usize { b.offset as usize } else { run.text.encode_utf16().count() };
            visit(page, run, c0, c1);
        }
    }
}

/// Highlight rectangles of a selection that may span runs and pages.
#[must_use]
pub fn selection_rects(from: Pos, to: Pos, runs_of: &dyn Fn(u32) -> Vec<TextRun>) -> Vec<PageRect> {
    let mut out = Vec::new();
    each_slice(from, to, runs_of, |page, run, c0, c1| {
        // An empty slice has no highlight
        if c1 <= c0 {
            return;
        }
        // An edge that is missing falls back to the run's own box
        let x0 = run.edges_pt.get(c0).copied().unwrap_or(run.rect.x);
        let x1 = run.edges_pt.get(c1).copied().unwrap_or(run.rect.x + run.rect.w);
        let slice = RectPt { x: x0, y: run.rect.y, w: (x1 - x0).max(0.0), h: run.rect.h };
        out.push(PageRect { page, rect: page_rect(slice, run.turn) });
    });
    out
}

/// The selected text; runs are separated by newlines.
#[must_use]
pub fn selection_text(from: Pos, to: Pos, runs_of: &dyn Fn(u32) -> Vec<TextRun>) -> String {
    let mut parts = Vec::new();
    // The same walk as the rectangles, so what is highlighted is what is copied
    each_slice(from, to, runs_of, |_, run, c0, c1| {
        let units: Vec<u16> = run.text.encode_utf16().collect();
        let (c0, c1) = (c0.min(units.len()), c1.min(units.len()));
        parts.push(String::from_utf16_lossy(units.get(c0..c1).unwrap_or_default()));
    });
    // One line per run slice
    parts.join("\n")
}
