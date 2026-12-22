//! Morph transition (`$SRC` `slides/morph.ts`): shapes matched between two slides move and resize from their old box
//! to their new one, the others fade; one scene is built from both slides and drawn with per-shape states.

use std::collections::{HashMap, HashSet};

use vd_engine_base::scene::{BoxPt, ItemKind, Paint, RectItem, Scene, SceneItem, ShapeState};

use super::render::SlideRender;
use crate::drawing::PlacedShape;

/// The old slide's background, and its master and layout decorations, faded out as one each. Above any shape id a
/// file can give.
const OLD_BG: u32 = u32::MAX;
const OLD_DECOR: u32 = u32::MAX - 1;
/// Old shapes are renumbered from here downwards, so they never meet the new slide's.
const OLD_TOP: u32 = u32::MAX - 2;

/// Pairs (old id, new id): forced `!!` names first, then equal names, then equal non-empty text.
#[must_use]
pub fn morph_pairs(a: &[PlacedShape], b: &[PlacedShape]) -> Vec<(u32, u32)> {
    // Pairs so far, and the shapes of each slide already used
    let (mut pairs, mut used_a, mut used_b) = (Vec::new(), HashSet::new(), HashSet::new());
    // Each pass matches by a weaker key, over the shapes still free
    for pass in 0..3 {
        let key = |s: &PlacedShape| -> Option<String> {
            let name = s.name.as_deref().filter(|n| !n.is_empty());
            match pass {
                0 => name.filter(|n| n.starts_with("!!")).map(str::to_owned),
                1 => name.map(str::to_owned),
                _ => s.text.as_deref().filter(|t| !t.trim().is_empty()).map(str::to_owned),
            }
        };
        // Candidates of the new slide by key, in their order
        let mut free: HashMap<String, std::collections::VecDeque<u32>> = HashMap::new();
        for shape in b {
            // Shapes without a key in this pass wait for a later one
            if let Some(k) = key(shape) {
                free.entry(k).or_default().push_back(shape.shape_id);
            }
        }
        for shape in a {
            if used_a.contains(&shape.shape_id) {
                continue;
            }
            let Some(queue) = key(shape).and_then(|k| free.get_mut(&k)) else { continue };
            while let Some(id) = queue.pop_front() {
                if used_b.insert(id) {
                    used_a.insert(shape.shape_id);
                    pairs.push((shape.shape_id, id));
                    break;
                }
            }
        }
    }
    pairs
}

/// Smoothstep, Morph's timing.
fn smooth(p: f64) -> f64 {
    let t = if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 };
    t * t * (3.0 - 2.0 * t)
}

fn state(opacity: f64) -> ShapeState {
    // Only the opacity varies
    ShapeState {
        visible: opacity > 0.0,
        opacity,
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

/// Moves and scales box `r` onto box `x` about the centre of `r`; a zero-size box keeps its size.
fn onto(r: BoxPt, x: BoxPt, opacity: f64) -> ShapeState {
    // Offset of the centres and the size ratio
    ShapeState {
        // Move the centre onto the partner's centre
        dx: x.x + x.w / 2.0 - (r.x + r.w / 2.0),
        dy: x.y + x.h / 2.0 - (r.y + r.h / 2.0),
        sx: if r.w > 0.0 { x.w / r.w } else { 1.0 },
        sy: if r.h > 0.0 { x.h / r.h } else { 1.0 },
        shape_box: Some(r),
        ..state(opacity)
    }
}

fn boxes(render: &SlideRender) -> HashMap<u32, BoxPt> {
    let area = |s: &PlacedShape| BoxPt { x: s.rect.x, y: s.rect.y, w: s.rect.w, h: s.rect.h };
    render.drawn.shapes.iter().map(|s| (s.shape_id, area(s))).collect()
}

fn tagged(item: &SceneItem, shape: u32) -> SceneItem {
    SceneItem { shape: Some(shape), ..item.clone() }
}

/// The combined scene of a Morph frame at progress `t` from slide `a` to slide `b`, and the state of its shapes.
#[must_use]
pub fn morph_scene(a: &SlideRender, b: &SlideRender, t: f64) -> (Scene, HashMap<u32, ShapeState>) {
    // Positions in between follow the same easing
    let s = smooth(t);
    let mut states = HashMap::new();
    let (box_a, box_b) = (boxes(a), boxes(b));
    let pairs = morph_pairs(&a.drawn.shapes, &b.drawn.shapes);
    let to_b: HashMap<u32, u32> = pairs.iter().copied().collect();
    let to_a: HashMap<u32, u32> = pairs.iter().map(|&(x, y)| (y, x)).collect();
    // Matched shapes: the old copy stays opaque for the first half while the new one covers it
    let old_opacity = if s < 0.5 { 1.0 } else { 2.0 * (1.0 - s) };
    let new_opacity = (2.0 * s).min(1.0);
    let lerp = |p: BoxPt, q: BoxPt| BoxPt {
        x: p.x + (q.x - p.x) * s,
        y: p.y + (q.y - p.y) * s,
        w: p.w + (q.w - p.w) * s,
        h: p.h + (q.h - p.h) * s,
    };
    // Where the shapes start, after background and decorations
    let (first_a, first_b) = (a.first_shape_item, b.first_shape_item);
    // The new slide's decorations, then the old background and decorations fading out over them
    let mut items: Vec<SceneItem> = b.scene.items.iter().take(first_b).cloned().collect();
    let ground = RectItem {
        x: 0.0,
        y: 0.0,
        w: a.scene.width,
        h: a.scene.height,
        fill: Some(Paint::Color(a.scene.background.clone().unwrap_or_else(|| "#ffffff".to_owned()))),
        ..RectItem::default()
    };
    items.push(tagged(&ItemKind::Rect(ground).into(), OLD_BG));
    items.extend(a.scene.items.iter().take(first_a).map(|it| tagged(it, OLD_DECOR)));
    states.insert(OLD_BG, state(1.0 - s));
    states.insert(OLD_DECOR, state(1.0 - s));
    // Old shapes: unmatched ones fade out, matched ones travel towards their partner's box
    for item in a.scene.items.iter().skip(first_a) {
        let Some(id) = item.shape else {
            items.push(tagged(item, OLD_DECOR));
            // An unmatched old shape only fades
            continue;
        };
        let renamed = OLD_TOP.saturating_sub(id);
        items.push(tagged(item, renamed));
        states.entry(renamed).or_insert_with(|| {
            let partner = to_b.get(&id).and_then(|p| box_b.get(p));
            match (box_a.get(&id), partner) {
                (Some(&ra), Some(&rb)) => onto(ra, lerp(ra, rb), old_opacity),
                _ => state(1.0 - s),
            }
        });
    }
    // New shapes: unmatched ones fade in, matched ones travel from their partner's box
    for item in b.scene.items.iter().skip(first_b) {
        items.push(item.clone());
        let Some(id) = item.shape else { continue };
        states.entry(id).or_insert_with(|| {
            let partner = to_a.get(&id).and_then(|p| box_a.get(p));
            match (partner, box_b.get(&id)) {
                (Some(&ra), Some(&rb)) => onto(rb, lerp(ra, rb), new_opacity),
                _ => state(s),
            }
        });
    }
    let scene = Scene { width: b.scene.width, height: b.scene.height, background: b.scene.background.clone(), items };
    (scene, states)
}
