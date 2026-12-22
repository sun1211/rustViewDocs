//! Tables as row units: header rows repeat, rows split across pages unless they may not.

use std::rc::Rc;

use vd_engine_base::scene::SceneItem;

use super::draw::{border_items, rect, rule_item};
use super::{Draw, Sink, Unit, Units, WordLayout};
use crate::word::model::{BorderLine, CellMargins, CellVAlign, Table, TableAlign, TableCell, TableRow, VMerge};

/// Padding of cells whose reader gives none (Word's left and right margin, a little air above and below).
const PAD: CellMargins = CellMargins { l: 5.4, t: 1.5, r: 5.4, b: 1.5 };

/// The part of one cell a row unit shows.
#[derive(Clone)]
struct Part<'m> {
    cell: &'m TableCell,
    /// Offset from the table's left edge.
    x: f64,
    w: f64,
    /// First grid column.
    column: usize,
    pad: CellMargins,
    inner: Units<'m>,
}

impl Part<'_> {
    fn content_height(&self) -> f64 {
        self.inner.iter().map(|u| u.h).sum::<f64>() + self.pad.t + self.pad.b
    }
}

pub(super) struct Row<'m> {
    table: &'m Table,
    row: &'m TableRow,
    index: usize,
    id: u64,
    header: bool,
    /// The table's header rows, repeated above this row on a new page; empty on header rows themselves.
    pub repeat: Rc<Units<'m>>,
    /// A part split off an earlier one, so a merged cell gets its top line again.
    continued: bool,
    /// Indent plus the alignment shift.
    offset: f64,
    parts: Vec<Part<'m>>,
}

/// Whether the cell of `row` that starts at grid column `column` continues a vertical merge.
fn continues(table: &Table, row: usize, column: usize) -> bool {
    // Past the last row nothing continues
    let Some(row) = table.rows.get(row) else { return false };
    let mut at = 0usize;
    // Find the cell starting at that column
    for cell in &row.cells {
        if at == column {
            return cell.vmerge == Some(VMerge::Cont);
        }
        at = at.saturating_add(cell.span);
    }
    false
}

/// Makes the unit of a row part.
fn make_row(row: Row<'_>) -> Unit<'_> {
    // Tallest cell with its margins, at least the stored height; an exact height is used as stated. Readers without
    // margins keep a 14 pt minimum
    let least = if row.parts.iter().any(|p| p.cell.margins.is_none()) { 14.0 } else { 0.0f64 };
    let natural = || {
        let tallest = row.parts.iter().map(Part::content_height).fold(f64::NEG_INFINITY, f64::max);
        row.row.height.unwrap_or(0.0).max(least).max(tallest)
    };
    let exact = row.row.height.filter(|&h| row.row.exact && h != 0.0);
    let h = exact.unwrap_or_else(natural);
    let footnotes = row.parts.iter().flat_map(|p| p.inner.iter().flat_map(|u| u.footnotes.iter().copied())).collect();
    Unit { h, footnotes, table: Some((row.id, row.header)), draw: Draw::Row(Box::new(row)), ..Unit::default() }
}

impl<'m> Row<'m> {
    /// Whole units of every cell that fit `available`; the rest continues. `None` when it cannot split.
    pub(super) fn split(&self, available: f64) -> Option<(Unit<'m>, Unit<'m>)> {
        if self.row.cant_split {
            return None;
        }
        let (mut first, mut rest) = (Vec::new(), Vec::new());
        let mut moved = false;
        // Each cell is cut on its own
        for part in &self.parts {
            let (mut used, mut k) = (part.pad.t + part.pad.b, 0usize);
            while let Some(u) = part.inner.get(k).filter(|u| used + u.h <= available) {
                used += u.h;
                k = k.saturating_add(1);
            }
            // Each cell keeps at least one unit on the first page, or the split makes no progress
            if k == 0 && !part.inner.is_empty() {
                k = 1;
            }
            let (head, tail) = part.inner.split_at_checked(k)?;
            moved |= !tail.is_empty();
            first.push(Part { inner: head.to_vec(), ..part.clone() });
            rest.push(Part { inner: tail.to_vec(), ..part.clone() });
        }
        // The second part is a continuation
        let part = |parts, continued| self.with_parts(parts, continued);
        moved.then(|| (make_row(part(first, self.continued)), make_row(part(rest, true))))
    }

    /// This row showing other parts.
    fn with_parts(&self, parts: Vec<Part<'m>>, continued: bool) -> Row<'m> {
        // Everything but the cells' content is shared
        Row {
            // Same row of the same table
            table: self.table,
            row: self.row,
            index: self.index,
            id: self.id,
            header: self.header,
            repeat: self.repeat.clone(),
            continued,
            offset: self.offset,
            parts,
        }
    }
}

impl WordLayout<'_> {
    pub(super) fn draw_row(&self, sink: &mut Sink, row: &Row, h: f64, x0: f64, y0: f64) {
        // Shade, borders, then content, cell by cell
        for part in &row.parts {
            let cell = part.cell;
            let cx = x0 + row.offset + part.x;
            if let Some(shade) = cell.shade.as_deref().filter(|s| !s.is_empty()) {
                sink.items.push(rect(cx, y0, part.w, h, shade));
            }
            let top = cell.vmerge != Some(VMerge::Cont) || row.continued;
            let bottom = !continues(row.table, row.index.saturating_add(1), part.column);
            let (x1, y1) = (cx + part.w, y0 + h);
            // The two level sides depend on merges; the upright ones are always drawn
            let sides = [(top, (cx, y0), (x1, y0)), (bottom, (cx, y1), (x1, y1))];
            let upright = [(true, (cx, y0), (cx, y1)), (true, (x1, y0), (x1, y1))];
            if let Some(edges) = &cell.edges {
                // A merged cell's continuation has no top, a cell continuing below no bottom
                let lines: [&Option<BorderLine>; 4] = [&edges.top, &edges.bottom, &edges.left, &edges.right];
                for (line, (shown, from, to)) in lines.into_iter().zip(sides.into_iter().chain(upright)) {
                    if let Some(line) = line.as_ref().filter(|_| shown) {
                        sink.items.extend(border_items(line, from.0, from.1, to.0, to.1));
                    }
                }
            } else if cell.borders {
                let lines = sides.into_iter().chain(upright).filter(|s| s.0);
                let item = |(_, from, to)| -> SceneItem { rule_item(from, to, "#000000", 0.5, false) };
                sink.items.extend(lines.map(item));
            }
            // Vertical alignment moves the content down by the room left
            let room = h - part.content_height();
            let drop = match cell.v_align {
                Some(CellVAlign::Center) => (room / 2.0).max(0.0),
                Some(CellVAlign::Bottom) => room.max(0.0),
                None => 0.0,
            };
            let mut y = y0 + part.pad.t + drop;
            // The cell's lines, top down
            for unit in &part.inner {
                self.draw_unit(sink, unit, cx + part.pad.l, y);
                y += unit.h;
            }
        }
    }

    pub(super) fn table_units<'m>(&self, t: &'m Table, width: f64, depth: u32, pitch: f64) -> Units<'m> {
        let id = self.tables.get().saturating_add(1);
        self.tables.set(id);
        // The grid gives the column widths
        let total: f64 = t.grid.iter().sum();
        let total = if total == 0.0 || total.is_nan() { 1.0 } else { total };
        let avail = (width - t.indent).max(24.0);
        // Columns are scaled down when the grid is wider than the room
        let scale = if total > avail { avail / total } else { 1.0 };
        // Running sums, so a wide grid costs one pass
        let mut edges = Vec::with_capacity(t.grid.len().saturating_add(1));
        edges.push(0.0);
        for g in &t.grid {
            edges.push(edges.last().copied().unwrap_or(0.0) + g * scale);
        }
        let edge = |c: usize| edges.get(c.min(t.grid.len())).copied().unwrap_or(0.0);
        let shift = match t.align {
            Some(TableAlign::Center) => ((avail - total * scale) / 2.0).max(0.0),
            Some(TableAlign::Right) => (avail - total * scale).max(0.0),
            None => 0.0,
        };
        let mut out: Units<'m> = Vec::new();
        // Header rows are the leading run of them
        let mut header: Units<'m> = Vec::new();
        let mut only_headers = true;
        // One unit per row
        for (index, row) in t.rows.iter().enumerate() {
            let mut column = 0usize;
            let mut parts = Vec::with_capacity(row.cells.len());
            // Cells take the columns they span
            for cell in &row.cells {
                let end = column.saturating_add(cell.span);
                let mut w = edge(end) - edge(column);
                if w == 0.0 {
                    w = t.grid.get(column).map(|g| g * scale).filter(|&g| g != 0.0).unwrap_or(72.0);
                }
                let pad = cell.margins.unwrap_or(PAD);
                let inner_width = (w - pad.l - pad.r).max(12.0);
                // Continuation cells of a vertical merge lay out no content
                let inner = if cell.vmerge == Some(VMerge::Cont) {
                    Vec::new()
                } else {
                    self.block_units(&cell.blocks, inner_width, depth.saturating_add(1), pitch)
                };
                parts.push(Part { cell, x: edge(column), w, column, pad, inner });
                column = end;
            }
            let unit = Rc::new(make_row(Row {
                table: t,
                row,
                index,
                id,
                header: row.header,
                repeat: if row.header { Rc::default() } else { Rc::new(header.clone()) },
                continued: false,
                offset: t.indent + shift,
                parts,
            }));
            if row.header && only_headers {
                header.push(unit.clone());
            }
            only_headers &= row.header;
            out.push(unit);
        }
        out
    }
}
