//! The drawing core shared by Slides, Word and Sheet (`$SRC` `slides/render.ts`, the drawing part): a DrawingML
//! shape tree becomes scene items, text runs, links and hit areas. The slide walk itself arrives with the Slides
//! reader.

mod frame;
mod query;
mod shape;
mod shapes;
mod text;
mod theme;

pub use query::{Placeholder, all_desc, find_desc, ph_of};
pub(crate) use shapes::coord;
pub use shapes::{Placement, Pt, ellipse_path, is_ellipse, is_line, is_round, poly_path, polygon, polygon_names};
pub use theme::{Fill, FillCrop, LineSpec, Theme, color_of, fill_of, line_of};

use std::collections::HashSet;
use std::sync::Arc;

use vd_contracts::{EngineError, LinkRegion, MediaItem, RectPt, TextRun, WarningCode};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::opc::{OpcPackage, Relationship};
use vd_engine_base::package::xml::{XNode, kid, path};
use vd_engine_base::scene::SceneItem;

/// Items one drawing may hold: many frames can point at one large SmartArt drawing.
pub const MAX_DRAWN_ITEMS: usize = 200_000;

/// A shape on the slide, for hit testing and animation targeting.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedShape {
    pub shape_id: u32,
    pub rect: RectPt,
    pub link: Option<LinkRegion>,
    /// The shape's name and text, used to match shapes between slides.
    pub name: Option<String>,
    pub text: Option<String>,
}

/// Everything a drawing produces.
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    pub items: Vec<SceneItem>,
    pub links: Vec<LinkRegion>,
    pub runs: Vec<TextRun>,
    pub shapes: Vec<PlacedShape>,
    pub media: Vec<MediaItem>,
    /// What was skipped, with how often.
    pub warnings: Vec<(WarningCode, u32)>,
    /// Font families asked for, in the order first seen.
    pub fonts: Vec<String>,
    seen_fonts: HashSet<String>,
}

impl Drawn {
    pub(crate) fn warn(&mut self, code: WarningCode) {
        // One entry per code
        match self.warnings.iter_mut().find(|(c, _)| *c == code) {
            Some((_, n)) => *n = n.saturating_add(1),
            None => self.warnings.push((code, 1)),
        }
    }

    pub(crate) fn use_font(&mut self, family: &str) {
        if self.seen_fonts.insert(family.to_owned()) {
            self.fonts.push(family.to_owned());
        }
    }
}

/// Where a shape sits when the host draws its text: the box, its turn and its flips.
#[derive(Clone, Copy, Debug)]
pub struct ShapeBox {
    pub rect: RectPt,
    pub rot: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// What a host that lays shape text out itself (Word text boxes) hands back.
#[derive(Clone, Debug, Default)]
pub struct HostText {
    pub items: Vec<SceneItem>,
    pub runs: Vec<TextRun>,
    pub links: Vec<LinkRegion>,
}

/// Draws the text of a shape that has no `txBody`; `None` when the shape has no text for the host.
pub type ShapeTextHook<'h> = dyn FnMut(&XNode, ShapeBox) -> Option<HostText> + 'h;

/// Maps a group's child space into the drawing: child units scale, then the child origin lands on (ox, oy).
#[derive(Clone, Copy, Debug)]
pub struct GroupMap {
    pub ox: f64,
    pub oy: f64,
    pub sx: f64,
    pub sy: f64,
}

impl GroupMap {
    pub const IDENTITY: Self = Self { ox: 0.0, oy: 0.0, sx: 1.0, sy: 1.0 };
}

/// What a drawing reads from. A slide adds its layout, master and the deck's slide list.
pub struct DrawContext<'a, 'h> {
    pub pkg: &'a mut OpcPackage,
    /// The part being drawn; relationships resolve against it.
    pub part: String,
    pub theme: &'a Theme,
    pub fonts: &'a FontDb,
    pub slide_index: usize,
    pub layout_ph: Vec<&'a XNode>,
    pub master_ph: Vec<&'a XNode>,
    /// The master's `p:txStyles`.
    pub master_styles: Option<&'a XNode>,
    /// Slide parts in order, for links that jump to a slide.
    pub slide_parts: &'a [String],
    pub max_media_bytes: u64,
    pub host_text: Option<&'a mut ShapeTextHook<'h>>,
    /// The shape id stamped on every item drawn for it.
    pub(crate) shape: Option<u32>,
    /// Inside a graphic frame (SmartArt), the frame's id owns every item and hit area.
    pub(crate) owner: Option<u32>,
    pub out: Drawn,
}

impl<'a, 'h> DrawContext<'a, 'h> {
    /// A context outside any slide: no masters, layouts or slides.
    // No shape yet and no host: the slide walk and Word set those
    pub fn new(pkg: &'a mut OpcPackage, part: &str, theme: &'a Theme, fonts: &'a FontDb) -> Self {
        Self {
            // Shapes read pictures and charts through the package
            pkg,
            part: part.to_owned(),
            theme,
            fonts,
            slide_index: 0,
            layout_ph: Vec::new(),
            master_ph: Vec::new(),
            master_styles: None,
            // Without a slide list no link can jump to a slide
            slide_parts: &[],
            max_media_bytes: 0,
            host_text: None,
            // Items are untagged until a shape is being drawn
            shape: None,
            owner: None,
            out: Drawn::default(),
        }
    }

    /// Adds an item, tagged with the owning frame or the current shape.
    pub(crate) fn emit(&mut self, mut item: SceneItem) {
        // Past the limit the rest of the drawing is dropped
        if self.out.items.len() >= MAX_DRAWN_ITEMS {
            return;
        }
        if let Some(tag) = self.owner.or(self.shape) {
            item.shape = Some(tag);
        }
        // The frame or shape id lets the show animate these items together
        self.out.items.push(item);
    }

    /// Records a shape for hit testing, unless a frame that holds it is already recorded.
    pub(crate) fn place(&mut self, shape: PlacedShape) {
        if self.owner.is_none() {
            self.out.shapes.push(shape);
        }
    }

    /// The relationship `id` of the part being drawn.
    pub(crate) fn rel(&mut self, id: Option<&str>) -> Result<Option<Relationship>, EngineError> {
        // An empty id names nothing
        match id.filter(|id| !id.is_empty()) {
            Some(id) => self.pkg.rel_by_id(&self.part, id),
            None => Ok(None),
        }
    }

    /// Draws the children of a shape tree in document order (the z-order).
    ///
    /// # Errors
    /// A part a shape needs that is corrupt or over a limit.
    pub fn draw_tree(&mut self, tree: Option<&XNode>, map: GroupMap, depth: u32) -> Result<(), EngineError> {
        frame::draw_tree(self, tree, map, depth)
    }
}

/// Draws a SmartArt drawing part's shape tree at the origin, outside any slide (Word stores SmartArt the same way).
///
/// # Errors
/// A part a shape needs that is corrupt or over a limit.
pub fn draw_diagram(
    pkg: &mut OpcPackage,
    part: &str,
    tree: &XNode,
    theme: &Theme,
    fonts: &FontDb,
) -> Result<Drawn, EngineError> {
    let mut context = DrawContext::new(pkg, part, theme, fonts);
    context.draw_tree(Some(tree), GroupMap::IDENTITY, 1)?;
    Ok(context.out)
}

/// Draws a Word shape tree (a group, a lone shape or a canvas) into its frame; `host_text` lays the text boxes out.
///
/// # Errors
/// A part a shape needs that is corrupt or over a limit.
pub fn draw_shape_tree(
    pkg: &mut OpcPackage,
    part: &str,
    tree: &XNode,
    root: GroupMap,
    theme: &Theme,
    fonts: &FontDb,
    host_text: &mut ShapeTextHook<'_>,
) -> Result<Drawn, EngineError> {
    let mut context = DrawContext::new(pkg, part, theme, fonts);
    context.host_text = Some(host_text);
    // The tree itself is level 0
    context.draw_tree(Some(tree), root, 1)?;
    Ok(context.out)
}

/// The shape tree of a drawing part, when the part is a SmartArt drawing.
///
/// # Errors
/// A corrupt or oversized part.
pub fn diagram_tree(pkg: &mut OpcPackage, part: &str) -> Result<Option<Arc<XNode>>, EngineError> {
    let root = pkg.xml(part)?;
    Ok(kid(root.as_deref(), "spTree").cloned().map(Arc::new))
}

/// The background colour of a slide, layout or master: its fill, else the colour of its style reference.
#[must_use]
pub fn background(node: Option<&XNode>, theme: &Theme) -> Option<String> {
    let bg = path(node, &["cSld", "bg"]);
    match fill_of(kid(bg, "bgPr"), theme, None) {
        Some(Fill::Solid(color)) => Some(color),
        // A gradient counts as its first stop
        Some(Fill::Gradient(g)) => g.stops.first().map(|s| s.color.clone()),
        _ => color_of(kid(bg, "bgRef"), theme, None),
    }
}
