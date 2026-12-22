//! PDF fonts (ISO 32000-2 §9): simple fonts (Type 1, `MMType1`, `TrueType`), Type 0 composite fonts with CID-keyed
//! descendants, and Type 3 fonts. A loaded font splits a string into glyphs (code, CID, width, Unicode) and gives each
//! glyph's outline as a path in em units. Fonts that are not embedded are drawn with the metric-compatible pack, their
//! glyphs stretched to the PDF's widths.
// Ported: $SRC packages/engine-ts/src/pdf/font/font.ts
// Engine: hayro-interpret font/{mod,cid,true_type,type1,type3,standard_font,blob}.rs

pub mod cff;
pub mod cmap;
pub mod encodings;
mod load;
pub mod type1;

pub use load::{PdfFont, PdfGlyph, Type3Info, VerticalMetrics, load_font, outline_to_path};

use crate::geometry::{PdfPath, Verb};

/// Appends `source`, moved by (dx, dy), to `path`.
fn append_path(path: &mut PdfPath, source: &PdfPath, dx: f64, dy: f64) {
    let mut points = source.coords().as_chunks::<2>().0.iter();
    // Verbs and points were pushed together, so the points never run out early
    let mut next = || points.next().map_or((dx, dy), |&[x, y]| (x + dx, y + dy));
    // Replay each verb with its points moved
    for verb in source.verbs() {
        match verb {
            Verb::Move => {
                let (x, y) = next();
                path.move_to(x, y);
            }
            Verb::Line => {
                let (x, y) = next();
                path.line_to(x, y);
            }
            // A cubic takes three points
            Verb::Curve => {
                let ((x1, y1), (x2, y2), (x3, y3)) = (next(), next(), next());
                path.curve_to(x1, y1, x2, y2, x3, y3);
            }
            Verb::Close => path.close(),
        }
    }
}
