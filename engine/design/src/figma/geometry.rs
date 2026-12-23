//! Geometry blobs of a Figma file: the outline of every shape and glyph, as path commands. A blob is a run of commands,
//! each one byte (0 close, 1 move, 2 line, 3 quadratic, 4 cubic) followed by its points as little-endian f32 pairs.
// Ported: $SRC packages/engine-ts/src/design/figma/geometry.ts
// Engine: $FIGCRAFT format (fig/map/layer: svg_path, MAX_COMMANDS)

use std::sync::Arc;

use vd_engine_pdf::geometry::PdfPath;

use super::kiwi::Value;
use super::values::{num, str_of};
use crate::model::DPath;

/// Most commands read from one blob.
pub(crate) const MAX_COMMANDS: usize = 200_000;
/// Most outline entries of one node.
const MAX_OUTLINES: usize = 256;

/// The next `n` coordinates; `None` when the blob is too short or one is not finite.
fn points(rest: &mut &[u8], n: usize) -> Option<[f64; 6]> {
    // Unused slots stay zero
    let mut p = [0.0; 6];
    for slot in p.iter_mut().take(n) {
        let (head, tail) = rest.split_first_chunk::<4>()?;
        let x = f32::from_le_bytes(*head);
        // A coordinate that is not a number spoils the whole path
        if !x.is_finite() {
            return None;
        }
        *slot = f64::from(x);
        *rest = tail;
    }
    Some(p)
}

/// The path of a geometry blob, or `None` when it is damaged. A close with no open subpath is ignored.
pub(crate) fn path_from_blob(blob: &[u8]) -> Option<PdfPath> {
    let mut out = PdfPath::default();
    let mut rest = blob;
    let (mut count, mut cx, mut cy, mut open) = (0usize, 0.0, 0.0, false);
    while let Some((&cmd, tail)) = rest.split_first() {
        // 1. The command and its points, read within bounds
        count = count.saturating_add(1);
        rest = tail;
        let pairs = *[0usize, 1, 1, 2, 3].get(usize::from(cmd)).filter(|_| count <= MAX_COMMANDS)?;
        let p = points(&mut rest, pairs.saturating_mul(2))?;
        // 2. The verb: quadratics are raised to cubics
        // A close needs an open subpath
        if cmd == 0 {
            if open {
                out.close();
                open = false;
            }
            continue;
        }
        // A move opens one
        if cmd == 1 {
            out.move_to(p[0], p[1]);
            (cx, cy, open) = (p[0], p[1], true);
            continue;
        }
        // A drawing command without a move starts where the last one ended
        if !open {
            out.move_to(cx, cy);
            open = true;
        }
        // Lines and cubics as they are
        match cmd {
            2 => {
                out.line_to(p[0], p[1]);
                (cx, cy) = (p[0], p[1]);
            }
            3 => {
                let [qx, qy, x, y, ..] = p;
                let third = 2.0 / 3.0;
                let (ax, ay) = (cx + third * (qx - cx), cy + third * (qy - cy));
                out.curve_to(ax, ay, x + third * (qx - x), y + third * (qy - y), x, y);
                (cx, cy) = (x, y);
            }
            _ => {
                out.curve_to(p[0], p[1], p[2], p[3], p[4], p[5]);
                (cx, cy) = (p[4], p[5]);
            }
        }
    }
    Some(out)
}

/// The stored outlines of a node: one per entry with a readable, non-empty blob, each with its winding rule.
pub(crate) fn outlines_of(list: &[Value], mut blob: impl FnMut(f64) -> Option<Arc<PdfPath>>) -> Vec<DPath> {
    // Entries without a usable blob are dropped
    let entry = |e: &Value| {
        let path = blob(num(e.get("commandsBlob"), -1.0)).filter(|p| !p.is_empty())?;
        Some(DPath { path, even_odd: str_of(e.get("windingRule"), "NONZERO") == "ODD" })
    };
    list.iter().take(MAX_OUTLINES).filter_map(entry).collect()
}
