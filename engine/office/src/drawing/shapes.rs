//! Preset geometry as polygons and paths (`$SRC` `slides/shapes.ts`).

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::LazyLock;

use vd_engine_base::js;

/// A point of a preset, normalised to the shape's box.
pub type Pt = [f64; 2];

/// A star of `points` points with its inner radius as a fraction of the outer one.
fn star(points: u32, inner: f64) -> Vec<Pt> {
    (0..points.saturating_mul(2))
        .map(|i| {
            // Outer and inner radius alternate, starting at the top
            let r = if i % 2 == 0 { 0.5 } else { 0.5 * inner };
            // Half a point further round each time
            let a = -PI / 2.0 + (f64::from(i) * PI) / f64::from(points);
            [0.5 + r * js::cos(a), 0.5 + r * js::sin(a)]
        })
        .collect()
}

fn regular(sides: u32) -> Vec<Pt> {
    (0..sides)
        .map(|i| {
            // The first corner is at the top
            let a = -PI / 2.0 + (f64::from(i) * 2.0 * PI) / f64::from(sides);
            [0.5 + 0.5 * js::cos(a), 0.5 + 0.5 * js::sin(a)]
        })
        .collect()
}

/// Presets given point by point.
const FIXED: &[(&str, &[Pt])] = &[
    ("triangle", &[[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ("rtTriangle", &[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]]),
    ("diamond", &[[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]),
    ("flowChartDecision", &[[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]),
    ("parallelogram", &[[0.25, 0.0], [1.0, 0.0], [0.75, 1.0], [0.0, 1.0]]),
    ("flowChartData", &[[0.2, 0.0], [1.0, 0.0], [0.8, 1.0], [0.0, 1.0]]),
    ("trapezoid", &[[0.2, 0.0], [0.8, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ("hexagon", &[[0.25, 0.0], [0.75, 0.0], [1.0, 0.5], [0.75, 1.0], [0.25, 1.0], [0.0, 0.5]]),
    ("octagon", &[[0.3, 0.0], [0.7, 0.0], [1.0, 0.3], [1.0, 0.7], [0.7, 1.0], [0.3, 1.0], [0.0, 0.7], [0.0, 0.3]]),
    ("homePlate", &[[0.0, 0.0], [0.75, 0.0], [1.0, 0.5], [0.75, 1.0], [0.0, 1.0]]),
    ("chevron", &[[0.0, 0.0], [0.7, 0.0], [1.0, 0.5], [0.7, 1.0], [0.0, 1.0], [0.3, 0.5]]),
    ("rightArrow", &[[0.0, 0.3], [0.6, 0.3], [0.6, 0.0], [1.0, 0.5], [0.6, 1.0], [0.6, 0.7], [0.0, 0.7]]),
    ("leftArrow", &[[1.0, 0.3], [0.4, 0.3], [0.4, 0.0], [0.0, 0.5], [0.4, 1.0], [0.4, 0.7], [1.0, 0.7]]),
    ("upArrow", &[[0.3, 1.0], [0.3, 0.4], [0.0, 0.4], [0.5, 0.0], [1.0, 0.4], [0.7, 0.4], [0.7, 1.0]]),
    ("downArrow", &[[0.3, 0.0], [0.3, 0.6], [0.0, 0.6], [0.5, 1.0], [1.0, 0.6], [0.7, 0.6], [0.7, 0.0]]),
    (
        "plus",
        &[
            [0.35, 0.0],
            [0.65, 0.0],
            [0.65, 0.35],
            [1.0, 0.35],
            [1.0, 0.65],
            [0.65, 0.65],
            [0.65, 1.0],
            [0.35, 1.0],
            [0.35, 0.65],
            [0.0, 0.65],
            [0.0, 0.35],
            [0.35, 0.35],
        ],
    ),
    (
        "mathPlus",
        &[
            [0.35, 0.0],
            [0.65, 0.0],
            [0.65, 0.35],
            [1.0, 0.35],
            [1.0, 0.65],
            [0.65, 0.65],
            [0.65, 1.0],
            [0.35, 1.0],
            [0.35, 0.65],
            [0.0, 0.65],
            [0.0, 0.35],
            [0.35, 0.35],
        ],
    ),
    ("flowChartMerge", &[[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]),
    ("flowChartOfflineStorage", &[[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]),
    ("flowChartExtract", &[[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ("flowChartManualInput", &[[0.0, 0.2], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ("flowChartManualOperation", &[[0.0, 0.0], [1.0, 0.0], [0.8, 1.0], [0.2, 1.0]]),
    ("flowChartPreparation", &[[0.2, 0.0], [0.8, 0.0], [1.0, 0.5], [0.8, 1.0], [0.2, 1.0], [0.0, 0.5]]),
    ("flowChartPunchedCard", &[[0.2, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.2]]),
    ("flowChartSort", &[[0.5, 0.0], [1.0, 0.5], [0.5, 1.0], [0.0, 0.5]]),
    ("flowChartCollate", &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]),
    ("flowChartDocument", &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.83], [0.75, 0.75], [0.5, 0.83], [0.25, 0.92], [0.0, 0.83]]),
    (
        "flowChartMultidocument",
        &[
            [0.1, 0.0],
            [1.0, 0.0],
            [1.0, 0.75],
            [0.75, 0.7],
            [0.5, 0.78],
            [0.25, 0.86],
            [0.0, 0.78],
            [0.0, 0.1],
            [0.1, 0.1],
        ],
    ),
    (
        "flowChartDelay",
        &[
            [0.0, 0.0],
            [0.5, 0.0],
            [0.8, 0.07],
            [0.97, 0.3],
            [1.0, 0.5],
            [0.97, 0.7],
            [0.8, 0.93],
            [0.5, 1.0],
            [0.0, 1.0],
        ],
    ),
    ("flowChartDisplay", &[[0.17, 0.0], [0.83, 0.0], [1.0, 0.5], [0.83, 1.0], [0.17, 1.0], [0.0, 0.5]]),
    ("snip1Rect", &[[0.0, 0.0], [0.83, 0.0], [1.0, 0.17], [1.0, 1.0], [0.0, 1.0]]),
    ("snip2SameRect", &[[0.17, 0.0], [0.83, 0.0], [1.0, 0.17], [1.0, 1.0], [0.0, 1.0], [0.0, 0.17]]),
    ("snip2DiagRect", &[[0.0, 0.0], [0.83, 0.0], [1.0, 0.17], [1.0, 1.0], [0.17, 1.0], [0.0, 0.83]]),
    ("snipRoundRect", &[[0.1, 0.0], [0.83, 0.0], [1.0, 0.17], [1.0, 1.0], [0.0, 1.0], [0.0, 0.1]]),
    ("foldedCorner", &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.83], [0.83, 1.0], [0.0, 1.0]]),
    ("plaque", &[[0.1, 0.0], [0.9, 0.0], [1.0, 0.1], [1.0, 0.9], [0.9, 1.0], [0.1, 1.0], [0.0, 0.9], [0.0, 0.1]]),
    (
        "leftRightArrow",
        &[
            [0.0, 0.5],
            [0.2, 0.0],
            [0.2, 0.25],
            [0.8, 0.25],
            [0.8, 0.0],
            [1.0, 0.5],
            [0.8, 1.0],
            [0.8, 0.75],
            [0.2, 0.75],
            [0.2, 1.0],
        ],
    ),
    (
        "upDownArrow",
        &[
            [0.5, 0.0],
            [1.0, 0.2],
            [0.75, 0.2],
            [0.75, 0.8],
            [1.0, 0.8],
            [0.5, 1.0],
            [0.0, 0.8],
            [0.25, 0.8],
            [0.25, 0.2],
            [0.0, 0.2],
        ],
    ),
    (
        "quadArrow",
        &[
            [0.5, 0.0],
            [0.65, 0.15],
            [0.57, 0.15],
            [0.57, 0.43],
            [0.85, 0.43],
            [0.85, 0.35],
            [1.0, 0.5],
            [0.85, 0.65],
            [0.85, 0.57],
            [0.57, 0.57],
            [0.57, 0.85],
            [0.65, 0.85],
            [0.5, 1.0],
            [0.35, 0.85],
            [0.43, 0.85],
            [0.43, 0.57],
            [0.15, 0.57],
            [0.15, 0.65],
            [0.0, 0.5],
            [0.15, 0.35],
            [0.15, 0.43],
            [0.43, 0.43],
            [0.43, 0.15],
            [0.35, 0.15],
        ],
    ),
    (
        "notchedRightArrow",
        &[[0.0, 0.3], [0.6, 0.3], [0.6, 0.0], [1.0, 0.5], [0.6, 1.0], [0.6, 0.7], [0.0, 0.7], [0.12, 0.5]],
    ),
    ("stripedRightArrow", &[[0.12, 0.3], [0.6, 0.3], [0.6, 0.0], [1.0, 0.5], [0.6, 1.0], [0.6, 0.7], [0.12, 0.7]]),
    (
        "rightArrowCallout",
        &[
            [0.0, 0.0],
            [0.65, 0.0],
            [0.65, 0.35],
            [0.8, 0.35],
            [0.8, 0.2],
            [1.0, 0.5],
            [0.8, 0.8],
            [0.8, 0.65],
            [0.65, 0.65],
            [0.65, 1.0],
            [0.0, 1.0],
        ],
    ),
    ("wedgeRectCallout", &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.75], [0.4, 0.75], [0.2, 1.0], [0.25, 0.75], [0.0, 0.75]]),
    (
        "wedgeRoundRectCallout",
        &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.75], [0.4, 0.75], [0.2, 1.0], [0.25, 0.75], [0.0, 0.75]],
    ),
    (
        "lightningBolt",
        &[
            [0.39, 0.0],
            [0.62, 0.3],
            [0.53, 0.35],
            [0.83, 0.62],
            [0.72, 0.67],
            [1.0, 1.0],
            [0.48, 0.73],
            [0.6, 0.68],
            [0.18, 0.42],
            [0.3, 0.38],
            [0.0, 0.18],
        ],
    ),
    (
        "heart",
        &[
            [0.5, 0.25],
            [0.65, 0.05],
            [0.85, 0.02],
            [1.0, 0.18],
            [0.98, 0.42],
            [0.5, 1.0],
            [0.02, 0.42],
            [0.0, 0.18],
            [0.15, 0.02],
            [0.35, 0.05],
        ],
    ),
    (
        "irregularSeal1",
        &[
            [0.5, 0.0],
            [0.62, 0.25],
            [0.88, 0.12],
            [0.8, 0.38],
            [1.0, 0.5],
            [0.8, 0.62],
            [0.92, 0.9],
            [0.62, 0.78],
            [0.5, 1.0],
            [0.38, 0.78],
            [0.1, 0.9],
            [0.2, 0.62],
            [0.0, 0.5],
            [0.2, 0.38],
            [0.12, 0.12],
            [0.38, 0.25],
        ],
    ),
    (
        "irregularSeal2",
        &[
            [0.45, 0.0],
            [0.6, 0.22],
            [0.9, 0.08],
            [0.78, 0.35],
            [1.0, 0.45],
            [0.8, 0.6],
            [0.95, 0.9],
            [0.62, 0.78],
            [0.48, 1.0],
            [0.35, 0.8],
            [0.05, 0.92],
            [0.18, 0.62],
            [0.0, 0.48],
            [0.2, 0.35],
            [0.08, 0.1],
            [0.32, 0.22],
        ],
    ),
    ("halfFrame", &[[0.0, 0.0], [1.0, 0.0], [0.75, 0.25], [0.25, 0.25], [0.25, 0.75], [0.0, 1.0]]),
    ("corner", &[[0.0, 0.0], [0.3, 0.0], [0.3, 0.7], [1.0, 0.7], [1.0, 1.0], [0.0, 1.0]]),
    ("diagStripe", &[[0.0, 0.5], [0.5, 0.0], [1.0, 0.0], [0.0, 1.0]]),
    ("triangleUp", &[[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]]),
];

static PRESETS: LazyLock<HashMap<&'static str, Vec<Pt>>> = LazyLock::new(|| {
    let mut map: HashMap<_, _> = FIXED.iter().map(|&(name, points)| (name, points.to_vec())).collect();
    // Stars and regular polygons are computed
    map.extend([
        ("pentagon", regular(5)),
        ("star4", star(4, 0.4)),
        ("star5", star(5, 0.4)),
        ("star6", star(6, 0.5)),
        ("star7", star(7, 0.55)),
        ("star8", star(8, 0.7)),
        ("star10", star(10, 0.75)),
        ("star12", star(12, 0.75)),
        ("star16", star(16, 0.8)),
        ("star24", star(24, 0.85)),
        ("star32", star(32, 0.88)),
        ("heptagon", regular(7)),
        ("decagon", regular(10)),
        ("dodecagon", regular(12)),
    ]);
    map
});

/// The polygon of a preset.
#[must_use]
pub fn polygon(name: &str) -> Option<&'static [Pt]> {
    PRESETS.get(name).map(Vec::as_slice)
}

/// The names of every polygon preset, in no particular order.
pub fn polygon_names() -> impl Iterator<Item = &'static str> {
    PRESETS.keys().copied()
}

/// Whether a preset is drawn as a straight line.
#[must_use]
pub fn is_line(name: &str) -> bool {
    matches!(name, "line" | "straightConnector1" | "bentConnector2" | "bentConnector3" | "curvedConnector3")
}

/// Whether a preset is drawn as a rounded rectangle.
#[must_use]
pub fn is_round(name: &str) -> bool {
    // These share the rounded-rectangle outline; their other details are not drawn
    // The terminator is handled by its own radius
    matches!(
        name,
        "roundRect"
            | "flowChartTerminator"
            | "round1Rect"
            | "round2SameRect"
            | "round2DiagRect"
            | "flowChartAlternateProcess"
            | "bevel"
            | "frame"
            | "flowChartPredefinedProcess"
            | "flowChartInternalStorage"
    )
}

/// Whether a preset is drawn as an ellipse.
#[must_use]
pub fn is_ellipse(name: &str) -> bool {
    // Presets whose outline is close to an ellipse
    // Their inner detail is not drawn
    // Anything not listed here or above falls back to a rectangle
    matches!(
        name,
        "ellipse"
            | "flowChartConnector"
            | "donut"
            | "flowChartOr"
            | "flowChartSummingJunction"
            | "wedgeEllipseCallout"
            | "cloudCallout"
            | "cloud"
            | "teardrop"
            | "pie"
            | "chord"
            | "blockArc"
            | "smileyFace"
            | "noSmoking"
            | "can"
            | "flowChartMagneticDisk"
            | "flowChartMagneticDrum"
            | "moon"
            | "sun"
    )
}

/// Two decimals, as the path data is written.
pub(crate) fn coord(n: f64) -> String {
    js::number_to_string(js::round(n * 100.0) / 100.0)
}

/// How a shape sits: its box, turn in degrees and flips.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// A polygon placed in its box, flipped, then turned about the centre.
#[must_use]
pub fn poly_path(points: &[Pt], at: &Placement) -> String {
    // The turn is about the box centre, after flipping
    let (cx, cy) = (at.x + at.w / 2.0, at.y + at.h / 2.0);
    let r = (at.rot * PI) / 180.0;
    let (cos, sin) = (js::cos(r), js::sin(r));
    let mut out = String::new();
    // Normalised points scaled into the box
    for (i, &[u, v]) in points.iter().enumerate() {
        let mut px = at.x + if at.flip_h { 1.0 - u } else { u } * at.w;
        let mut py = at.y + if at.flip_v { 1.0 - v } else { v } * at.h;
        // Turn about the centre
        if at.rot != 0.0 {
            let (dx, dy) = (px - cx, py - cy);
            px = cx + dx * cos - dy * sin;
            py = cy + dx * sin + dy * cos;
        }
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{}{} {}", if i == 0 { "M" } else { "L" }, coord(px), coord(py)));
    }
    out.push_str(" Z");
    out
}

/// An ellipse as two arcs; one arc cannot draw a full circle.
#[must_use]
pub fn ellipse_path(x: f64, y: f64, w: f64, h: f64) -> String {
    // From the left end to the right end and back
    let (rx, ry) = (w / 2.0, h / 2.0);
    let (cx, cy) = (x + rx, y + ry);
    let (left, right, cy, rx, ry) = (coord(cx - rx), coord(cx + rx), coord(cy), coord(rx), coord(ry));
    format!("M{left} {cy} A{rx} {ry} 0 1 0 {right} {cy} A{rx} {ry} 0 1 0 {left} {cy} Z")
}
