//! 3-D slide transitions as layers of textured quads (`$SRC` `slides/transition3d.ts`): each layer draws a source
//! (old slide, new slide, black) onto a quad in slide units (0..1, y down) with an opacity per corner; cards turned
//! in 3-D are projected by a perspective camera and drawn with a projective texture map.

use std::f64::consts::PI;

use vd_contracts::Bitmap;
use vd_engine_base::js;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Old,
    New,
    Black,
}

type P = [f64; 2];
/// Corners: top left, top right, bottom right, bottom left.
type Quad = [P; 4];
/// Left, top, right, bottom.
type R = [f64; 4];

#[derive(Clone, Copy)]
struct Layer {
    source: Source,
    quad: Quad,
    uv: Quad,
    alpha: f64,
    fade: [f64; 4],
}

const FULL: R = [0.0, 0.0, 1.0, 1.0];

fn corners([l, t, r, b]: R) -> Quad {
    [[l, t], [r, t], [r, b], [l, b]]
}

/// A rectangle of the source drawn onto a quad.
fn quad_layer(source: Source, src: R, quad: Quad, alpha: f64) -> Layer {
    Layer { source, quad, uv: corners(src), alpha, fade: [1.0; 4] }
}

/// The whole source over the whole slide.
fn full(source: Source, alpha: f64) -> Layer {
    quad_layer(source, FULL, corners(FULL), alpha)
}

// ---- easing ----

fn clamp01(x: f64) -> f64 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }
}

/// Smoothstep.
fn ss(x: f64) -> f64 {
    let t = clamp01(x);
    t * t * (3.0 - 2.0 * t)
}

/// Quadratic ease in and out.
fn q2(x: f64) -> f64 {
    let t = clamp01(x);
    if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) }
}

/// Quadratic ease in.
fn ein(x: f64) -> f64 {
    let t = clamp01(x);
    t * t
}

/// Progress through the window from `a` to `b`.
fn win(t: f64, a: f64, b: f64) -> f64 {
    if b <= a { f64::from(u8::from(t >= b)) } else { clamp01((t - a) / (b - a)) }
}

// ---- 3-D cards ----

/// x right and y down in slide heights (the slide spans x from −a/2 to a/2), z away.
#[derive(Clone, Copy)]
struct V3 {
    x: f64,
    y: f64,
    z: f64,
}

const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

const ORIGIN: V3 = v3(0.0, 0.0, 0.0);

/// Sine and cosine of an angle in degrees.
fn turn_of(deg: f64) -> (f64, f64) {
    let rad = (deg * PI) / 180.0;
    (js::sin(rad), js::cos(rad))
}

/// About the vertical axis through `c`; positive turns the right side away.
fn yaw(p: V3, c: V3, deg: f64) -> V3 {
    let (s, co) = turn_of(deg);
    let (x, z) = (p.x - c.x, p.z - c.z);
    v3(x * co - z * s + c.x, p.y, x * s + z * co + c.z)
}

/// About the horizontal axis through `c`; positive turns the top away.
fn pitch(p: V3, c: V3, deg: f64) -> V3 {
    let (s, co) = turn_of(deg);
    let (y, z) = (p.y - c.y, p.z - c.z);
    v3(p.x, y * co + z * s + c.y, -y * s + z * co + c.z)
}

/// Clockwise in the screen plane about `c`.
fn roll(p: V3, c: V3, deg: f64) -> V3 {
    let (s, co) = turn_of(deg);
    let (x, y) = (p.x - c.x, p.y - c.y);
    v3(x * co - y * s + c.x, x * s + y * co + c.y, p.z)
}

/// A camera `d` slide heights in front of a slide `a` wide per unit of height.
#[derive(Clone, Copy)]
struct Cam {
    a: f64,
    d: f64,
}

fn project(cam: Cam, v: V3) -> P {
    // Points behind the camera are held just in front of it
    let k = cam.d / (cam.d + v.z).max(cam.d * 0.02);
    [(v.x * k) / cam.a + 0.5, v.y * k + 0.5]
}

type C4 = [V3; 4];

/// The 3-D corners of a slide-unit rectangle on the slide plane.
fn rect3(cam: Cam, r: R) -> C4 {
    corners(r).map(|[x, y]| unit3(cam, x, y))
}

fn unit3(cam: Cam, x: f64, y: f64) -> V3 {
    v3((x - 0.5) * cam.a, y - 0.5, 0.0)
}

/// Signed area of a quad; positive when its front faces the viewer.
fn area(q: &Quad) -> f64 {
    let next = q.iter().cycle().skip(1);
    q.iter().zip(next).fold(0.0, |s, (a, b)| s + (a[0] * b[1] - b[0] * a[1])) / 2.0
}

/// `src` of the source on 3-D corners, when it faces the viewer (or `back`), darkened by `shade`.
#[allow(clippy::too_many_arguments)]
fn card(out: &mut Vec<Layer>, cam: Cam, source: Source, c: C4, alpha: f64, shade: f64, back: bool) {
    // The shade is a black layer on top
    let q = c.map(|v| project(cam, v));
    // Unprojectable or back-facing cards are left out
    if !q.iter().all(|p| p[0].is_finite() && p[1].is_finite()) || (area(&q) <= 0.0 && !back) {
        return;
    }
    let layer = quad_layer(source, FULL, q, alpha);
    out.push(layer);
    if shade > 0.001 {
        out.push(Layer { source: Source::Black, alpha: alpha * clamp01(shade), ..layer });
    }
}

/// How much a card is darkened by the light behind the viewer: 0 facing on, up to `k` edge on.
fn facing_shade(c: C4, k: f64) -> f64 {
    // The tilt of the normal from the view axis
    let [c0, c1, _, c3] = c;
    let u = v3(c1.x - c0.x, c1.y - c0.y, c1.z - c0.z);
    let w = v3(c3.x - c0.x, c3.y - c0.y, c3.z - c0.z);
    let n = v3(u.y * w.z - u.z * w.y, u.z * w.x - u.x * w.z, u.x * w.y - u.y * w.x);
    let length = js::hypot(js::hypot(n.x, n.y), n.z);
    if length < 1e-12 { 0.0 } else { clamp01(k * (1.0 - (n.z / length).abs())) }
}

/// The whole source scaled by `s` about (cx, cy).
fn scaled(source: Source, s: f64, cx: f64, cy: f64, alpha: f64) -> Layer {
    let r = [cx + (0.0 - cx) * s, cy + (0.0 - cy) * s, cx + (1.0 - cx) * s, cy + (1.0 - cy) * s];
    quad_layer(source, FULL, corners(r), alpha)
}

/// Turns a slide-unit quad about `c` on a slide `a` wide, keeping angles true.
fn rot_quad(q: Quad, c: P, deg: f64, a: f64) -> Quad {
    // x is stretched to heights and back
    let (s, co) = turn_of(deg);
    q.map(|p| {
        let (x, y) = ((p[0] - c[0]) * a, p[1] - c[1]);
        [c[0] + (x * co - y * s) / a, c[1] + x * s + y * co]
    })
}

/// The options of a transition: words joined by "-".
#[derive(Clone, Copy)]
struct Options<'a>(&'a str);

impl Options<'_> {
    fn is(self, word: &str) -> bool {
        self.0.split('-').any(|w| w == word)
    }

    fn starts(self, letter: char) -> bool {
        self.0.split('-').any(|w| w.starts_with(letter))
    }

    fn has(self, text: &str) -> bool {
        self.0.contains(text)
    }

    /// Movement direction, `fallback` when the option names none.
    fn direction(self, fallback: [f64; 2]) -> [f64; 2] {
        // A missing direction falls back
        let pick = |low: char, high: char| match () {
            () if self.starts(low) => -1.0,
            () if self.starts(high) => 1.0,
            () => 0.0,
        };
        let found = [pick('l', 'r'), pick('u', 'd')];
        // Horizontal first, then vertical
        if found == [0.0, 0.0] { fallback } else { found }
    }
}

// ---- the transitions ----

/// The slide turns over like a card, the new slide on its back.
fn flip(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // It pulls back half way through
    let cam = Cam { a, d: 2.5 };
    let s = q2(t);
    let deg = 180.0 * s * if right { 1.0 } else { -1.0 };
    let back = 0.6 * js::sin(s * PI);
    let pts = rect3(cam, FULL).map(|p| {
        let q = yaw(p, ORIGIN, deg);
        // Push the card back by the half-way amount
        v3(q.x, q.y, q.z + back)
    });
    let mut out = vec![full(Source::Black, 1.0)];
    if s < 0.5 {
        card(&mut out, cam, Source::Old, pts, 1.0, facing_shade(pts, 0.5), true);
    } else {
        // The back face shows the new slide mirrored, so it reads the right way round
        let [p0, p1, p2, p3] = pts;
        let mirrored = [p1, p0, p3, p2];
        card(&mut out, cam, Source::New, mirrored, 1.0, facing_shade(mirrored, 0.5), true);
    }
    out
}

/// Cube (faces of a turning cube), box (inside walls), rotate and orbit (the same over a cross-fade).
fn prism(o: Options<'_>, t: f64, a: f64) -> Vec<Layer> {
    // Content variants move the slides over a cross-fade
    let (content, inverted) = (o.has("content"), o.has("inverted"));
    let [dx, dy] = o.direction([-1.0, 0.0]);
    let vertical = dy != 0.0 && dx == 0.0;
    let cam = Cam { a, d: 2.5 };
    let s = q2(t);
    let half = if vertical { 0.5 } else { a / 2.0 };
    let inv = if inverted { -1.0 } else { 1.0 };
    // Faces around the cube's centre (outside) or the box's (inside)
    let c = v3(0.0, 0.0, if inverted { -half } else { half });
    let sign = if vertical { -dy } else { dx };
    let deg = 90.0 * s * sign * inv;
    let turn = |p: V3, base: f64| if vertical { pitch(p, c, base + deg) } else { yaw(p, c, base + deg) };
    let side_base = -90.0 * sign * inv;
    let old = rect3(cam, FULL).map(|p| turn(p, 0.0));
    let new = rect3(cam, FULL).map(|p| turn(p, side_base));
    // The nearest edge stays on the screen plane; the box is seen from further back mid-turn
    let near = old.iter().chain(&new).fold(f64::INFINITY, |m, p| m.min(p.z));
    let lift = if inverted { 0.0 } else { -near.min(0.0) - near.max(0.0) };
    let back = if inverted { 0.5 } else { 0.15 } * js::sin(s * PI);
    let push = |q: C4| q.map(|p| v3(p.x, p.y, p.z + lift + back));
    let (old, new) = (push(old), push(new));
    let mut out =
        if content { vec![full(Source::Old, 1.0), full(Source::New, ss(t))] } else { vec![full(Source::Black, 1.0)] };
    let shade = |q: C4| if content { 0.0 } else { facing_shade(q, 0.6) };
    card(&mut out, cam, Source::Old, old, 1.0, shade(old), false);
    card(&mut out, cam, Source::New, new, 1.0, shade(new), false);
    // The faces in drawing order
    out
}

/// The slides hang on a wall that turns away, slides along and turns back; conveyor cross-fades behind a belt.
fn gallery(right: bool, t: f64, a: f64, belt: bool) -> Vec<Layer> {
    // One camera for both slides
    let cam = Cam { a, d: 2.5 };
    let side = if right { 1.0 } else { -1.0 };
    let k = ss(win(t, 0.0, 0.35)) * (1.0 - ss(win(t, if belt { 0.65 } else { 0.7 }, 1.0)));
    let s = q2(win(t, if belt { 0.33 } else { 0.3 }, if belt { 0.75 } else { 0.8 }));
    let back = if belt { 0.45 } else { 0.7 } * k;
    let turn = -side * if belt { 18.0 } else { 22.0 } * k;
    let gap = if belt { 0.05 * a } else { 0.15 };
    let mut out =
        if belt { vec![full(Source::Old, 1.0), full(Source::New, ss(t))] } else { vec![full(Source::Black, 1.0)] };
    for (source, shift) in [(Source::Old, side * s), (Source::New, side * (s - 1.0))] {
        // Each slide sits one width apart
        let x0 = shift * (a + gap);
        let pts = rect3(cam, FULL).map(|p| yaw(v3(p.x + x0, p.y, p.z + back), v3(0.0, 0.0, back), turn));
        if !belt {
            // Reflection: the bottom quarter mirrored below the bottom edge, fading out
            let [_, _, p2, p3] = pts;
            let lower = |p: V3| v3(p.x, p.y + 0.25, p.z);
            let quad = [p3, p2, lower(p2), lower(p3)].map(|v| project(cam, v));
            let uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.75], [0.0, 0.75]];
            out.push(Layer { source, quad, uv, alpha: 0.3 * k, fade: [1.0, 1.0, 0.0, 0.0] });
        }
        card(&mut out, cam, source, pts, 1.0, 0.0, true);
    }
    out
}

/// The old slide is pulled out to one side and slipped behind the new one.
fn switch_cards(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // Both cards turn away from each other
    let cam = Cam { a, d: 2.5 };
    let side = if right { -1.0 } else { 1.0 };
    let u = (t + ss(t)) / 2.0;
    let k = js::sin(u * PI);
    let shift = 0.5 * k * a;
    let placed = |way: f64| {
        rect3(cam, FULL).map(|p| {
            let q = yaw(p, ORIGIN, way * side * 14.0 * k);
            // Each card also moves sideways and back
            v3(q.x - way * side * shift, q.y, q.z + 0.12 * k)
        })
    };
    let (old, new) = (placed(1.0), placed(-1.0));
    let mut out = vec![full(Source::Black, 1.0)];
    // The card in front changes half way
    let mut order = [(Source::New, new), (Source::Old, old)];
    if u >= 0.5 {
        order.reverse();
    }
    for (source, pts) in order {
        card(&mut out, cam, source, pts, 1.0, facing_shade(pts, 0.3), true);
    }
    out
}

/// The halves swing open towards the viewer and the new slide comes forward; window does it over a cross-fade.
fn doors(window: bool, horz: bool, t: f64, a: f64) -> Vec<Layer> {
    // Vertical doors split top and bottom
    let cam = Cam { a, d: 2.2 };
    let open = ein(win(t, 0.05, 0.68));
    let come = q2(win(t, 0.0, 0.72));
    let mut out =
        if window { vec![full(Source::Old, 1.0), full(Source::New, ss(t))] } else { vec![full(Source::Black, 1.0)] };
    let halves: [(R, f64); 2] = if horz {
        [([0.0, 0.0, 1.0, 0.5], -1.0), ([0.0, 0.5, 1.0, 1.0], 1.0)]
    } else {
        [([0.0, 0.0, 0.5, 1.0], -1.0), ([0.5, 0.0, 1.0, 1.0], 1.0)]
    };
    for (r, sign) in halves.into_iter().filter(|_| open < 1.0) {
        // Each half turns about its outer edge and slides outwards
        let edge = if sign < 0.0 { 0.0 } else { 1.0 };
        let hinge = if horz { unit3(cam, 0.5, edge) } else { unit3(cam, edge, 0.5) };
        let (angle, slide) = (30.0 * open, 0.55 * open);
        // Corners of this half
        let pts = rect3(cam, r).map(|p| {
            if horz {
                let q = pitch(p, hinge, sign * angle);
                v3(q.x, q.y + sign * slide, q.z)
            } else {
                let q = yaw(p, hinge, -sign * angle);
                v3(q.x + sign * slide * a, q.y, q.z)
            }
        });
        let alpha = if window { 1.0 - ss(win(t, 0.2, 0.6)) } else { 1.0 };
        let shade = if window { 0.0 } else { 0.7 * open };
        let before = out.len();
        card(&mut out, cam, Source::Old, pts, alpha, shade, true);
        // The picture on each half is that half of the old slide
        if let Some(layer) = out.get_mut(before) {
            layer.uv = corners(r);
        }
        if let Some(layer) = out.get_mut(before.saturating_add(1)) {
            layer.uv = corners(r);
        }
    }
    // The new slide grows from half size while it fades in
    let alpha = if window { ss(t) } else { ss(win(t, 0.05, 0.62)) };
    out.push(scaled(Source::New, 0.5 + 0.5 * come, 0.5, 0.5, alpha));
    out
}

/// The old slide drops away round a far hub, the new one comes down from the top.
fn ferris(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // The old slide leaves in the first half
    let side = if right { -1.0 } else { 1.0 };
    let mut out = vec![full(Source::Old, 1.0), full(Source::New, ss(t))];
    let o = ein(win(t, 0.0, 0.5));
    if o < 1.0 {
        let (dx, dy) = (-side * 0.45 * js::pow(o, 1.5), 0.9 * o);
        let quad = rot_quad(corners([dx, dy, 1.0 + dx, 1.0 + dy]), [0.5 + dx, 0.5 + dy], side * -15.0 * o, a);
        out.push(quad_layer(Source::Old, FULL, quad, 1.0));
    }
    // The new one arrives in the second
    let incoming = q2(win(t, 0.5, 1.0));
    if incoming > 0.0 {
        // From above, growing to full size as it settles
        let k = 1.0 - incoming;
        let (dx, dy, sc) = (-side * 0.5 * js::pow(k, 1.3), -0.75 * k, 1.0 - 0.25 * k);
        let r = [0.5 - 0.5 * sc + dx, 0.5 - 0.5 * sc + dy, 0.5 + 0.5 * sc + dx, 0.5 + 0.5 * sc + dy];
        let centre = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        out.push(quad_layer(Source::New, FULL, rot_quad(corners(r), centre, side * -18.0 * k, a), 1.0));
    }
    out
}

/// The old slide flies past (in) or recedes (out), the new one arrives, over a cross-fade.
fn flythrough(o: Options<'_>, t: f64) -> Vec<Layer> {
    // In: the old slide grows past the viewer
    let s = q2(t);
    let b = if o.has("bounce") { 0.08 * js::sin(win(t, 0.6, 1.0) * PI) } else { 0.0 };
    let (old, new) = if o.has("out") { (1.0 - 0.5 * s, 1.8 - 0.8 * s - b) } else { (1.0 + 1.5 * s, 0.4 + 0.6 * s + b) };
    // The old slide shrinks over the new one
    vec![
        full(Source::Black, 1.0),
        scaled(Source::New, new, 0.5, 0.5, ss(win(t, 0.3, 0.95))),
        scaled(Source::Old, old, 0.5, 0.5, 1.0 - ss(win(t, 0.0, 0.6))),
    ]
}

/// A layer under one turned card: `under` shows, and `top` is drawn while `shown`.
fn over(under: Source, top: Source, cam: Cam, pts: C4, shade: f64, shown: bool) -> Vec<Layer> {
    // A finished card is left out
    let mut out = vec![full(under, 1.0)];
    if shown {
        card(&mut out, cam, top, pts, 1.0, shade, true);
    }
    out
}

/// The old slide tips forward about its bottom edge.
fn fall_over(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // Tips about the bottom edge
    let cam = Cam { a, d: 2.2 };
    let u = ein(win(t, 0.0, 0.88));
    let pivot = v3(0.0, 0.5, 0.0);
    let side = if right { 1.0 } else { -1.0 };
    let pts = rect3(cam, FULL).map(|p| roll(pitch(p, pivot, 92.0 * u), pivot, side * 6.0 * u));
    over(Source::New, Source::Old, cam, pts, facing_shade(pts, 0.4), u < 1.0)
}

/// The new slide drops from its top edge like cloth, with a small swing once it hangs.
fn drape(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // Hangs from the top edge
    let cam = Cam { a, d: 2.2 };
    let u = q2(win(t, 0.25, 0.62));
    let w = win(t, 0.6, 1.0);
    let wobble = 4.0 * (1.0 - w) * js::sin(w * PI * 2.0);
    // The angle wobbles as it settles
    let angle = 90.0 * (1.0 - u) + wobble * u;
    let pivot = v3(0.0, -0.5, 0.0);
    let side = if right { -1.0 } else { 1.0 };
    let pts = rect3(cam, FULL).map(|p| roll(pitch(p, pivot, -angle), pivot, side * 3.0 * (1.0 - u)));
    over(Source::Old, Source::New, cam, pts, facing_shade(pts, 0.5), u > 0.0)
}

/// The old slide parts in the middle, is drawn to the sides, then lifted away.
fn curtains(t: f64) -> Vec<Layer> {
    // The inner edges move more at the top
    let open = q2(win(t, 0.0, 0.35));
    let lift = ein(win(t, 0.62, 0.9));
    let (top, bottom, up, sw) = (0.5 - 0.22 * open, 0.5 - 0.12 * open, 0.15 * lift, 0.75 * lift);
    let left = [[-sw, -up], [top - sw, -up], [bottom - 0.6 * sw, 1.0 - up], [-0.6 * sw, 1.0 - up]];
    // The right half mirrors the left
    let right =
        [[1.0 - top + sw, -up], [1.0 + sw, -up], [1.0 + 0.6 * sw, 1.0 - up], [1.0 - bottom + 0.6 * sw, 1.0 - up]];
    vec![
        full(Source::New, 1.0),
        quad_layer(Source::Old, [0.0, 0.0, 0.5, 1.0], left, 1.0),
        quad_layer(Source::Old, [0.5, 0.0, 1.0, 1.0], right, 1.0),
    ]
}

/// The old slide blows away like a sheet towards one side.
fn wind(right: bool, t: f64, a: f64) -> Vec<Layer> {
    // Lifts from the top and turns
    let cam = Cam { a, d: 2.2 };
    let u = ein(win(t, 0.12, 0.8));
    let side = if right { 1.0 } else { -1.0 };
    // Corners after the turn
    let pts = rect3(cam, FULL).map(|p| {
        let w = yaw(pitch(p, v3(0.0, -0.5, 0.0), -25.0 * u), ORIGIN, -side * 20.0 * u);
        v3(w.x + (side * 1.6 * u * a) / 2.0, w.y - 0.8 * u, w.z + 0.5 * u)
    });
    over(Source::New, Source::Old, cam, pts, 0.0, u < 1.0)
}

/// The old slide lifts at its bottom edge and flies off upwards.
fn prestige(t: f64, a: f64) -> Vec<Layer> {
    // Tilts first
    let cam = Cam { a, d: 2.2 };
    let lift = q2(win(t, 0.4, 0.62));
    let fly = ein(win(t, 0.5, 0.85));
    let pivot = v3(0.0, -0.5, 0.0);
    // Corners after the lift
    let pts = rect3(cam, FULL).map(|p| {
        let w = roll(pitch(p, pivot, -40.0 * lift), pivot, -12.0 * fly);
        v3(w.x - (0.4 * fly * a) / 2.0, w.y - 1.3 * fly, w.z - 0.2 * fly)
    });
    over(Source::New, Source::Old, cam, pts, facing_shade(pts, 0.3), fly < 1.0)
}

/// The layers of a 3-D transition at progress `t`; `None` when the kind is not one.
fn layers3d(kind: &str, option: &str, t: f64, a: f64) -> Option<Vec<Layer>> {
    // Unknown kinds are left to the 2-D compositor
    let o = Options(option);
    let right = o.is("r");
    // Preset transitions: left or right from invX, whose meaning differs per preset
    let inv_x = o.has("invX");
    let preset_right = if matches!(kind, "wind" | "airplane" | "origami") { !inv_x } else { inv_x };
    // Flip and switch default to the right, the others to the left
    let layers = match kind {
        "flip" => flip(right || !o.is("l"), t, a),
        "prism" => prism(o, t, a),
        "gallery" => gallery(right, t, a, false),
        "conveyor" => gallery(right, t, a, true),
        "switch" => switch_cards(right || !o.is("l"), t, a),
        "doors" | "window" => doors(kind == "window", !o.has("vert"), t, a),
        "ferris" => ferris(right, t, a),
        "flythrough" => flythrough(o, t),
        "fallOver" => fall_over(preset_right, t, a),
        "drape" => drape(preset_right, t, a),
        "curtains" => curtains(t),
        "wind" => wind(preset_right, t, a),
        "prestige" => prestige(t, a),
        _ => return None,
    };
    Some(layers)
}

// ---- compositing ----

/// The homography from the unit square to a quad, row-major.
fn square_to_quad(q: &Quad) -> Option<[f64; 9]> {
    // A degenerate quad has no mapping
    let [p0, p1, p2, p3] = *q;
    let sx = p0[0] - p1[0] + p2[0] - p3[0];
    let sy = p0[1] - p1[1] + p2[1] - p3[1];
    // Parallelograms are affine; otherwise solve for the perspective terms
    if sx.abs() < 1e-12 && sy.abs() < 1e-12 {
        return Some([p1[0] - p0[0], p3[0] - p0[0], p0[0], p1[1] - p0[1], p3[1] - p0[1], p0[1], 0.0, 0.0, 1.0]);
    }
    let (dx1, dx2, dy1, dy2) = (p1[0] - p2[0], p3[0] - p2[0], p1[1] - p2[1], p3[1] - p2[1]);
    let den = dx1 * dy2 - dx2 * dy1;
    if den.abs() < 1e-15 {
        return None;
    }
    let g = (sx * dy2 - dx2 * sy) / den;
    // Heckbert's solution
    let h = (dx1 * sy - sx * dy1) / den;
    Some([
        p1[0] - p0[0] + g * p1[0],
        p3[0] - p0[0] + h * p3[0],
        p0[0],
        p1[1] - p0[1] + g * p1[1],
        p3[1] - p0[1] + h * p3[1],
        p0[1],
        g,
        h,
        1.0,
    ])
}

/// The inverse of a 3 × 3 matrix; `None` when singular.
fn invert3([a, b, c, d, e, f, g, h, i]: [f64; 9]) -> Option<[f64; 9]> {
    // Cofactors of the first column
    let (ca, cb, cc) = (e * i - f * h, -(d * i - f * g), d * h - e * g);
    let det = a * ca + b * cb + c * cc;
    if !det.is_finite() || det.abs() < 1e-18 {
        return None;
    }
    // A singular or overflowing matrix has none
    Some([
        ca / det,
        -(b * i - c * h) / det,
        // Adjugate over the determinant
        (b * f - c * e) / det,
        cb / det,
        (a * i - c * g) / det,
        -(a * f - c * d) / det,
        cc / det,
        -(a * h - b * g) / det,
        (a * e - b * d) / det,
    ])
}

/// The four channels of a pixel; bytes the bitmap does not have read as 0.
pub(super) fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    // A short buffer is padded with zero
    let at = y.saturating_mul(bitmap.width as usize).saturating_add(x).saturating_mul(4);
    let mut out = [0; 4];
    let held = bitmap.rgba.get(at..).unwrap_or_default();
    out.iter_mut().zip(held).for_each(|(o, b)| *o = *b);
    out
}

/// A bilinear sample with clamped edges, channels 0..255.
fn sample(src: &Bitmap, tu: f64, tv: f64) -> [f64; 4] {
    // The four neighbours of the texel
    let (w, h) = (f64::from(src.width), f64::from(src.height));
    let sx = (tu * w - 0.5).max(0.0).min(w - 1.0);
    let sy = (tv * h - 0.5).max(0.0).min(h - 1.0);
    let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
    let (ix, iy) = (sx.floor() as usize, sy.floor() as usize);
    // Neighbours past the edge repeat the last texel
    let ix1 = ix.saturating_add(1).min((src.width as usize).saturating_sub(1));
    let iy1 = iy.saturating_add(1).min((src.height as usize).saturating_sub(1));
    // A byte a short buffer does not hold is no number, as in v1.0: the channel then comes out as 0
    let texel = |x: usize, y: usize, k: usize| {
        let at = y.saturating_mul(src.width as usize).saturating_add(x).saturating_mul(4).saturating_add(k);
        src.rgba.get(at).map_or(f64::NAN, |&b| f64::from(b))
    };
    std::array::from_fn(|k| {
        (texel(ix, iy, k) * (1.0 - fx) + texel(ix1, iy, k) * fx) * (1.0 - fy)
            + (texel(ix, iy1, k) * (1.0 - fx) + texel(ix1, iy1, k) * fx) * fy
    })
}

/// Draws one layer onto an opaque frame with a projective texture map.
fn draw_layer(out: &mut [u8], w: usize, h: usize, l: &Layer, from: &Bitmap, to: &Bitmap) {
    // An unprojectable or clear layer draws nothing
    let src = match l.source {
        Source::Old => Some(from),
        Source::New => Some(to),
        Source::Black => None,
    };
    let px = l.quad.map(|p| [p[0] * w as f64, p[1] * h as f64]);
    let Some(inv) = square_to_quad(&px).and_then(invert3) else { return };
    if l.alpha <= 0.0 || l.alpha.is_nan() {
        return;
    }
    // The bounding box of the quad on the frame
    let span = |axis: usize, limit: usize| {
        let values = px.map(|p| p.get(axis).copied().unwrap_or(0.0));
        let low = values.iter().fold(f64::INFINITY, |m, v| m.min(*v)).floor().max(0.0);
        // Extent of the quad along the axis
        let high = values.iter().fold(f64::NEG_INFINITY, |m, v| m.max(*v)).ceil().min(limit as f64);
        low as usize..high.max(0.0) as usize
    };
    let [a, b, c, d, e, f, g, hh, i] = inv;
    let [uv0, uv1, uv2, uv3] = l.uv;
    let [f0, f1, f2, f3] = l.fade;
    for y in span(1, h) {
        for x in span(0, w) {
            // Pixel centre to square coordinates; outside the square is outside the quad
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let ww = g * px + hh * py + i;
            if ww.abs() < 1e-12 {
                continue;
            }
            let u = (a * px + b * py + c) / ww;
            // Blended over what is there
            let v = (d * px + e * py + f) / ww;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            // Texture coordinate and corner fade, bilinear over the square
            let mix = |p0: f64, p1: f64, p2: f64, p3: f64| {
                (p0 * (1.0 - u) + p1 * u) * (1.0 - v) + (p3 * (1.0 - u) + p2 * u) * v
            };
            let tu = mix(uv0[0], uv1[0], uv2[0], uv3[0]);
            let tv = mix(uv0[1], uv1[1], uv2[1], uv3[1]);
            let fade = mix(f0, f1, f2, f3);
            let [r, gg, bb, sa] = src.map_or([0.0, 0.0, 0.0, 255.0], |src| sample(src, tu, tv));
            let al = clamp01(l.alpha * fade * (sa / 255.0));
            let at = y.saturating_mul(w).saturating_add(x).saturating_mul(4);
            let Some(target) = out.get_mut(at..at.saturating_add(4)) else { continue };
            for (channel, value) in target.iter_mut().zip([r, gg, bb]) {
                *channel = js::round(f64::from(*channel) * (1.0 - al) + value * al) as u8;
            }
            if let Some(alpha) = target.last_mut() {
                *alpha = 255;
            }
        }
    }
}

/// A 3-D transition frame (layers over black); `None` when the kind is not a 3-D transition.
pub(super) fn composite3d(kind: &str, option: &str, from: &Bitmap, to: &Bitmap, p: f64) -> Option<Bitmap> {
    // Layers draw in order
    let (w, h) = (to.width as usize, to.height as usize);
    let layers = layers3d(kind, option, clamp01(p), f64::from(to.width) / f64::from(to.height.max(1)))?;
    // The frame starts opaque black
    let mut out = [0_u8, 0, 0, 255].repeat(w.saturating_mul(h));
    for layer in &layers {
        draw_layer(&mut out, w, h, layer, from, to);
    }
    Some(Bitmap { width: to.width, height: to.height, rgba: out.into() })
}
