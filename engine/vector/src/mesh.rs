//! Gradient meshes: each patch is a Coons patch whose edges are the cubic curves between neighbouring points, coloured by
//! bilinear interpolation of the four corner colours, cut into small quads and drawn as Gouraud triangles.
// Ported: $SRC packages/engine-ts/src/vector/mesh.ts
// Engine: $VECTORCRAFT doc::live::mesh (GradientMesh::{edge_u, edge_v, eval, color_at, quads})

use crate::model::{VMesh, VMeshPoint};

/// Quads per patch side.
pub const SUBDIVISION: u32 = 10;

fn cubic(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3
}

/// The curve between two points, leaving `a` by handle `ha` and arriving at `b` by handle `hb`.
fn edge(a: &VMeshPoint, b: &VMeshPoint, ha: (f64, f64), hb: (f64, f64), t: f64) -> (f64, f64) {
    (cubic(a.x, a.x + ha.0, b.x + hb.0, b.x, t), cubic(a.y, a.y + ha.1, b.y + hb.1, b.y, t))
}

/// The vertex of a patch at (u, v): x, y and the colour in 0..255. Corners are top left, top right, bottom left, bottom
/// right; handles are right, left, down, up.
fn vertex(q: [&VMeshPoint; 4], u: f64, v: f64) -> [f64; 5] {
    let [tl, tr, bl, br] = q;
    let ([right, _, down, _], [_, left, tr_down, _]) = (tl.h, tr.h);
    let ([bl_right, _, _, bl_up], [_, br_left, _, br_up]) = (bl.h, br.h);
    // The four boundary curves at this parameter
    let top = edge(tl, tr, right, left, u);
    let bottom = edge(bl, br, bl_right, br_left, u);
    let west = edge(tl, bl, down, bl_up, v);
    let east = edge(tr, br, tr_down, br_up, v);
    // The Coons formula: both ruled surfaces less the corners' bilinear one
    let x = (1.0 - v) * top.0 + v * bottom.0 + (1.0 - u) * west.0 + u * east.0
        - ((1.0 - u) * (1.0 - v) * tl.x + u * (1.0 - v) * tr.x + (1.0 - u) * v * bl.x + u * v * br.x);
    let y = (1.0 - v) * top.1 + v * bottom.1 + (1.0 - u) * west.1 + u * east.1
        - ((1.0 - u) * (1.0 - v) * tl.y + u * (1.0 - v) * tr.y + (1.0 - u) * v * bl.y + u * v * br.y);
    let w = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
    // Colour is bilinear between the corners, scaled to bytes
    let channel = |k: usize| {
        let part = |p: &VMeshPoint, w: f64| p.color.get(k).copied().unwrap_or(0.0) * w;
        let [a, b, c, d] = w;
        255.0 * (part(tl, a) + part(tr, b) + part(bl, c) + part(br, d))
    };
    [x, y, channel(0), channel(1), channel(2)]
}

/// Triangles of one patch, two per quad.
fn patch(q: [&VMeshPoint; 4], out: &mut Vec<f32>) {
    let n = f64::from(SUBDIVISION);
    // A grid of quads, each split along its diagonal
    for j in 0..SUBDIVISION {
        for i in 0..SUBDIVISION {
            let at =
                |di: u32, dj: u32| vertex(q, f64::from(i.saturating_add(di)) / n, f64::from(j.saturating_add(dj)) / n);
            let (a, b, d, e) = (at(0, 0), at(1, 0), at(1, 1), at(0, 1));
            // Stored as 32-bit floats, as `Float32Array` stores them
            out.extend([a, b, d, a, d, e].iter().flatten().map(|&v| v as f32));
        }
    }
}

/// Triangles the mesh cuts into.
#[must_use]
pub fn triangle_count(m: &VMesh) -> u64 {
    let quads = u64::from(SUBDIVISION).saturating_mul(u64::from(SUBDIVISION));
    (m.rows as u64).saturating_mul(m.cols as u64).saturating_mul(quads).saturating_mul(2)
}

/// Triangles of the mesh (15 floats each: x, y, r, g, b of three vertices) and the mean opacity.
#[must_use]
pub fn mesh_triangles(m: &VMesh) -> (Vec<f32>, f64) {
    let stride = m.cols.saturating_add(1);
    // A point by row and column
    let at = |r: usize, c: usize| m.points.get(r.saturating_mul(stride).saturating_add(c));
    let mut out = Vec::new();
    let mut opacity = 0.0;
    // Points are stored row by row, one more than the patches on each side
    for r in 0..m.rows {
        for c in 0..m.cols {
            let (below, right) = (r.saturating_add(1), c.saturating_add(1));
            // The reader checked the point count, so all four are there
            let (Some(tl), Some(tr), Some(bl), Some(br)) = (at(r, c), at(r, right), at(below, c), at(below, right))
            else {
                continue;
            };
            patch([tl, tr, bl, br], &mut out);
            opacity += (tl.opacity + tr.opacity + bl.opacity + br.opacity) / 4.0;
        }
    }
    (out, opacity / (m.rows.saturating_mul(m.cols).max(1) as f64))
}
