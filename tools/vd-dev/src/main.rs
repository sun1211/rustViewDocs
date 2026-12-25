//! Developer CLI: what the engine reads and draws, without the app. It is never shipped.
//!
//!     vd-dev info <file> | text <file> | png <file> <index> <out.png> [scale] | sheet <file> [sheet] [rows]
//!            | find <file> <query> | bench <folder> [runs] | digest <folder>
//!
//! A password is read from `VIEWDOCS_PASSWORD`.
// Ported: $SRC tools/viewdocs-dev/{cli,png}.mjs

mod bench;
mod document;
mod output;

use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use vd_contracts::{Bitmap, CellRange, EngineError, SheetHandle};
use vd_formats::{LimitsProfile, limits_for};

use document::Document;

const USAGE: &str = "usage: vd-dev info|text|png|sheet|find <file> …";
/// Pages are drawn a little larger than on paper unless a scale is given.
const DEFAULT_SCALE: f64 = 1.5;
/// Rows that `sheet` prints unless told otherwise.
const DEFAULT_ROWS: u32 = 50;

/// How a command ends.
enum End {
    /// The text to print.
    Done(String),
    /// The words for a command that cannot be used like this.
    Misused(String),
}

type Outcome = Result<End, EngineError>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (text, code) = match run(&args) {
        Ok(End::Done(text)) => (text, 0),
        Ok(End::Misused(text)) => (text, 2),
        // The key of the message only: no path and nothing out of the document
        Err(error) => (output::error(&error), 1),
    };
    // Written as bytes: a closed pipe is not a crash
    if !text.is_empty() && writeln!(std::io::stdout(), "{text}").is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(code)
}

fn run(args: &[String]) -> Outcome {
    let arg = |index: usize| args.get(index).map(String::as_str).filter(|text| !text.is_empty());
    let (Some(command), Some(file)) = (arg(0), arg(1)) else { return Ok(End::Misused(USAGE.into())) };
    // These two take a folder of documents
    match command {
        "bench" => return bench::bench(Path::new(file), number(arg(2), bench::RUNS, "runs")?).map(End::Done),
        "digest" => return bench::digest(Path::new(file)).map(End::Done),
        _ => {}
    }
    // The file is opened first, so a damaged one is reported whatever the command is
    let document = document::open(Path::new(file), std::env::var("VIEWDOCS_PASSWORD").ok().as_deref())?;
    // The rest of the arguments depends on it
    match command {
        "info" => Ok(End::Done(output::info(&document)?)),
        "text" => text(&document),
        "png" => png(&document, arg(2), arg(3), arg(4)),
        "sheet" => sheet(&document, arg(2), arg(3)),
        "find" => Ok(End::Done(output::hits(&document.find(arg(2).unwrap_or_default())?)?)),
        _ => Ok(End::Misused(format!("unknown command {command}"))),
    }
}

/// A number from the command line; words that are none are an invalid argument.
fn number<T: std::str::FromStr>(text: Option<&str>, or: T, field: &str) -> Result<T, EngineError> {
    text.map_or(Ok(or), |text| text.parse().map_err(|_| EngineError::Validation { field: field.into() }))
}

/// The whole document, slide by slide, or the used cells of every sheet.
fn text(document: &Document) -> Outcome {
    let Document::Sheet(book) = document else { return Ok(End::Done(document.text())) };
    let sheets = (0_u32..).zip(book.sheets()).map(|(sheet, _)| cells(&**book, sheet, u32::MAX));
    Ok(End::Done(sheets.collect::<Result<Vec<_>, _>>()?.join("\n")))
}

/// The first rows of one sheet, separated by tabs.
fn sheet(document: &Document, index: Option<&str>, rows: Option<&str>) -> Outcome {
    let Document::Sheet(book) = document else {
        return Ok(End::Misused("sheet applies to spreadsheets".into()));
    };
    // Counted from 0
    let index = number(index, 0, "sheet")?;
    Ok(End::Done(cells(&**book, index, number(rows, DEFAULT_ROWS, "rows")?)?))
}

/// The used cells of a sheet, at most `rows` rows, as they are copied to the clipboard.
fn cells(book: &dyn SheetHandle, sheet: u32, rows: u32) -> Result<String, EngineError> {
    let used = book.geometry(sheet)?;
    // An empty sheet counts as one empty cell
    let (last_row, last_col) = (rows.min(used.used_rows.max(1)).saturating_sub(1), used.used_cols.saturating_sub(1));
    let range = CellRange { first_row: 0, first_col: 0, last_row, last_col };
    // More cells than the app would ask for at once are refused, not cut off
    let (wanted, max) =
        ((u64::from(last_row) + 1) * (u64::from(last_col) + 1), limits_for(LimitsProfile::Desktop).max_cell_window);
    if wanted > max {
        return Err(EngineError::Limit { limit: "maxCellWindow".into(), value: Some(wanted), max: Some(max) });
    }
    Ok(vd_grid_view::copy::to_tsv(&book.window(sheet, range)?, range))
}

/// One page or slide as a picture.
fn png(document: &Document, index: Option<&str>, out: Option<&str>, scale: Option<&str>) -> Outcome {
    let (index, scale) = (number(index, 0, "index")?, number(scale, DEFAULT_SCALE, "scale")?);
    // A sheet has no picture
    let Some(bitmap) = document.render(index, scale)? else {
        return Ok(End::Misused("png renders pages and slides".into()));
    };
    // Nothing is printed when it worked
    write_png(Path::new(out.unwrap_or("out.png")), &bitmap)
        .map(|()| End::Done(String::new()))
        .map_err(|error| EngineError::Storage { message: error.to_string() })
}

/// 8-bit RGBA, not interlaced.
fn write_png(path: &Path, bitmap: &Bitmap) -> Result<(), png::EncodingError> {
    let file = BufWriter::new(std::fs::File::create(path)?);
    // As the pictures of the oracle
    let mut encoder = png::Encoder::new(file, bitmap.width, bitmap.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // `finish` reports a failed write that dropping the writer would hide
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&bitmap.rgba)?;
    writer.finish()
}
