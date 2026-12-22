//! Section setup from `w:sectPr`: page, columns, headers and footers, page numbers, grid, borders, line numbers.

use vd_contracts::EngineError;
use vd_engine_base::color::twip_to_pt;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, on_off};

use super::styles::border_line;
use super::{MAX_SECTION_PARTS, Reader};
use crate::word::model::{Blocks, Columns, LineNumbering, PageBorderEdge, PageBorders, Restart, SectionProps};

/// Header parts read inside one another: a header whose own paragraph ends a section may name itself.
const MAX_SECTION_DEPTH: u32 = 2;

/// Page size, margins and columns. Impossible geometry falls back to a sane page, keeping the columns.
fn geometry(s: &XNode) -> (SectionProps, bool) {
    let size = kid(Some(s), "pgSz");
    let margins = kid(Some(s), "pgMar");
    let page = SectionProps::default();
    // Sizes and margins are in twips; landscape pages may store width and height unswapped
    let mut w = num_attr(size, "w").map_or(page.w, twip_to_pt);
    let mut h = num_attr(size, "h").map_or(page.h, twip_to_pt);
    // A stated landscape page is wider than tall
    if attr(size, "orient") == Some("landscape") && w < h {
        std::mem::swap(&mut w, &mut h);
    }
    // A negative margin means text may overlap the header: its size still counts
    let margin = |name: &str, or: f64| num_attr(margins, name).map_or(or, |v| twip_to_pt(v).abs());
    // At most 12 columns, half an inch apart unless stated
    let cols = kid(Some(s), "cols");
    let columns = Columns {
        count: num_attr(cols, "num").unwrap_or(1.0).clamp(1.0, 12.0) as u32,
        space: twip_to_pt(num_attr(cols, "space").unwrap_or(720.0)),
    };
    let out = SectionProps {
        w,
        h,
        top: margin("top", 72.0),
        bottom: margin("bottom", 72.0),
        left: margin("left", 72.0),
        right: margin("right", 72.0),
        continuous: attr(kid(Some(s), "type"), "val") == Some("continuous"),
        columns,
        title_pg: on_off(kid(Some(s), "titlePg")) == Some(true),
        header_dist: Some(margin("header", 36.0)),
        footer_dist: Some(margin("footer", 36.0)),
        ..page
    };
    // No content area, or an absurd size
    let bad = out.w - out.left - out.right < 36.0
        || out.h - out.top - out.bottom < 36.0
        || out.w < 72.0
        || out.h < 72.0
        || out.w > 14_400.0
        || out.h > 14_400.0;
    if bad { (SectionProps { columns, ..SectionProps::default() }, false) } else { (out, true) }
}

/// `w:pgBorders`: visible edges with their distance (points, at most 31 like Word) and where it is measured from.
fn page_borders(b: Option<&XNode>) -> Option<PageBorders> {
    let edge = |name: &str| {
        let e = kid(b, name);
        let line = border_line(e)?;
        Some(PageBorderEdge { line, space: num_attr(e, "space").unwrap_or(24.0).clamp(0.0, 31.0) })
    };
    // Offsets are from the text unless stated to be from the page
    let out = PageBorders {
        from_page: attr(b, "offsetFrom") == Some("page"),
        top: edge("top"),
        bottom: edge("bottom"),
        left: edge("left"),
        right: edge("right"),
    };
    // No visible edge at all: no borders
    let any = out.top.is_some() || out.bottom.is_some() || out.left.is_some() || out.right.is_some();
    any.then_some(out)
}

/// Line numbering: the number before the first line, the step, the distance (twips; automatic is 18 pt) and when it
/// restarts.
fn line_numbers(ln: Option<&XNode>) -> Option<LineNumbering> {
    let ln = ln?;
    // A step of zero or less turns numbering off
    let count = num_attr(Some(ln), "countBy").unwrap_or(1.0);
    if count <= 0.0 {
        return None;
    }
    // No or zero distance means automatic
    let distance = num_attr(Some(ln), "distance").filter(|d| *d != 0.0);
    // The stated start is the number before the first line
    Some(LineNumbering {
        start: (num_attr(Some(ln), "start").unwrap_or(0.0).max(0.0) as i64).saturating_add(1),
        count_by: count.clamp(1.0, 100.0) as i64,
        distance: distance.map_or(18.0, |d| twip_to_pt(d).min(144.0)),
        restart: match attr(Some(ln), "restart") {
            Some("continuous") => Restart::Continuous,
            Some("newSection") => Restart::Section,
            _ => Restart::Page,
        },
    })
}

impl Reader<'_, '_> {
    /// The header or footer of one variant, parsed against its own part so its pictures resolve.
    fn header_part(&mut self, s: &XNode, tag: &str, kind: &str) -> Result<Option<Blocks>, EngineError> {
        // A reference without a type is the default one
        let found = kids(Some(s), Some(tag)).into_iter().find(|r| attr(Some(r), "type").unwrap_or("default") == kind);
        // Named limits: many sections cannot make the reader parse parts without end
        if self.section_parts >= MAX_SECTION_PARTS || self.section_depth >= MAX_SECTION_DEPTH {
            return Ok(None);
        }
        let id = found.and_then(|r| attr(Some(r), "r:id").or_else(|| attr(Some(r), "id")));
        let Some((part, xml)) = self.related_xml(id)? else { return Ok(None) };
        self.section_parts = self.section_parts.saturating_add(1);
        self.section_depth = self.section_depth.saturating_add(1);
        let saved = self.enter_part(part);
        let mut blocks = Vec::new();
        let result = self.parse_blocks(&xml, &mut blocks, 0);
        self.leave_part(saved);
        self.section_depth = self.section_depth.saturating_sub(1);
        result?;
        Ok(Some(Blocks::from(blocks)))
    }

    /// Section setup from `w:sectPr`; without one, the default page.
    pub(super) fn parse_sect_pr(&mut self, s: Option<&XNode>) -> Result<SectionProps, EngineError> {
        let Some(s) = s else { return Ok(SectionProps::default()) };
        let (mut out, sane) = geometry(s);
        // A fallback page carries no decoration
        if !sane {
            return Ok(out);
        }
        out.header = self.header_part(s, "headerReference", "default")?;
        out.footer = self.header_part(s, "footerReference", "default")?;
        out.first_header = self.header_part(s, "headerReference", "first")?;
        out.first_footer = self.header_part(s, "footerReference", "first")?;
        out.even_header = self.header_part(s, "headerReference", "even")?;
        out.even_footer = self.header_part(s, "footerReference", "even")?;
        // Page numbering: a restart value for the section's first page and the number format
        let numbering = kid(Some(s), "pgNumType");
        out.page_start = num_attr(numbering, "start").filter(|n| *n >= 0.0).map(|n| n.min(1_000_000.0) as i64);
        out.page_format = attr(numbering, "fmt").filter(|f| !f.is_empty()).map(str::to_owned);
        // Document grid: only the line types snap lines; pitch in twips, bounded
        let grid = kid(Some(s), "docGrid");
        let snaps = attr(grid, "type").is_some_and(|t| !t.is_empty() && t != "default");
        let pitch = num_attr(grid, "linePitch").filter(|p| snaps && *p > 0.0);
        out.line_pitch = pitch.map(|p| twip_to_pt(p).clamp(1.0, 144.0));
        out.page_borders = page_borders(kid(Some(s), "pgBorders"));
        out.line_numbers = line_numbers(kid(Some(s), "lnNumType"));
        Ok(out)
    }
}
