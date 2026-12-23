//! Shadings (ISO 32000-2 §8.7.4): function-based (1), axial (2) and radial (3) as colour lookups; free-form (4),
//! lattice (5), Coons (6) and tensor-product (7) meshes tessellated into Gouraud triangles. Colours go through the
//! shading's colour space (and function) at the vertices, then blend linearly in RGB. Counts are capped.
// Ported: $SRC packages/engine-ts/src/pdf/shading.ts
// Engine: hayro-interpret shading.rs (ShadingType, MAX_MESH_TRIANGLES 2^20, MAX_MESH_PATCHES 2^16), gradient.rs

use std::sync::Arc;

use vd_contracts::EngineError;
use vd_engine_base::js;

use crate::colorspace::{ColorSpace, parse_color_space};
use crate::display::{BoxArray, ColorAt, FunctionShading, MeshShading, Rgb, Shading};
use crate::document::PdfDocument;
use crate::functions::{PdfFunction, parse_function};
use crate::geometry::{Matrix, invert_matrix};
use crate::objects::{PdfDict, PdfObj, PdfStream, entry};

/// Triangles one mesh may produce (each is 15 floats).
pub const MAX_TRIANGLES: usize = 300_000;
/// Patches one mesh may hold before tessellation.
const MAX_PATCHES: usize = 1 << 16;
/// Colour lookup resolution for axial and radial shadings.
const LUT: usize = 256;

/// The numbers of an array entry; `None` unless every element is one.
fn numbers(doc: &PdfDocument, d: &PdfDict, key: &str) -> Result<Option<Vec<f64>>, EngineError> {
    Ok(doc.array(d, key)?.and_then(|a| a.iter().map(PdfObj::number).collect()))
}

/// Item `i` of a list that was checked to be long enough.
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}

/// What every family of shading shares.
struct Common {
    cs: Arc<ColorSpace>,
    function: Option<PdfFunction>,
    bbox: Option<BoxArray>,
    background: Option<Rgb>,
}

/// Parses a shading dictionary (or stream, for meshes). `None` when it cannot be drawn. `in_pattern` says that a
/// shading pattern uses it: only then its /Background is painted.
///
/// # Errors
/// A typed error from loading the shading's objects.
pub fn parse_shading(
    doc: &PdfDocument,
    obj: &PdfObj,
    resources: Option<&PdfDict>,
    in_pattern: bool,
) -> Result<Option<Shading>, EngineError> {
    let o = doc.resolve(obj)?;
    // Streams are dictionaries too
    let Some(d) = o.as_dict() else { return Ok(None) };
    // The shading type selects the family; a Pattern space makes no sense inside a shading
    let kind = doc.num(d, "ShadingType")?;
    let cs = parse_color_space(doc, entry(d, "ColorSpace"), resources)?.unwrap_or_else(ColorSpace::gray);
    if cs.is_pattern() {
        return Ok(None);
    }
    let fn_obj = entry(d, "Function");
    let function = if fn_obj.is_null() { None } else { parse_function(doc, fn_obj)? };
    // The background is in the shading's colour space. The sh operator ignores it; $SRC paints it (README §4, L3)
    let background = numbers(doc, d, "Background")?.filter(|b| in_pattern && b.len() >= cs.n).map(|b| cs.to_rgb(&b));
    let bbox = numbers(doc, d, "BBox")?.filter(|b| b.len() >= 4).map(|b| {
        let (x0, y0, x1, y1) = (at(&b, 0), at(&b, 1), at(&b, 2), at(&b, 3));
        [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
    });
    // Each family adds its own entries to these
    let common = Common { cs, function, bbox, background };
    match (kind, &o) {
        (Some(1.0), _) => function_shading(doc, d, common),
        (Some(2.0), _) => gradient_shading(doc, d, false, common),
        (Some(3.0), _) => gradient_shading(doc, d, true, common),
        (Some(4.0), PdfObj::Stream(s)) => mesh_shading(doc, s, 4, common),
        (Some(5.0), PdfObj::Stream(s)) => mesh_shading(doc, s, 5, common),
        (Some(6.0), PdfObj::Stream(s)) => mesh_shading(doc, s, 6, common),
        (Some(7.0), PdfObj::Stream(s)) => mesh_shading(doc, s, 7, common),
        _ => Ok(None),
    }
}

/// A colour lookup shading over the common parts.
fn lookup(bbox: Option<BoxArray>, background: Option<Rgb>, color_at: ColorAt) -> Shading {
    Shading::Function(Arc::new(FunctionShading { color_at, bbox, background }))
}

/// Type 1: a two-input function over a domain mapped into shading space by /Matrix.
fn function_shading(doc: &PdfDocument, d: &PdfDict, common: Common) -> Result<Option<Shading>, EngineError> {
    let Common { cs, function, bbox, background } = common;
    let Some(function) = function.filter(|f| f.n_in == 2) else { return Ok(None) };
    // The domain defaults to the unit square
    let domain = numbers(doc, d, "Domain")?.unwrap_or_else(|| vec![0.0, 1.0, 0.0, 1.0]);
    // /Matrix maps the function's domain into shading space (identity by default)
    let matrix: Matrix = match numbers(doc, d, "Matrix")?.map(<[f64; 6]>::try_from) {
        Some(Ok(m)) => m,
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let Some(inv) = invert_matrix(&matrix).filter(|_| domain.len() >= 4) else { return Ok(None) };
    let color_at: ColorAt = Box::new(move |x, y| {
        // Shading space to domain space through the inverse; outside the domain nothing is painted
        let u = inv[0] * x + inv[2] * y + inv[4];
        let v = inv[1] * x + inv[3] * y + inv[5];
        if u < at(&domain, 0) || u > at(&domain, 1) || v < at(&domain, 2) || v > at(&domain, 3) {
            return ([0.0; 3], 0.0);
        }
        (cs.to_rgb(&function.eval(&[u, v])).map(f64::from), 1.0)
    });
    Ok(Some(lookup(bbox, background, color_at)))
}

/// Types 2 and 3: a one-input function sampled into a colour table along the gradient parameter.
fn gradient_shading(
    doc: &PdfDocument,
    d: &PdfDict,
    radial: bool,
    common: Common,
) -> Result<Option<Shading>, EngineError> {
    let Common { cs, function, bbox, background } = common;
    let coords = numbers(doc, d, "Coords")?.filter(|c| c.len() >= if radial { 6 } else { 4 });
    let (Some(function), Some(coords)) = (function, coords) else { return Ok(None) };
    // The domain defaults to 0..1
    let domain = numbers(doc, d, "Domain")?.unwrap_or_else(|| vec![0.0, 1.0]);
    let t0 = domain.first().copied().unwrap_or(0.0);
    let t1 = domain.get(1).copied().unwrap_or(1.0);
    let extend = doc.array(d, "Extend")?.unwrap_or_default();
    // Only the boolean true extends an end
    let ext0 = matches!(extend.first(), Some(PdfObj::Bool(true)));
    let ext1 = matches!(extend.get(1), Some(PdfObj::Bool(true)));
    // The function is sampled into a colour table at 256 steps over the parameter range
    let table: Vec<Rgb> =
        (0..LUT).map(|i| cs.to_rgb(&function.eval(&[t0 + ((t1 - t0) * i as f64) / (LUT - 1) as f64]))).collect();
    // A parameter in 0..1 picks a table entry
    let pick = move |s: f64| -> ([f64; 3], f64) {
        let i = js::round(s * (LUT - 1) as f64).min((LUT - 1) as f64).max(0.0);
        (table.get(i as usize).copied().unwrap_or([0; 3]).map(f64::from), 1.0)
    };
    let none = ([0.0; 3], 0.0);
    // Axial
    if !radial {
        let (x0, y0) = (at(&coords, 0), at(&coords, 1));
        let (dx, dy) = (at(&coords, 2) - x0, at(&coords, 3) - y0);
        let len2 = dx * dx + dy * dy;
        let color_at: ColorAt = Box::new(move |x, y| {
            // Position along the axis as a fraction of its length; outside 0..1 only /Extend paints
            let s = if len2 == 0.0 { 0.0 } else { ((x - x0) * dx + (y - y0) * dy) / len2 };
            match () {
                () if s < 0.0 => {
                    if ext0 {
                        pick(0.0)
                    } else {
                        none
                    }
                }
                () if s > 1.0 => {
                    if ext1 {
                        pick(1.0)
                    } else {
                        none
                    }
                }
                () => pick(s),
            }
        });
        return Ok(Some(lookup(bbox, background, color_at)));
    }
    // Radial: circles from (c0, r0) to (c1, r1)
    let (x0, y0, r0) = (at(&coords, 0), at(&coords, 1), at(&coords, 2));
    let (dx, dy, dr) = (at(&coords, 3) - x0, at(&coords, 4) - y0, at(&coords, 5) - r0);
    let a = dx * dx + dy * dy - dr * dr;
    let color_at: ColorAt = Box::new(move |x, y| {
        // The largest s whose circle passes through the point and has radius ≥ 0
        let (px, py) = (x - x0, y - y0);
        let b = px * dx + py * dy + r0 * dr;
        let c = px * px + py * py - r0 * r0;
        let mut best: Option<f64> = None;
        // A circle is acceptable when its radius is not negative and (outside 0..1) the shading extends that way
        let mut accept = |s: f64| {
            let extended = !((s < 0.0 && !ext0) || (s > 1.0 && !ext1));
            if s.is_finite()
                && (r0 + s * dr >= 0.0 || (r0 + s * dr).is_nan())
                && extended
                && best.is_none_or(|old| s > old)
            {
                best = Some(s);
            }
        };
        // The equation is linear when the circles grow as fast as they move
        if a.abs() < 1e-9 {
            if b.abs() > 1e-12 {
                accept(c / (2.0 * b));
            }
        } else {
            // Solve a·s² − 2b·s + c = 0 for the circle parameter
            let disc = b * b - a * c;
            if disc >= 0.0 {
                let root = disc.sqrt();
                accept((b + root) / a);
                accept((b - root) / a);
            }
        }
        best.map_or(none, |s| pick(s.clamp(0.0, 1.0)))
    });
    Ok(Some(lookup(bbox, background, color_at)))
}

/// Most-significant-first bit reader over decoded mesh data.
struct MeshBits {
    data: Vec<u8>,
    pos: u64,
}

impl MeshBits {
    fn done(&self) -> bool {
        self.pos >= (self.data.len() as u64).saturating_mul(8)
    }

    /// `n` bits (up to 32) as an unsigned number; bits past the end read as zero.
    fn read(&mut self, n: u32) -> f64 {
        let mut v = 0.0;
        // One bit at a time, most significant first
        for _ in 0..n {
            let p = self.pos;
            self.pos = self.pos.saturating_add(1);
            // Zero past the end
            let byte = self.data.get((p >> 3) as usize).copied().unwrap_or(0);
            v = v * 2.0 + f64::from((byte >> (7_u64.saturating_sub(p & 7))) & 1);
        }
        v
    }

    fn align(&mut self) {
        self.pos = self.pos.saturating_add(7) & !7;
    }
}

/// A point of a mesh.
#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

/// A colour with fractional channels (patch interiors blend the corner bytes).
type Colour = [f64; 3];

/// A mesh vertex: position and RGB.
#[derive(Clone, Copy, Default)]
struct Vertex {
    p: Point,
    c: Colour,
}

/// The bit stream of one mesh with its parameters.
struct Mesh {
    bits: MeshBits,
    bits_coord: u32,
    bits_comp: u32,
    bits_flag: u32,
    n_comp: usize,
    decode: Vec<f64>,
    cs: Arc<ColorSpace>,
    function: Option<PdfFunction>,
    triangles: Vec<f32>,
}

impl Mesh {
    /// One coordinate scaled from the raw bits into its /Decode range.
    fn coordinate(&mut self, pair: usize) -> f64 {
        let max = js::pow(2.0, f64::from(self.bits_coord)) - 1.0;
        let (lo, hi) = (at(&self.decode, pair), at(&self.decode, pair.saturating_add(1)));
        lo + (self.bits.read(self.bits_coord) / max) * (hi - lo)
    }

    fn point(&mut self) -> Point {
        let x = self.coordinate(0);
        Point { x, y: self.coordinate(2) }
    }

    fn colour(&mut self) -> Colour {
        let max = js::pow(2.0, f64::from(self.bits_comp)) - 1.0;
        // Each component has its own /Decode pair after the two coordinate pairs
        let comps: Vec<f64> = (0..self.n_comp)
            .map(|i| {
                let k = i.saturating_mul(2).saturating_add(4);
                let (lo, hi) = (at(&self.decode, k), at(&self.decode, k.saturating_add(1)));
                lo + (self.bits.read(self.bits_comp) / max) * (hi - lo)
            })
            .collect();
        // Through the function first, when there is one
        let comps = match &self.function {
            Some(f) => f.eval(&comps),
            None => comps,
        };
        self.cs.to_rgb(&comps).map(f64::from)
    }

    /// Whether the triangle limit is reached.
    fn full(&self) -> bool {
        self.triangles.len() / 15 >= MAX_TRIANGLES
    }

    fn triangle(&mut self, corners: [Vertex; 3]) {
        // Past the cap nothing more is kept
        if self.full() {
            return;
        }
        // Five numbers per corner
        for v in corners {
            let [r, g, b] = v.c;
            self.triangles.extend([v.p.x, v.p.y, r, g, b].map(|n| n as f32));
        }
    }

    /// One vertex of a free-form mesh with its flag.
    fn flagged(&mut self) -> (f64, Vertex) {
        // Flag, point, colour, then padding to a byte
        let flag = self.bits.read(self.bits_flag);
        let p = self.point();
        let c = self.colour();
        self.bits.align();
        (flag, Vertex { p, c })
    }

    /// Type 4: flag 0 starts a triangle, flags 1 and 2 extend the previous one by one vertex.
    fn free_form(&mut self) {
        let mut last: Option<[Vertex; 3]> = None;
        // Bounded even when vertices give no triangles
        for _ in 0..MAX_TRIANGLES * 3 {
            if self.bits.done() {
                return;
            }
            // One vertex, or three when a new triangle starts
            let (flag, v) = self.flagged();
            // The flag says which edge of the last triangle is shared
            let next = match last {
                Some([_, b, c]) if flag == 1.0 => [b, c, v],
                Some([a, _, c]) if flag != 0.0 => [a, c, v],
                _ => {
                    let second = self.flagged().1;
                    [v, second, self.flagged().1]
                }
            };
            last = Some(next);
            self.triangle(next);
        }
    }

    /// Type 5: rows of `per` vertices; each cell of two adjacent rows becomes two triangles.
    fn lattice(&mut self, per: usize) {
        let mut previous: Vec<Vertex> = Vec::new();
        // One row per turn
        for _ in 0..MAX_TRIANGLES {
            let mut row = Vec::new();
            // A row cut short by the end of data is dropped
            while row.len() < per && !self.bits.done() {
                let p = self.point();
                let c = self.colour();
                self.bits.align();
                row.push(Vertex { p, c });
            }
            if row.len() < per {
                return;
            }
            // Each cell is split along one diagonal
            for (above, below) in previous.windows(2).zip(row.windows(2)) {
                if let (&[a, b], &[c, d]) = (above, below) {
                    self.triangle([a, b, c]);
                    self.triangle([b, d, c]);
                }
            }
            previous = row;
        }
    }

    /// Types 6 and 7: patches whose edge flags 1 to 3 reuse an edge and two colours of the previous one.
    fn patches(&mut self, tensor: bool) {
        // Coons patches have 12 control points, tensor patches 16
        let total = if tensor { 16 } else { 12 };
        let mut previous: Option<([Point; 16], [Colour; 4])> = None;
        for _ in 0..MAX_PATCHES {
            if self.bits.done() {
                return;
            }
            let flag = self.bits.read(self.bits_flag);
            // Room for the larger kind of patch
            let mut points = [Point::default(); 16];
            let mut colours = [[0.0; 3]; 4];
            // How many points and colours come from the previous patch
            let (mut first_point, mut first_colour) = (0, 0);
            // A non-zero flag shares an edge of the previous patch
            if let Some((p, c)) = previous.filter(|_| flag != 0.0) {
                let (from, shared) = match flag {
                    1.0 => (3, [1, 2]),
                    2.0 => (6, [2, 3]),
                    _ => (9, [3, 0]),
                };
                for (i, to) in points.iter_mut().take(4).enumerate() {
                    // The last edge wraps round to the first point
                    *to = p.get(usize::saturating_add(from, i) % 12).copied().unwrap_or_default();
                }
                for (to, i) in colours.iter_mut().zip(shared) {
                    *to = c.get(i).copied().unwrap_or_default();
                }
                (first_point, first_colour) = (4, 2);
            }
            for to in points.iter_mut().take(total).skip(first_point) {
                *to = self.point();
            }
            for to in colours.iter_mut().skip(first_colour) {
                *to = self.colour();
            }
            self.bits.align();
            previous = Some((points, colours));
            self.tessellate(&points, &colours, tensor);
        }
    }

    /// One Coons or tensor patch as a grid of triangles.
    fn tessellate(&mut self, points: &[Point; 16], colours: &[Colour; 4], tensor: bool) {
        // A full mesh takes no more
        if self.full() {
            return;
        }
        // The full 4×4 control net
        let net = control_net(points, tensor);
        const N: usize = 8;
        let bernstein = |t: f64| {
            let u = 1.0 - t;
            [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]
        };
        let mut grid = [[Vertex::default(); N + 1]; N + 1];
        // The surface on an (N+1)² grid; colours blend bilinearly between the four corner colours
        for (i, row) in grid.iter_mut().enumerate() {
            let u = i as f64 / N as f64;
            // Weights of the four rows at this u
            let across = bernstein(u);
            for (j, to) in row.iter_mut().enumerate() {
                let v = j as f64 / N as f64;
                // Weights of the four columns at this v
                let down = bernstein(v);
                let (mut x, mut y) = (0.0, 0.0);
                for (line, bu) in net.iter().zip(across) {
                    for (p, bv) in line.iter().zip(down) {
                        let w = bu * bv;
                        x += w * p.x;
                        y += w * p.y;
                    }
                }
                let [c0, c1, c2, c3] = colours;
                let mix = [0, 1, 2].map(|k| {
                    let of = |c: &Colour| c.get(k).copied().unwrap_or(0.0);
                    (1.0 - u) * (1.0 - v) * of(c0) + (1.0 - u) * v * of(c1) + u * v * of(c2) + u * (1.0 - v) * of(c3)
                });
                *to = Vertex { p: Point { x, y }, c: mix };
            }
        }
        // Two triangles per grid cell
        for pair in grid.windows(2) {
            let [above, below] = pair else { continue };
            for (a, b) in above.windows(2).zip(below.windows(2)) {
                if let (&[a0, a1], &[b0, b1]) = (a, b) {
                    self.triangle([a0, a1, b0]);
                    self.triangle([a1, b1, b0]);
                }
            }
        }
    }
}

/// The 4×4 control net from the stream order p11 p12 p13 p14 p24 p34 p44 p43 p42 p41 p31 p21 [p22 p23 p33 p32].
fn control_net(points: &[Point; 16], tensor: bool) -> [[Point; 4]; 4] {
    let [p0, p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, p11, p12, p13, p14, p15] = *points;
    // A tensor patch gives its interior points
    if tensor {
        return [[p0, p1, p2, p3], [p11, p12, p13, p4], [p10, p15, p14, p5], [p9, p8, p7, p6]];
    }
    // Coons: the four interior control points follow from the boundary (ISO 32000-2 §8.7.4.5.8)
    // Names follow the standard's p11 to p44 boundary points
    let (q11, q12, q13, q14) = (p0, p1, p2, p3);
    let (q24, q34, q44, q43) = (p4, p5, p6, p7);
    let (q42, q41, q31, q21) = (p8, p9, p10, p11);
    // The same formula for x and y
    let both = |f: &dyn Fn(fn(Point) -> f64) -> f64| Point { x: f(|p| p.x), y: f(|p| p.y) };
    let i11 = both(&|k| {
        (-4.0 * k(q11) + 6.0 * (k(q12) + k(q21)) - 2.0 * (k(q14) + k(q41)) + 3.0 * (k(q42) + k(q24)) - k(q44)) / 9.0
    });
    let i12 = both(&|k| {
        (-4.0 * k(q14) + 6.0 * (k(q13) + k(q24)) - 2.0 * (k(q11) + k(q44)) + 3.0 * (k(q43) + k(q21)) - k(q41)) / 9.0
    });
    let i21 = both(&|k| {
        (-4.0 * k(q41) + 6.0 * (k(q42) + k(q31)) - 2.0 * (k(q44) + k(q11)) + 3.0 * (k(q12) + k(q34)) - k(q14)) / 9.0
    });
    let i22 = both(&|k| {
        (-4.0 * k(q44) + 6.0 * (k(q43) + k(q34)) - 2.0 * (k(q41) + k(q14)) + 3.0 * (k(q13) + k(q31)) - k(q11)) / 9.0
    });
    [[p0, p1, p2, p3], [p11, i11, i12, p4], [p10, i21, i22, p5], [p9, p8, p7, p6]]
}

/// Types 4 to 7: reads the bit stream and tessellates into triangles.
fn mesh_shading(doc: &PdfDocument, s: &PdfStream, kind: u8, common: Common) -> Result<Option<Shading>, EngineError> {
    let Common { cs, function, bbox, background } = common;
    // Absent widths read as 0 and are refused below
    let number = |key: &str| -> Result<f64, EngineError> { Ok(doc.num(&s.dict, key)?.unwrap_or(0.0).trunc()) };
    let (coord, comp, flag) = (number("BitsPerCoordinate")?, number("BitsPerComponent")?, number("BitsPerFlag")?);
    let decode = numbers(doc, &s.dict, "Decode")?;
    let n_comp = if function.is_some() { 1 } else { cs.n };
    // Parameters are validated before any data is read
    let Some(decode) = decode.filter(|d| d.len() >= n_comp.saturating_mul(2).saturating_add(4)) else {
        return Ok(None);
    };
    if !(1.0..=32.0).contains(&coord)
        || !(1.0..=16.0).contains(&comp)
        || (kind != 5 && ![2.0, 4.0, 8.0].contains(&flag))
    {
        return Ok(None);
    }
    // Only the lattice needs a row length
    let per = if kind == 5 { number("VerticesPerRow")? } else { 2.0 };
    if !(2.0..=4096.0).contains(&per) {
        return Ok(None);
    }
    // The reader state for the bit stream
    let mut mesh = Mesh {
        bits: MeshBits { data: doc.bytes(s)?, pos: 0 },
        bits_coord: coord as u32,
        bits_comp: comp as u32,
        // The lattice has no flags
        bits_flag: flag.clamp(0.0, 8.0) as u32,
        n_comp,
        decode,
        cs,
        function,
        triangles: Vec::new(),
    };
    match kind {
        4 => mesh.free_form(),
        5 => mesh.lattice(per as usize),
        _ => mesh.patches(kind == 7),
    }
    Ok(Some(Shading::Mesh(Arc::new(MeshShading { triangles: mesh.triangles, bbox, background }))))
}
