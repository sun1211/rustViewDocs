//! Tables: grid, rows, and per cell the shading, borders, margins, alignment and text formatting resolved from the
//! table style (whole table < bands < first/last column < first/last row < corner cells) and direct formatting.

use std::collections::HashMap;

use vd_contracts::EngineError;
use vd_engine_base::color::{hex6, twip_to_pt};
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, on_off};

use super::Reader;
use super::styles::{StyleDef, border_line};
use crate::word::model::{
    AlignH, AlignV, BorderLine, CellEdges, CellMargins, CellVAlign, FloatPos, RelH, RelV, Table, TableAlign, TableCell,
    TableRow, VMerge, Wrap,
};

/// Most rows of one table (as `$SRC`).
const MAX_ROWS: usize = 10_000;
/// Most grid columns, and most cells read from one row (Word itself allows 63).
const MAX_COLUMNS: usize = 1024;

/// A float position from `w:tblpPr` / `w:framePr`, which name the same things differently: `names` are the horizontal
/// and vertical anchors, the offsets and the alignments; `distances` the left, right, top and bottom wrap distances.
pub(super) fn positioned(e: &XNode, names: [&str; 6], distances: [&str; 4], wraps: bool) -> FloatPos {
    let tw = |name: &str| num_attr(Some(e), name).unwrap_or(0.0).clamp(-14_400.0, 14_400.0) / 20.0;
    let [h_anchor, v_anchor, x, y, x_align, y_align] = names;
    // Horizontal: page, margin or the text column; vertical: page, margin or the following paragraph
    let rel_h = match attr(Some(e), h_anchor) {
        Some("page") => RelH::Page,
        Some("margin") => RelH::Margin,
        _ => RelH::Column,
    };
    let rel_v = match attr(Some(e), v_anchor) {
        Some("page") => RelV::Page,
        Some("margin") => RelV::Margin,
        _ => RelV::Paragraph,
    };
    // Named alignment wins over the offset; inside and outside are left and right on a single-sided page
    let align_h = match attr(Some(e), x_align) {
        Some("center") => Some(AlignH::Center),
        Some("right" | "outside") => Some(AlignH::Right),
        Some("left" | "inside") => Some(AlignH::Left),
        _ => None,
    };
    // Top, middle or bottom
    let align_v = match attr(Some(e), y_align) {
        Some("center") => Some(AlignV::Center),
        Some("bottom" | "outside") => Some(AlignV::Bottom),
        Some("top" | "inside") => Some(AlignV::Top),
        _ => None,
    };
    // Wrap distances are bounded
    let dist = |name: &str| tw(name).clamp(0.0, 144.0);
    let [left, right, top, bottom] = distances;
    let wrap = wraps.then(|| Wrap { left: dist(left), right: dist(right), top: dist(top), bottom: dist(bottom) });
    FloatPos { rel_h, rel_v, x: tw(x), y: tw(y), align_h, align_v, behind: false, wrap }
}

/// Which conditional parts of the table style a table uses (`w:tblLook`).
struct Look {
    first_row: bool,
    last_row: bool,
    first_col: bool,
    last_col: bool,
    h_band: bool,
    v_band: bool,
}

/// Reads `w:tblLook`; without one, Word's default for new tables (header row, first column, banded rows).
fn table_look(look: Option<&XNode>) -> Look {
    let Some(look) = look else {
        return Look {
            first_row: true,
            last_row: false,
            first_col: true,
            last_col: false,
            h_band: true,
            v_band: false,
        };
    };
    // Word 2010+ writes attributes; Word 2007 a hex mask
    // The mask is used only where no attribute states the flag
    let mask = attr(Some(look), "val").and_then(|v| u32::from_str_radix(v.trim(), 16).ok()).unwrap_or(0);
    let bit = |name: &str, b: u32| attr(Some(look), name).map_or(mask & b != 0, |a| matches!(a, "1" | "true" | "on"));
    Look {
        // One bit per conditional part; two of them say "no"
        first_row: bit("firstRow", 0x20),
        last_row: bit("lastRow", 0x40),
        first_col: bit("firstColumn", 0x80),
        last_col: bit("lastColumn", 0x100),
        h_band: !bit("noHBand", 0x200),
        v_band: !bit("noVBand", 0x400),
    }
}

/// An edge of a border set: `Some(None)` when it states that there is no line, `None` when it says nothing.
fn edge_of(set: Option<&XNode>, names: &[&str]) -> Option<Option<BorderLine>> {
    // The first of the alternative names that is present decides
    names.iter().find_map(|n| kid(set, n)).map(|e| border_line(Some(e)))
}

/// Cell margins from a `w:tblCellMar` / `w:tcMar` (twips) over `base`; only absolute widths count.
// Left and right also go by start and end
fn margins_of(m: Option<&XNode>, base: CellMargins) -> CellMargins {
    let Some(m) = m else { return base };
    // Each side inherits on its own
    let side = |v: f64, names: &[&str]| {
        // The first name present with an absolute width decides
        let stated = names.iter().find_map(|n| {
            let e = kid(Some(m), n);
            let w = num_attr(e, "w")?;
            (attr(e, "type").unwrap_or("dxa") == "dxa").then(|| twip_to_pt(w).clamp(0.0, 144.0))
        });
        stated.unwrap_or(v)
    };
    CellMargins {
        l: side(base.l, &["left", "start"]),
        t: side(base.t, &["top"]),
        r: side(base.r, &["right", "end"]),
        b: side(base.b, &["bottom"]),
    }
}

/// True when a border element has at least one visible edge.
fn has_borders(b: Option<&XNode>) -> bool {
    kids(b, None).iter().any(|e| !matches!(attr(Some(e), "val").unwrap_or("none"), "nil" | "none"))
}

/// What every cell of a table takes from the table and its style.
struct TableContext<'a> {
    chain: Vec<StyleDef<'a>>,
    /// Conditional style parts by type, every level of the chain in order.
    conditions: HashMap<&'a str, Vec<&'a XNode>>,
    /// Outer top, bottom, left, right, then inside horizontal and vertical lines.
    edges: [Option<BorderLine>; 6],
    margins: CellMargins,
    look: Look,
    bands: (f64, f64),
    borders: bool,
}

/// Where a cell sits.
struct Place {
    row: usize,
    column: usize,
    last_cell: bool,
    last_row: bool,
}

impl<'a> TableContext<'a> {
    /// The conditional types a cell belongs to, in Word's order of precedence (later wins).
    fn types(&self, at: &Place) -> Vec<&'static str> {
        let look = &self.look;
        // Which edges of the table the cell touches
        let first_col = look.first_col && at.column == 0;
        let last_col = look.last_col && at.last_cell;
        let first_row = look.first_row && at.row == 0;
        let last_row = look.last_row && at.last_row;
        let mut out = vec!["wholeTable"];
        // Bands count from the first row or column that is not a header
        let band = |index: f64, size: f64| (index / size).floor() % 2.0 == 0.0;
        // Columns at a highlighted edge are outside the banding
        if look.v_band && !first_col && !last_col {
            let index = at.column as f64 - f64::from(u8::from(look.first_col));
            out.push(if band(index, self.bands.1) { "band1Vert" } else { "band2Vert" });
        }
        let body_row = at.row as f64 - f64::from(u8::from(look.first_row));
        if look.h_band && body_row >= 0.0 && !last_row {
            out.push(if band(body_row, self.bands.0) { "band1Horz" } else { "band2Horz" });
        }
        // Corners come last, so they win
        let parts = [
            (first_col, "firstCol"),
            (last_col, "lastCol"),
            (first_row, "firstRow"),
            (last_row, "lastRow"),
            (first_row && first_col, "nwCell"),
            (first_row && last_col, "neCell"),
            (last_row && first_col, "swCell"),
            (last_row && last_col, "seCell"),
        ];
        out.extend(parts.iter().filter(|(on, _)| *on).map(|(_, name)| *name));
        out
    }
}

/// The resolved look of one cell before its content.
struct CellLook {
    shade: Option<String>,
    v_align: Option<CellVAlign>,
    margins: CellMargins,
    edges: CellEdges,
}

/// Cell properties, lowest first: the style's `tcPr`, its conditional ones, then the cell's own.
fn cell_look(table: &TableContext<'_>, at: &Place, properties: &[&XNode]) -> CellLook {
    let [top, bottom, left, right, inside_h, inside_v] = &table.edges;
    let pick = |outer: bool, a: &Option<BorderLine>, b: &Option<BorderLine>| if outer { a.clone() } else { b.clone() };
    // Outer edges come from the table's outer borders, inner ones from its inside lines
    let mut out = CellLook {
        shade: None,
        v_align: None,
        margins: table.margins,
        edges: CellEdges {
            top: pick(at.row == 0, top, inside_h),
            bottom: pick(at.last_row, bottom, inside_h),
            left: pick(at.column == 0, left, inside_v),
            right: pick(at.last_cell, right, inside_v),
        },
    };
    // Later properties replace earlier ones
    for x in properties {
        // An "auto" fill removes inherited shading
        if let Some(shading) = kid(Some(x), "shd") {
            out.shade = hex6(attr(Some(shading), "fill"));
        }
        // "top" cancels an inherited alignment
        match attr(kid(Some(x), "vAlign"), "val") {
            Some("center") => out.v_align = Some(CellVAlign::Center),
            Some("bottom") => out.v_align = Some(CellVAlign::Bottom),
            Some("") | None => {}
            Some(_) => out.v_align = None,
        }
        // Margins of the cell itself
        out.margins = margins_of(kid(Some(x), "tcMar"), out.margins);
        // Cell borders: each stated edge replaces the inherited one; inside lines apply to inner edges only
        let Some(borders) = kid(Some(x), "tcBorders") else { continue };
        let e = &mut out.edges;
        if let Some(line) = edge_of(Some(borders), &["insideH"]) {
            if at.row > 0 {
                e.top.clone_from(&line);
            }
            if !at.last_row {
                e.bottom = line;
            }
        }
        if let Some(line) = edge_of(Some(borders), &["insideV"]) {
            if at.column > 0 {
                e.left.clone_from(&line);
            }
            if !at.last_cell {
                e.right = line;
            }
        }
        // Edges stated for this cell win over inside lines
        let own: [(&mut Option<BorderLine>, &[&str]); 4] = [
            (&mut e.top, &["top"]),
            (&mut e.bottom, &["bottom"]),
            (&mut e.left, &["left", "start"]),
            (&mut e.right, &["right", "end"]),
        ];
        for (edge, names) in own {
            if let Some(line) = edge_of(Some(borders), names) {
                *edge = line;
            }
        }
    }
    out
}

impl<'a> Reader<'a, '_> {
    /// The table style chain and the table-level properties it and the table state, lowest first.
    fn table_context(&self, table_properties: Option<&XNode>) -> TableContext<'a> {
        let chain = self.chain(attr(kid(table_properties, "tblStyle"), "val"));
        let styled = chain.iter().filter_map(|d| kid(Some(d.node), "tblPr"));
        let sources: Vec<&XNode> = styled.chain(table_properties).collect();
        // The last source that states an edge wins
        let edge = |names: &[&str]| {
            sources.iter().filter_map(|x| edge_of(kid(Some(x), "tblBorders"), names)).next_back().flatten()
        };
        // Six border lines of the whole table
        let edges = [
            edge(&["top"]),
            edge(&["bottom"]),
            edge(&["left", "start"]),
            edge(&["right", "end"]),
            edge(&["insideH"]),
            edge(&["insideV"]),
        ];
        // Word leaves 0.075 inch left and right of the text
        let base = CellMargins { l: 5.4, t: 0.0, r: 5.4, b: 0.0 };
        let margins = sources.iter().fold(base, |m, x| margins_of(kid(Some(x), "tblCellMar"), m));
        // Rows or columns per band
        let band = |name: &str| {
            let stated = sources.iter().filter_map(|x| num_attr(kid(Some(x), name), "val")).next_back();
            stated.unwrap_or(1.0).clamp(1.0, 64.0)
        };
        let borders = sources.iter().filter_map(|x| kid(Some(x), "tblBorders")).next_back();
        // Parts of the same type apply in chain order
        let mut conditions: HashMap<&str, Vec<&XNode>> = HashMap::new();
        for d in &chain {
            for c in kids(Some(d.node), Some("tblStylePr")) {
                conditions.entry(attr(Some(c), "type").unwrap_or("")).or_default().push(c);
            }
        }
        TableContext {
            edges,
            margins,
            look: table_look(kid(table_properties, "tblLook")),
            bands: (band("tblStyleRowBandSize"), band("tblStyleColBandSize")),
            borders: has_borders(borders),
            conditions,
            chain,
        }
    }

    /// One cell with its content, read under the style's paragraph and run properties.
    fn parse_cell(
        &mut self,
        table: &TableContext<'a>,
        tc: &XNode,
        at: &Place,
        span: usize,
        depth: u32,
    ) -> Result<TableCell, EngineError> {
        let own = kid(Some(tc), "tcPr");
        // The conditional parts that apply to this position
        let types = table.types(at);
        let parts: Vec<&'a XNode> = types.iter().filter_map(|t| table.conditions.get(t)).flatten().copied().collect();
        let styled = table.chain.iter().filter_map(|d| kid(Some(d.node), "tcPr"));
        let conditional = parts.iter().filter_map(|c| kid(Some(c), "tcPr"));
        let properties: Vec<&XNode> = styled.chain(conditional).chain(own).collect();
        let look = cell_look(table, at, &properties);
        // Text in the cell: the style's properties, then the conditional ones, under its own styles
        let ppr = table.chain.iter().filter_map(StyleDef::ppr);
        let rpr = table.chain.iter().filter_map(StyleDef::rpr);
        let ppr = ppr.chain(parts.iter().filter_map(|c| kid(Some(c), "pPr"))).collect();
        let rpr = rpr.chain(parts.iter().filter_map(|c| kid(Some(c), "rPr"))).collect();
        // The outer cell, of a nested table, is restored afterwards
        let outer = (std::mem::replace(&mut self.cell_ppr, ppr), std::mem::replace(&mut self.cell_rpr, rpr));
        let mut blocks = Vec::new();
        let result = self.parse_blocks(tc, &mut blocks, depth.saturating_add(1));
        (self.cell_ppr, self.cell_rpr) = outer;
        result?;
        // A vertical merge starts here or continues from above
        let vmerge = kid(own, "vMerge")
            .map(|vm| if attr(Some(vm), "val") == Some("restart") { VMerge::Restart } else { VMerge::Cont });
        Ok(TableCell {
            span,
            vmerge,
            shade: look.shade,
            blocks,
            borders: table.borders || has_borders(kid(own, "tcBorders")),
            edges: Some(look.edges),
            margins: Some(look.margins),
            v_align: look.v_align,
        })
    }

    /// A table.
    pub(super) fn parse_table(&mut self, t: &XNode, depth: u32) -> Result<Table, EngineError> {
        let properties = kid(Some(t), "tblPr");
        let columns = kids(kid(Some(t), "tblGrid"), Some("gridCol"));
        let width = |g: &&XNode| twip_to_pt(num_attr(Some(g), "w").unwrap_or(0.0));
        let mut grid: Vec<f64> = columns.iter().take(MAX_COLUMNS).map(width).collect();
        let context = self.table_context(properties);
        let lines: Vec<&XNode> = kids(Some(t), Some("tr")).into_iter().take(MAX_ROWS).collect();
        let mut rows = Vec::new();
        // Rows in order: banding and merges depend on the position
        for (row, tr) in lines.iter().enumerate() {
            let row_properties = kid(Some(tr), "trPr");
            let cells = kids(Some(tr), Some("tc"));
            // Grid column of each cell, counted through the spans of the cells before it
            let mut column = 0usize;
            let mut parsed = Vec::new();
            for (i, tc) in cells.iter().take(MAX_COLUMNS).enumerate() {
                let span = num_attr(kid(kid(Some(tc), "tcPr"), "gridSpan"), "val").unwrap_or(1.0).clamp(1.0, 64.0);
                let span = span as usize;
                let at = Place {
                    row,
                    column,
                    last_cell: i.saturating_add(1) == cells.len(),
                    last_row: row.saturating_add(1) == lines.len(),
                };
                column = column.saturating_add(span);
                parsed.push(self.parse_cell(&context, tc, &at, span, depth)?);
            }
            // Row height (twips) and rule: "exact" fixes it, otherwise it is a minimum
            let height = kid(row_properties, "trHeight");
            let value = num_attr(height, "val").filter(|v| *v != 0.0);
            rows.push(TableRow {
                cells: parsed,
                header: on_off(kid(row_properties, "tblHeader")) == Some(true),
                cant_split: on_off(kid(row_properties, "cantSplit")) == Some(true),
                height: value.map(|v| twip_to_pt(v).min(1584.0)),
                exact: value.is_some() && attr(height, "hRule") == Some("exact"),
            });
        }
        // Missing grid: equal columns derived from the widest row
        if grid.is_empty() {
            let spans = |r: &TableRow| r.cells.iter().map(|c| c.span).sum::<usize>();
            let widest = rows.iter().map(spans).max().unwrap_or(0).clamp(1, MAX_COLUMNS);
            grid = vec![72.0; widest];
        }
        // Alignment within the text width: the table's own, else the style's
        let styled = context.chain.iter().filter_map(|d| kid(Some(d.node), "tblPr"));
        let jc = styled.chain(properties).filter_map(|x| attr(kid(Some(x), "jc"), "val")).next_back();
        let align = match jc {
            Some("center") => Some(TableAlign::Center),
            Some("right" | "end") => Some(TableAlign::Right),
            _ => None,
        };
        // A floating table is positioned like an anchored object and text wraps around it
        let names = ["horzAnchor", "vertAnchor", "tblpX", "tblpY", "tblpXSpec", "tblpYSpec"];
        let distances = ["leftFromText", "rightFromText", "topFromText", "bottomFromText"];
        let float = kid(properties, "tblpPr").map(|tp| positioned(tp, names, distances, true));
        let indent = twip_to_pt(num_attr(kid(properties, "tblInd"), "w").unwrap_or(0.0));
        Ok(Table { grid, rows, borders: context.borders, indent, align, float })
    }
}
