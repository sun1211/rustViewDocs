//! The page display list: what an interpreter records and the rasteriser paints. Geometry is in page space (points,
//! origin top-left, y down), so one list serves every render scale and tile. Nothing here knows about PDF objects:
//! vector and design documents record the same list.
// Ported: $SRC packages/engine-ts/src/pdf/display.ts
// Engine: $PDFCRAFT hayro-interpret device.rs (the Device trait); here the calls are recorded instead of painted.

use std::sync::Arc;

use vd_engine_base::image::JpegScale;

use crate::geometry::{Matrix, PdfPath};
use crate::raster::shrink_image;

/// sRGB bytes.
pub type Rgb = [u8; 3];

/// A box as [x0, y0, x1, y1].
pub type BoxArray = [f64; 4];

/// The separable blend modes drawn (others fall back to Normal).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
}

/// A clip: a path intersected with the parent clip.
#[derive(Debug)]
pub struct Clip {
    pub path: Arc<PdfPath>,
    pub even_odd: bool,
    pub parent: Option<Arc<Clip>>,
}

impl Drop for Clip {
    /// A chain of clips can be as long as the page has operators: it is taken apart in a loop, not by recursion.
    fn drop(&mut self) {
        let mut next = self.parent.take();
        // Only links nobody else holds are freed here; the first shared one ends the walk
        while let Some(mut clip) = next.and_then(Arc::into_inner) {
            next = clip.parent.take();
        }
    }
}

/// A decoded image: straight-alpha RGBA. A stencil mask has zero colour and the coverage in alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfImage {
    pub width: u32,
    pub height: u32,
    pub stencil: bool,
    pub rgba: Arc<[u8]>,
}

/// Where the pixels of an image op come from.
#[derive(Clone, Debug)]
pub enum ImageData {
    /// Already decoded.
    Ready(Arc<PdfImage>),
    /// Decoded on first paint: the number is the recorder's own, resolved through [`ImageSource`].
    Deferred(usize),
}

/// Decodes the deferred images of a display list.
pub trait ImageSource {
    /// The pixels, or `None` when the image cannot be decoded (it is then skipped). With a reducible image and a
    /// reduction above full, the picture comes at that fraction of its size.
    fn load(&self, id: usize, scale: JpegScale) -> Option<PdfImage>;

    /// The picture shrunk by an integer factor; a source that keeps pictures keeps these too.
    fn shrunk(&self, _id: usize, img: &PdfImage, factor: u32) -> PdfImage {
        shrink_image(img, factor)
    }
}

/// An image as an op names it.
#[derive(Clone, Debug)]
pub struct ImageRef {
    pub width: f64,
    pub height: f64,
    /// Whether the source can give the picture at a reduced size (a JPEG with no mask).
    pub reducible: bool,
    pub data: ImageData,
}

/// Colour (0..255 per channel, fractions kept: a blend mode can enlarge them) and coverage (0..1) at a point of a
/// shading's own space.
pub type ColorAt = Box<dyn Fn(f64, f64) -> ([f64; 3], f64) + Send + Sync>;

/// A shading given as a colour lookup.
pub struct FunctionShading {
    pub color_at: ColorAt,
    /// Shading-space bounding box, if any.
    pub bbox: Option<BoxArray>,
    /// Colour painted where the shading has no value.
    pub background: Option<Rgb>,
}

impl std::fmt::Debug for FunctionShading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FunctionShading").field("bbox", &self.bbox).finish_non_exhaustive()
    }
}

/// A triangle mesh shading: vertices x, y with RGB per vertex.
#[derive(Debug)]
pub struct MeshShading {
    /// Per triangle: x0 y0 r0 g0 b0 x1 y1 r1 g1 b1 x2 y2 r2 g2 b2.
    pub triangles: Vec<f32>,
    pub bbox: Option<BoxArray>,
    pub background: Option<Rgb>,
}

/// Any shading.
#[derive(Clone, Debug)]
pub enum Shading {
    Function(Arc<FunctionShading>),
    Mesh(Arc<MeshShading>),
}

/// A tiling pattern: its cell content as ops in pattern space, repeated over the plane.
#[derive(Debug)]
pub struct TilingPattern {
    pub bbox: BoxArray,
    pub xstep: f64,
    pub ystep: f64,
    /// Pattern space → page space.
    pub matrix: Matrix,
    pub ops: Vec<DisplayOp>,
    /// Uncoloured patterns take the colour of the fill that uses them.
    pub uncolored: bool,
}

/// How a fill or stroke is coloured.
#[derive(Clone, Debug)]
pub enum Paint {
    Rgb(Rgb),
    Tiling {
        pattern: Arc<TilingPattern>,
        color: Rgb,
    },
    /// A colour function in its own space (gradients of vector art).
    Shader {
        shading: Arc<FunctionShading>,
        matrix: Matrix,
    },
}

/// A soft mask: a group of ops whose luminosity or alpha becomes the mask.
#[derive(Debug)]
pub struct SoftMask {
    pub luminosity: bool,
    pub ops: Vec<DisplayOp>,
    /// Backdrop colour for luminosity masks (default black).
    pub backdrop: Rgb,
    /// The mask's value is reversed (vector art's Invert Mask).
    pub invert: bool,
    /// Group bounding box in page space.
    pub bounds: Option<BoxArray>,
}

/// A filter run on a group's pixels. Distances are in page units (points).
#[derive(Clone, Debug)]
pub enum GroupFilter {
    /// The content itself blurred with a Gaussian of `sigma`.
    Blur { sigma: f64 },
    /// A shadow under the content.
    Shadow {
        dx: f64,
        dy: f64,
        sigma: f64,
        color: Rgb,
        opacity: f64,
        blend: BlendMode,
        spread: f64,
        /// The shadow is removed where the content itself is opaque.
        knockout: bool,
    },
    /// An inner shadow over the content, inside its outline.
    InnerShadow { dx: f64, dy: f64, sigma: f64, spread: f64, color: Rgb, opacity: f64, blend: BlendMode },
    /// What is already drawn under `shape` is blurred and drawn under the content, inside the shape.
    BackdropBlur { sigma: f64, shape: Arc<PdfPath>, even_odd: bool },
    /// An inner glow over the content, from the edge or from the centre.
    InnerGlow { sigma: f64, color: Rgb, opacity: f64, blend: BlendMode, center: bool },
    /// The content's edge faded inward.
    Feather { sigma: f64 },
}

/// How the operands of a boolean op are combined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanOp {
    Union,
    Subtract,
    Intersect,
    Exclude,
}

/// A drawing operation: the clip, constant alpha, blend mode and soft mask in force, and what is drawn.
#[derive(Debug)]
pub struct DisplayOp {
    pub clip: Option<Arc<Clip>>,
    pub alpha: f64,
    pub blend: BlendMode,
    pub mask: Option<Arc<SoftMask>>,
    pub kind: OpKind,
}

/// What an op draws.
#[derive(Debug)]
pub enum OpKind {
    Fill {
        path: Arc<PdfPath>,
        even_odd: bool,
        paint: Paint,
    },
    Stroke {
        path: Arc<PdfPath>,
        width: f64,
        cap: f64,
        join: f64,
        miter: f64,
        dash: Vec<f64>,
        phase: f64,
        paint: Paint,
    },
    Image {
        image: ImageRef,
        matrix: Matrix,
        color: Rgb,
        interpolate: bool,
    },
    Shade {
        shading: Shading,
        matrix: Matrix,
    },
    /// A transparency group: members on a transparent layer, filtered, then composited.
    Group {
        ops: Vec<DisplayOp>,
        filters: Vec<GroupFilter>,
        bounds: Option<BoxArray>,
    },
    /// A boolean operation: the combined alpha of the operands masks the content.
    Boolean {
        op: BooleanOp,
        operands: Vec<Vec<DisplayOp>>,
        content: Vec<DisplayOp>,
        bounds: Option<BoxArray>,
    },
}

/// A fully interpreted page.
#[derive(Debug, Default)]
pub struct PageDisplay {
    /// Page size in points.
    pub width: f64,
    pub height: f64,
    pub ops: Vec<DisplayOp>,
}
