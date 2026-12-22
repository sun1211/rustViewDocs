//! On-request recalculation (`$SRC` `sheet/formula/recalc.ts`). Off by default; it stops when the caller says so.
//!
//! `$SRC` recurses from cell to cell. Here a formula that reads one not calculated yet is put aside and tried again
//! after it, so a long dependency chain cannot overflow the stack; the order and the results are the same.

use std::cell::{Cell as Counter, OnceCell, RefCell};
use std::collections::HashMap;

use vd_contracts::{CivilDateTime, EngineError};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS};

use super::ast::{Node, parse_formula};
use super::eval::{Ctx, Grid, cells, evaluate, raw_to_scalar, scalar};
use super::value::{FErr, Grid2, NUM, Scalar, Stop, VALUE, Value};
use crate::sheet::model::{Cell, Raw, SheetModel, Workbook};

/// Largest array a formula may spill (cells); a larger one shows `#SPILL!`.
pub const MAX_SPILL: usize = 100_000;
/// Formulas waiting for each other; deeper ones use their cached value.
pub const MAX_CHAIN: u32 = 400;
/// Text all results of one pass may hold together, in bytes; past it a text result is `#VALUE!`.
const MAX_STORED_TEXT: usize = 256 * 1024 * 1024;

const SPILL: FErr = FErr(std::borrow::Cow::Borrowed("#SPILL!"));

/// Sheet, row and column.
type Key = (usize, u32, u32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Busy,
    Done,
}

/// A formula being calculated: when it had to wait, `deps` are the cells it waits for.
struct Frame {
    key: Key,
    depth: u32,
    node: Node,
    deps: std::vec::IntoIter<Key>,
}

/// What a formula came to.
enum Outcome {
    One(Scalar),
    Many(Grid2),
}

/// The workbook during a pass. The sheets are taken out of it, because evaluation reads while results are written.
struct Pass<'a> {
    book: &'a Workbook,
    names: Vec<String>,
    sheets: Vec<OnceCell<RefCell<SheetModel>>>,
    state: RefCell<HashMap<Key, State>>,
    pending: RefCell<Vec<Key>>,
    steps: Counter<u32>,
    text: Counter<usize>,
    stop: &'a dyn Fn() -> bool,
}

impl Pass<'_> {
    /// A sheet, read now when it was not yet.
    fn model(&self, sheet: usize) -> Option<&RefCell<SheetModel>> {
        self.sheets.get(sheet).map(|slot| slot.get_or_init(|| RefCell::new(self.book.load(sheet))))
    }
}

impl Grid for Pass<'_> {
    fn sheet(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.names.iter().position(|n| *n == name)
    }

    fn used(&self, sheet: usize) -> (i64, i64) {
        self.model(sheet).map_or((-1, -1), |m| used_area(&m.borrow()))
    }

    fn cell(&self, sheet: usize, row: i64, col: i64, depth: u32) -> Result<Scalar, Stop> {
        // Outside the grid and in empty cells there is nothing
        let (Ok(row), Ok(col)) = (u32::try_from(row), u32::try_from(col)) else { return Ok(Scalar::Blank) };
        let Some(model) = self.model(sheet) else { return Ok(Scalar::Blank) };
        let model = model.borrow();
        let Some(cell) = model.rows.get(&row).and_then(|r| r.get(&col)) else { return Ok(Scalar::Blank) };
        // A formula not met yet comes first. One already being calculated is a cycle: it gives its cached value
        let key = (sheet, row, col);
        if cell.formula.is_some() && depth < MAX_CHAIN && !self.state.borrow().contains_key(&key) {
            self.pending.borrow_mut().push(key);
            return Err(Stop::Pending);
        }
        Ok(raw_to_scalar(&cell.raw))
    }

    fn name(&self, sheet: usize, name: &str) -> Option<String> {
        self.book.defined_name(sheet, name)
    }

    fn date1904(&self) -> bool {
        self.book.date1904
    }

    fn poll(&self) -> Result<(), Stop> {
        if (self.stop)() { Err(Stop::Halt) } else { Ok(()) }
    }
}

/// Last used row and column, -1 when empty.
#[must_use]
pub fn used_area(m: &SheetModel) -> (i64, i64) {
    (i64::from(m.used_rows).saturating_sub(1), i64::from(m.used_cols).saturating_sub(1))
}

impl Pass<'_> {
    /// A result as a stored value: a blank is 0, and what is no finite number is `#NUM!`.
    fn stored(&self, v: Scalar) -> Raw {
        // A formula that gives nothing shows 0, and one without a finite number an error
        match v {
            Scalar::Blank => Raw::Number(0.0),
            Scalar::Num(n) if n.is_finite() => Raw::Number(n),
            Scalar::Num(_) => error(&NUM),
            Scalar::Bool(b) => Raw::Bool(b),
            Scalar::Err(e) => error(&e),
            // Many long texts together are bounded too
            Scalar::Text(t) => {
                self.text.set(self.text.get().saturating_add(t.len()));
                if self.text.get() > MAX_STORED_TEXT { error(&VALUE) } else { Raw::Text(t.as_ref().to_owned()) }
            }
        }
    }

    /// Starts a formula: marks it busy and parses it. `None` when it was met before or cannot be parsed; the cell
    /// then keeps its cached value.
    fn start(&self, key: Key, depth: u32) -> Result<Option<Frame>, Stop> {
        let (sheet, row, col) = key;
        // Finished or busy already: nothing to do
        if self.state.borrow().contains_key(&key) {
            return Ok(None);
        }
        let model = self.model(sheet).map(RefCell::borrow);
        let formula = model.as_ref().and_then(|m| m.rows.get(&row)?.get(&col)?.formula.as_deref());
        // Text that is no formula keeps its stored value
        let Some(node) = formula.and_then(|f| parse_formula(f).ok()) else {
            self.state.borrow_mut().insert(key, State::Done);
            return Ok(None);
        };
        self.state.borrow_mut().insert(key, State::Busy);
        // Now and then: is there still time?
        self.steps.set(self.steps.get().wrapping_add(1));
        if self.steps.get().is_multiple_of(1000) {
            self.poll()?;
        }
        Ok(Some(Frame { key, depth, node, deps: Vec::new().into_iter() }))
    }

    /// Calculates one formula and everything it reads.
    fn compute(&self, key: Key, now: CivilDateTime) -> Result<(), Stop> {
        // A stack of its own: formulas may depend on each other in long chains
        let mut stack: Vec<Frame> = self.start(key, 0)?.into_iter().collect();
        while let Some(frame) = stack.last_mut() {
            // First the cells it waits for, in the order it read them
            if let Some(dep) = frame.deps.next() {
                let depth = frame.depth.saturating_add(1);
                stack.extend(self.start(dep, depth)?);
                continue;
            }
            let ctx = Ctx::new(self, frame.key.0, (frame.key.1.into(), frame.key.2.into()), frame.depth, now);
            // Tried again from the start after its dependencies are there
            match outcome(&frame.node, &ctx) {
                Err(Stop::Pending) => frame.deps = self.pending.take().into_iter(),
                Err(Stop::Value(e)) => self.finish(frame.key, Outcome::One(Scalar::Err(e))),
                Err(Stop::Halt) => return Err(Stop::Halt),
                Ok(result) => self.finish(frame.key, result),
            }
            // A frame that has to wait stays
            if stack.last().is_some_and(|f| self.state.borrow().get(&f.key) == Some(&State::Done)) {
                stack.pop();
            }
        }
        Ok(())
    }

    /// Writes a result. A recalculated value replaces any stored display text.
    fn finish(&self, key: Key, result: Outcome) {
        self.state.borrow_mut().insert(key, State::Done);
        let (sheet, row, col) = key;
        let Some(model) = self.model(sheet) else { return };
        let mut model = model.borrow_mut();
        // The top-left value goes into the formula's own cell, the rest around it
        let (raw, grid) = match result {
            Outcome::One(v) => (self.stored(v), None),
            Outcome::Many(grid) if blocked(&model, row, col, &grid) => (error(&SPILL), None),
            Outcome::Many(grid) => {
                (self.stored(grid.first().and_then(|r| r.first()).cloned().unwrap_or_default()), Some(grid))
            }
        };
        // The new value replaces the display text stored with the old one
        let Some(cell) = model.rows.get_mut(&row).and_then(|r| r.get_mut(&col)) else { return };
        cell.raw = raw;
        cell.display = None;
        let style = cell.style;
        // The spilled cells take the format of the formula where they have none
        if let Some(grid) = grid {
            self.spill(&mut model, (row, col), style, &grid);
        }
    }

    /// Writes an array around its formula cell. Styled blanks keep their style.
    fn spill(&self, m: &mut SheetModel, (row, col): (u32, u32), style: u32, grid: &Grid2) {
        // Shorter rows are filled with blanks
        let width = grid.iter().map(Vec::len).max().unwrap_or(0);
        for (r, line) in (row..).zip(grid) {
            for (c, i) in (col..).zip(0..width) {
                // The formula cell itself is written already
                if (r, c) == (row, col) {
                    continue;
                }
                let style = m.rows.get(&r).and_then(|cells| cells.get(&c)).map_or(style, |cell| cell.style);
                let raw = self.stored(line.get(i).cloned().unwrap_or_default());
                m.set(r, c, Cell { raw, style, spilled: true, ..Cell::default() });
            }
        }
    }
}

fn error(e: &FErr) -> Raw {
    Raw::Error(e.0.clone().into_owned())
}

/// The value of a formula: an array, or a reference to several cells, spills.
fn outcome(node: &Node, ctx: &Ctx<'_>) -> Result<Outcome, Stop> {
    let v = evaluate(node, ctx)?;
    // One element is a value like any other
    let many = match &v {
        Value::Matrix(rows) => rows.len() > 1 || rows.first().is_some_and(|r| r.len() > 1),
        Value::Range(r) => r.r1 > r.r0 || r.c1 > r.c0,
        Value::One(_) => false,
    };
    // Several values spill into the cells around
    if many { cells(ctx, v).map(Outcome::Many) } else { scalar(ctx, v).map(Outcome::One) }
}

/// Whether an array does not fit: too large, past the edge of the grid, or over a cell with content of its own.
fn blocked(m: &SheetModel, row: u32, col: u32, grid: &Grid2) -> bool {
    let (rows, cols) = (grid.len(), grid.iter().map(Vec::len).max().unwrap_or(0));
    // One past the last row or column it needs
    let end = |from: u32, count: usize| u32::try_from(count).map_or(u32::MAX, |n| from.saturating_add(n));
    let (bottom, right) = (end(row, rows), end(col, cols));
    if rows.saturating_mul(cols) > MAX_SPILL || bottom > MAX_ROWS || right > MAX_COLS {
        return true;
    }
    // Cells of an earlier spill do not count
    m.rows.range(row..bottom).any(|(&r, cells)| {
        let content = |cell: &Cell| !cell.spilled && (cell.formula.is_some() || cell.raw != Raw::Blank);
        cells.range(col..right).any(|(&c, cell)| (r, c) != (row, col) && content(cell))
    })
}

/// Recalculates every formula of the workbook, or of one sheet, and stores the results as the cached values.
///
/// # Errors
/// [`EngineError::Cancelled`] when `stop` said so; what was calculated by then stays.
pub fn recalc_workbook(
    book: &mut Workbook,
    only: Option<usize>,
    now: CivilDateTime,
    stop: &dyn Fn() -> bool,
) -> Result<(), EngineError> {
    let sheets = book.take_models().into_iter().map(|m| m.map_or_else(OnceCell::new, |m| RefCell::new(m).into()));
    let pass = Pass {
        names: book.sheets.iter().map(|s| s.summary.name.to_lowercase()).collect(),
        sheets: sheets.collect(),
        book,
        // Nothing calculated yet
        state: RefCell::default(),
        pending: RefCell::default(),
        steps: Counter::new(0),
        text: Counter::new(0),
        stop,
    };
    let result = pass.run(only, now);
    // The sheets go back whatever the outcome
    let models = pass.sheets.into_iter().map(|slot| slot.into_inner().map(RefCell::into_inner)).collect();
    book.put_models(models);
    result.map_err(|_| EngineError::Cancelled)
}

impl Pass<'_> {
    /// Row by row, which keeps the wait short where a formula depends on the cells above it.
    fn run(&self, only: Option<usize>, now: CivilDateTime) -> Result<(), Stop> {
        let chosen = || (0..self.sheets.len()).filter(|i| only.is_none_or(|o| o == *i));
        // What an earlier pass spilled is cleared first, so this one starts from the file's own cells
        for sheet in chosen() {
            if let Some(model) = self.model(sheet) {
                model.borrow_mut().rows.values_mut().for_each(|row| row.retain(|_, cell| !cell.spilled));
            }
        }
        // Then every formula of the chosen sheets, row by row
        for sheet in chosen() {
            let Some(model) = self.model(sheet) else { continue };
            // Listed first, as calculating changes the cells
            let formulas: Vec<Key> = {
                let model = model.borrow();
                let with = |(r, cells): (&u32, &std::collections::BTreeMap<u32, Cell>)| {
                    let row = *r;
                    let found = cells.iter().filter(|(_, cell)| cell.formula.is_some());
                    found.map(|(c, _)| (sheet, row, *c)).collect::<Vec<_>>()
                };
                model.rows.iter().flat_map(with).collect()
            };
            for key in formulas {
                self.compute(key, now)?;
            }
        }
        Ok(())
    }
}
