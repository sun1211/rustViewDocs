//! Animation timeline (`$SRC` `slides/anim.ts`): the state of every animated shape at a click step and a time.
//! Preset ids follow PowerPoint (`presetID`), options come from `presetSubtype` or the effect filter.

use std::collections::HashMap;
use std::f64::consts::PI;

use vd_engine_base::js;
use vd_engine_base::scene::{BoxPt, MaskKind, ShapeMask, ShapeState, Tint, TintOp, TintParts};

use super::deck::{ClickGroup, Effect, EffectClass};
use super::motion::{motion_at, parse_motion_path};

/// Most colour tints kept on one shape (each later effect adds one).
const MAX_TINTS: usize = 16;
/// Target of a colour emphasis without its own colour.
const DEFAULT_EMPHASIS_COLOR: &str = "#c00000";
/// Emphases whose final state stays: spin, grow and shrink, transparency and the colour changes.
const PERSISTS: [f64; 11] = [8.0, 6.0, 9.0, 1.0, 3.0, 7.0, 19.0, 21.0, 24.0, 25.0, 30.0];

/// Fully visible, untransformed.
fn shown() -> ShapeState {
    // Identity: nothing moved, nothing hidden
    ShapeState {
        visible: true,
        opacity: 1.0,
        dx: 0.0,
        dy: 0.0,
        sx: 1.0,
        // Unscaled, unclipped, unmasked and untinted
        sy: 1.0,
        rotate: 0.0,
        clip: None,
        mask: None,
        shape_box: None,
        tints: Vec::new(),
    }
}

/// Not drawn at all.
fn hidden() -> ShapeState {
    ShapeState { visible: false, opacity: 0.0, ..shown() }
}

/// Slide size and the shape's own box, which several effects move relative to.
#[derive(Clone, Copy)]
struct Geometry {
    slide_w: f64,
    slide_h: f64,
    area: BoxPt,
}

fn is(value: f64, any: &[f64]) -> bool {
    any.contains(&value)
}

/// Direction bits of a subtype (1 top, 2 right, 4 bottom, 8 left).
#[derive(Clone, Copy)]
struct Direction {
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
}

/// The sides a subtype names; the bottom when it names none.
fn direction(subtype: f64) -> Direction {
    // Combined bits give the diagonals
    let bits = js::to_u32(subtype);
    let left = bits & 8 != 0;
    let right = !left && bits & 2 != 0;
    let top = bits & 1 != 0;
    let bottom = !top && (bits & 4 != 0 || !(left || right));
    Direction { left, right, top, bottom }
}

/// The "in" variants of the shape, box, zoom and split effects.
fn is_in(subtype: f64) -> bool {
    is(subtype, &[16.0, 21.0, 26.0])
}

/// The bounce of the Bounce entrance: four parabolic arcs of falling height.
fn bounce_out(p: f64) -> f64 {
    // Each arc has its own shift and height
    let (n, d) = (7.5625, 2.75);
    let (shift, lift) = if p < 1.0 / d {
        (0.0, 0.0)
    } else if p < 2.0 / d {
        (1.5, 0.75)
    } else if p < 2.5 / d {
        // The curve is a parabola about the shift
        (2.25, 0.9375)
    } else {
        (2.625, 0.984_375)
    };
    let q = p - shift / d;
    n * q * q + lift
}

fn masked(kind: MaskKind, frac: f64, vertical: bool, inward: bool, spokes: Option<u32>) -> ShapeState {
    ShapeState { mask: Some(ShapeMask { kind, frac, inward, vertical, spokes }), ..shown() }
}

fn clipped(clip: [f64; 4]) -> ShapeState {
    ShapeState { clip: Some(clip), ..shown() }
}

/// The reveals: clips and masks. `None` when the preset is not one of them.
fn reveal(e: &Effect, p: f64, g: Geometry) -> Option<ShapeState> {
    // Blinds, checkerboard and random bars turn by subtype 5
    let q = 1.0 - p;
    let BoxPt { w, h, .. } = g.area;
    let subtype = e.subtype;
    let state = if e.preset == 16.0 {
        // Split: 21/42 horizontal in/out, 26/37 vertical in/out
        masked(MaskKind::Split, p, is(subtype, &[26.0, 37.0]), is_in(subtype), None)
    } else if e.preset == 22.0 {
        // Wipe from the named edge
        let o = direction(subtype);
        let only = |a: bool, b: bool| a && !b;
        clipped(if only(o.left, o.top || o.bottom) {
            [0.0, 0.0, p, 1.0]
        } else if only(o.top, o.left || o.right) {
            [0.0, 0.0, 1.0, p]
        } else if only(o.right, o.top || o.bottom) {
            [q, 0.0, 1.0, 1.0]
        } else {
            [0.0, q, 1.0, 1.0]
        })
    } else if is(e.preset, &[6.0, 4.0, 8.0, 13.0]) {
        // Shape (the filter names it), box, diamond, plus
        let f = e.filter.as_deref().unwrap_or_default().to_lowercase();
        let kind = if e.preset == 4.0 || f.starts_with("box") {
            MaskKind::Box
        } else if e.preset == 8.0 || f.starts_with("diamond") {
            // Wheel spokes stay between 1 and 8
            MaskKind::Diamond
        } else if e.preset == 13.0 || f.starts_with("plus") {
            MaskKind::Plus
        } else {
            MaskKind::Circle
        };
        masked(kind, p, false, is_in(subtype) || f.contains("(in)"), None)
    } else if e.preset == 21.0 {
        let spokes = if subtype == 0.0 { 1.0 } else { subtype.clamp(1.0, 8.0) };
        masked(MaskKind::Wheel, p, false, false, Some(js::to_u32(spokes)))
    } else if e.preset == 20.0 {
        masked(MaskKind::Wedge, p, false, false, None)
    } else if is(e.preset, &[3.0, 5.0, 14.0]) {
        let kind = match () {
            () if e.preset == 3.0 => MaskKind::Blinds,
            () if e.preset == 5.0 => MaskKind::Checker,
            () => MaskKind::Bars,
        };
        masked(kind, p, subtype == 5.0, false, None)
    } else if e.preset == 9.0 {
        // Dissolve needs no direction
        masked(MaskKind::Dissolve, p, false, false, None)
    } else if e.preset == 18.0 {
        // Strips: a corner reveal growing towards the named diagonal
        clipped(match () {
            () if subtype == 3.0 => [0.0, q, p, 1.0],
            () if subtype == 12.0 => [q, 0.0, 1.0, p],
            () if subtype == 6.0 => [0.0, 0.0, p, p],
            () => [q, q, 1.0, 1.0],
        })
    } else if e.preset == 12.0 {
        // Peek in: slides in from the edge, clipped to where it ends
        let o = direction(subtype);
        let only = |a: bool, b: bool| a && !b;
        if only(o.left, o.top || o.bottom) {
            ShapeState { dx: -w * q, ..clipped([q, 0.0, 1.0, 1.0]) }
        } else if only(o.right, o.top || o.bottom) {
            ShapeState { dx: w * q, ..clipped([0.0, 0.0, p, 1.0]) }
        } else if only(o.top, o.left || o.right) {
            ShapeState { dy: -h * q, ..clipped([0.0, q, 1.0, 1.0]) }
        } else {
            ShapeState { dy: h * q, ..clipped([0.0, 0.0, 1.0, p]) }
        }
    } else {
        return None;
    };
    Some(state)
}

/// The state while an entrance plays at progress `p`. Exits call this with `1 − p` and `exit` set.
fn entrance(e: &Effect, p: f64, g: Geometry, exit: bool) -> ShapeState {
    if p <= 0.0 {
        return hidden();
    }
    // Appear, or done
    if p >= 1.0 || e.preset == 1.0 {
        return shown();
    }
    if let Some(state) = reveal(e, p, g) {
        return state;
    }
    let q = 1.0 - p;
    let BoxPt { x, y, w, h } = g.area;
    let preset = e.preset;
    if preset == 2.0 {
        // Fly in from the named edges, starting just off the slide, settling softly
        let (o, k) = (direction(e.subtype), q * q);
        let dx = if o.left {
            -(x + w) * k
        } else if o.right {
            (g.slide_w - x) * k
        } else {
            0.0
        };
        let dy = if o.top {
            -(y + h) * k
        } else if o.bottom {
            (g.slide_h - y) * k
        } else {
            0.0
        };
        ShapeState { dx, dy, ..shown() }
    } else if is(preset, &[42.0, 47.0, 37.0]) {
        // Float in and rise up: a short slide and a fade
        let down = preset == 47.0 || e.subtype == 4.0;
        let way = if down { -1.0 } else { 1.0 } * if exit { -1.0 } else { 1.0 };
        ShapeState { dy: way * 0.1 * g.slide_h * q, opacity: p, ..shown() }
    } else if preset == 31.0 {
        // Grow and turn
        ShapeState { sx: p, sy: p, rotate: -90.0 * q, opacity: p, ..shown() }
    } else if is(preset, &[23.0, 53.0]) {
        // Zoom: "in" grows from nothing, "out" shrinks from four times the size
        let s = if e.subtype == 32.0 { 1.0 + 3.0 * q } else { p };
        ShapeState { sx: s, sy: s, opacity: p, ..shown() }
    } else if preset == 45.0 {
        // Swivel: spins about an axis while it fades in
        let s = p * js::cos(q * 2.5 * PI);
        let (sx, sy) = if e.subtype == 5.0 { (1.0, s) } else { (s, 1.0) };
        ShapeState { sx, sy, opacity: p, ..shown() }
    } else if preset == 26.0 {
        let dy = -(0.25 * g.slide_h) * (1.0 - bounce_out(p));
        ShapeState { dy, dx: -0.1 * g.slide_w * q, opacity: (p * 4.0).min(1.0), ..shown() }
    } else if preset == 55.0 {
        ShapeState { sx: 0.3 + 0.7 * p, opacity: p, ..shown() }
    } else if preset == 17.0 {
        ShapeState { sx: p, ..shown() }
    } else if preset == 49.0 {
        let s = 0.5 + 0.5 * p;
        ShapeState { rotate: 360.0 * q, sx: s, sy: s, opacity: p, ..shown() }
    } else {
        // Fade (10) and every other entrance
        ShapeState { opacity: p, ..shown() }
    }
}

/// The state during an emphasis at progress `p`.
fn emphasis(e: &Effect, p: f64, g: Geometry, color: Option<String>) -> ShapeState {
    // Colour changes mix towards the target
    let k = p.clamp(0.0, 1.0);
    // Rises and falls over the effect, for the flashing emphases
    let bump = js::sin(k * PI);
    let to = color.unwrap_or_else(|| DEFAULT_EMPHASIS_COLOR.to_owned());
    let tinted =
        |op, color: Option<String>, f, parts| ShapeState { tints: vec![Tint { op, color, f, parts }], ..shown() };
    let amount = |fallback: f64| e.amount.unwrap_or(fallback);
    let preset = e.preset;
    let scaled = |s: f64| ShapeState { sx: s, sy: s, ..shown() };
    if is(preset, &[1.0, 19.0]) {
        tinted(TintOp::To, Some(to), k, TintParts::Fill)
    } else if preset == 3.0 {
        tinted(TintOp::To, Some(to), k, TintParts::Text)
    } else if preset == 7.0 {
        tinted(TintOp::To, Some(to), k, TintParts::Line)
    } else if preset == 27.0 {
        tinted(TintOp::To, Some(to), bump, TintParts::Fill)
    } else if preset == 21.0 {
        tinted(TintOp::Invert, None, k, TintParts::All)
    } else if preset == 24.0 {
        tinted(TintOp::To, Some("#000000".to_owned()), 0.4 * k, TintParts::All)
    } else if preset == 30.0 {
        tinted(TintOp::To, Some("#ffffff".to_owned()), 0.4 * k, TintParts::All)
    } else if preset == 25.0 {
        tinted(TintOp::Gray, None, k, TintParts::All)
    } else if preset == 8.0 {
        // Spin
        let way = if e.subtype == 2.0 { -1.0 } else { 1.0 };
        ShapeState { rotate: way * amount(360.0).clamp(-36_000.0, 36_000.0) * k, ..shown() }
    } else if preset == 6.0 {
        // Grow and shrink, both axes unless the subtype names one
        let s = 1.0 + (amount(1.5).clamp(0.0, 100.0) - 1.0) * k;
        match () {
            () if e.subtype == 10.0 => ShapeState { sx: s, ..shown() },
            () if e.subtype == 5.0 => ShapeState { sy: s, ..shown() },
            () => scaled(s),
        }
    } else if preset == 9.0 {
        ShapeState { opacity: 1.0 - amount(0.5).clamp(0.0, 1.0) * k, ..shown() }
    } else if preset == 32.0 {
        ShapeState { rotate: 8.0 * js::sin(k * 4.0 * PI) * (1.0 - k * 0.5), ..shown() }
    } else if preset == 34.0 {
        ShapeState { dy: -0.02 * g.slide_h * bump, sy: 1.0 + 0.05 * bump, ..shown() }
    } else if preset == 10.0 {
        // Bold flash
        let color = Some("#000000".to_owned());
        let tint = Tint { op: TintOp::To, color, f: 0.3 * bump, parts: TintParts::Text };
        ShapeState { tints: vec![tint], ..scaled(1.0 + 0.04 * bump) }
    } else if preset == 18.0 {
        scaled(1.0 + 0.04 * bump)
    } else {
        // Pulse (26) and every other emphasis
        scaled(1.0 + 0.1 * bump)
    }
}

/// The offset along the effect's path at progress `p`, smoothed, in points.
fn motion(e: &Effect, p: f64, g: Geometry) -> ShapeState {
    // Smoothstep, the default easing
    let path = parse_motion_path(e.path.as_deref().unwrap_or_default());
    let t = p.clamp(0.0, 1.0);
    let [fx, fy] = motion_at(&path, t * t * (3.0 - 2.0 * t));
    ShapeState { dx: fx * g.slide_w, dy: fy * g.slide_h, ..shown() }
}

/// State `b` applied on top of `a`: visibility and opacity multiply, offsets and turns add, scales multiply, clips
/// intersect, the newer mask wins and tints stack.
fn combine(a: ShapeState, b: ShapeState) -> ShapeState {
    // Clips intersect
    let clip = match (a.clip, b.clip) {
        (Some([a0, a1, a2, a3]), Some([b0, b1, b2, b3])) => Some([a0.max(b0), a1.max(b1), a2.min(b2), a3.min(b3)]),
        (x, y) => x.or(y),
    };
    let mut tints = a.tints;
    tints.extend(b.tints);
    let excess = tints.len().saturating_sub(MAX_TINTS);
    // The newest tints win past the cap
    tints.drain(..excess);
    ShapeState {
        visible: a.visible && b.visible,
        opacity: a.opacity * b.opacity,
        dx: a.dx + b.dx,
        dy: a.dy + b.dy,
        // Everything else adds or multiplies
        sx: a.sx * b.sx,
        sy: a.sy * b.sy,
        rotate: a.rotate + b.rotate,
        clip,
        mask: b.mask.or(a.mask),
        shape_box: None,
        tints,
    }
}

/// Visibility, opacity, clip and mask reset: the next entrance or exit decides them.
fn reopened(s: ShapeState) -> ShapeState {
    ShapeState { visible: true, opacity: 1.0, clip: None, mask: None, shape_box: None, ..s }
}

/// The state per shape at click step `step`, `t` ms into that step's group (infinite = finished). Earlier groups are
/// complete, later ones have not started. `boxes` gives each shape's rectangle; `color_to` resolves a colour
/// emphasis's target.
#[must_use]
pub fn shape_states(
    groups: &[ClickGroup],
    step: u32,
    t: f64,
    size: [f64; 2],
    boxes: &HashMap<u32, BoxPt>,
    color_to: &dyn Fn(&Effect) -> Option<String>,
) -> HashMap<u32, ShapeState> {
    let mut out: HashMap<u32, ShapeState> = HashMap::new();
    for (index, group) in (0u32..).zip(groups) {
        for e in &group.effects {
            // A shape that was not placed has a zero box
            let area = boxes.get(&e.shape).copied().unwrap_or_default();
            let [slide_w, slide_h] = size;
            let g = Geometry { slide_w, slide_h, area };
            // Later groups: only entrances matter, the shape is hidden until its own
            if index > step {
                if e.class == EffectClass::Entrance {
                    out.entry(e.shape).or_insert_with(hidden);
                }
                continue;
            }
            let p = if index < step { 1.0 } else { ((t - e.delay_ms) / e.dur_ms.max(1.0)).clamp(0.0, 1.0) };
            let state = match e.class {
                EffectClass::Entrance => entrance(e, p, g, false),
                EffectClass::Exit if p >= 1.0 => hidden(),
                EffectClass::Exit if p <= 0.0 => shown(),
                EffectClass::Exit if e.preset == 1.0 => hidden(),
                EffectClass::Exit => entrance(e, 1.0 - p, g, true),
                // A finished emphasis keeps its end state only when it persists
                EffectClass::Emphasis if p <= 0.0 || (p >= 1.0 && !is(e.preset, &PERSISTS)) => shown(),
                EffectClass::Emphasis => emphasis(e, p, g, color_to(e)),
                // A motion path stays at its end
                EffectClass::Path if p <= 0.0 => shown(),
                EffectClass::Path => motion(e, p, g),
            };
            let previous = out.remove(&e.shape).unwrap_or_else(shown);
            let decides = matches!(e.class, EffectClass::Entrance | EffectClass::Exit);
            let base = if decides { reopened(previous) } else { previous };
            out.insert(e.shape, ShapeState { shape_box: Some(area), ..combine(base, state) });
        }
    }
    out
}
