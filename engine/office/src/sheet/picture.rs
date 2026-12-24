//! The pixels of a sheet's charts, shapes and pictures. The app draws the cells itself; for these it would need the
//! decoders, the fonts and the rasteriser, which only the engine has. `$SRC` let the browser draw them (`object-images.ts`).

use std::sync::{Arc, Mutex, OnceLock};

use vd_contracts::{
    Bitmap, CancelToken, DrawItem, DrawXform, Drawing, EngineError, SheetChart, SheetImage, SheetPicture,
};
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::image::PictureCache;
use vd_engine_base::scene::{
    BoxPt, ImageCache, ItemKind, RenderError, RenderOptions, Scene, SceneItem, ShapeState, rasterise_scene,
};

/// The cells show where nothing is drawn.
const TRANSPARENT: &str = "#00000000";
/// Half a turn: a picture that was turned by it is flipped both ways.
const HALF_TURN: f64 = 180.0;

/// What is drawn on one sheet.
#[derive(Default)]
pub(super) struct Placed {
    pub charts: Vec<SheetChart>,
    pub images: Vec<SheetImage>,
}

/// What drawing needs, and what was placed on each sheet so far.
pub struct SheetDrawing {
    fonts: Arc<FontDb>,
    images: ImageCache,
    /// Kept: charts are laid out once, not again for each picture of a sheet.
    pub(super) placed: Vec<OnceLock<Placed>>,
}

impl SheetDrawing {
    #[must_use]
    pub fn new(fonts: Arc<FontDb>, pictures: Arc<Mutex<PictureCache>>) -> Self {
        Self { fonts, images: ImageCache::new(pictures, true), placed: Vec::new() }
    }

    /// Draws one of the placed objects.
    pub(super) fn draw(
        &self,
        placed: &Placed,
        picture: SheetPicture,
        scale: f64,
        cancel: &CancelToken,
    ) -> Result<Bitmap, EngineError> {
        // The number comes from the app process
        let missing = || EngineError::Validation { field: "picture".into() };
        let at = |index: u32| usize::try_from(index).unwrap_or(usize::MAX);
        // A picture is a drawing with one item
        let single;
        let drawing = match picture {
            SheetPicture::Chart(index) => &placed.charts.get(at(index)).ok_or_else(missing)?.drawing,
            SheetPicture::Image(index) => {
                single = whole(placed.images.get(at(index)).ok_or_else(missing)?);
                &single
            }
        };
        self.rasterise(drawing, scale, cancel)
    }

    fn rasterise(&self, drawing: &Drawing, scale: f64, cancel: &CancelToken) -> Result<Bitmap, EngineError> {
        // The number of an item is where its state is found
        let items = (0u32..).zip(&drawing.items).map(|(index, item)| scene_item(index, item)).collect();
        let background = Some(TRANSPARENT.to_owned());
        let scene = Scene { width: drawing.width, height: drawing.height, background, items };
        // Turned shapes are the only ones with a state
        let state = |index: u32| {
            let index = usize::try_from(index).ok()?;
            transform_of(drawing.items.get(index)?).map(turned)
        };
        let options = RenderOptions { state: Some(&state), cancel: Some(cancel), ..RenderOptions::at(scale) };
        rasterise_scene(&scene, &options, &self.fonts, &self.images).map_err(|error| match error {
            RenderError::Cancelled => EngineError::Cancelled,
            RenderError::TooLarge => EngineError::OutOfMemory,
        })
    }
}

fn whole(image: &SheetImage) -> Drawing {
    let (w, h) = (image.rect.w, image.rect.h);
    // All of it, in the place that the file gives it
    let (mime, bytes) = (image.mime.clone(), image.bytes.clone());
    let item = DrawItem::Image { x: 0.0, y: 0.0, w, h, mime, bytes, crop: None, xf: None };
    Drawing { width: w, height: h, items: vec![item] }
}

/// The item for the rasteriser, which finds its state by `index`.
fn scene_item(index: u32, item: &DrawItem) -> SceneItem {
    // The same shapes as on a page
    let mut scene = SceneItem::from(item);
    scene.shape = Some(index);
    // The rasteriser keeps pictures upright, but it can flip them
    if let (ItemKind::Image(image), Some(xf)) = (&mut scene.kind, transform_of(item)) {
        let is_over = (xf.rot.rem_euclid(HALF_TURN * 2.0) - HALF_TURN).abs() < 1.0;
        (image.flip_h, image.flip_v) = (xf.flip_h != is_over, xf.flip_v != is_over);
    }
    scene
}

/// How a shape is turned; lines and texts are placed as they are.
fn transform_of(item: &DrawItem) -> Option<DrawXform> {
    match item {
        // The three that a file can turn
        DrawItem::Rect { xf, .. } | DrawItem::Path { xf, .. } | DrawItem::Image { xf, .. } => *xf,
        DrawItem::Line { .. } | DrawItem::Text { .. } => None,
    }
}

/// Flipped first, then turned, both about the centre of the shape.
fn turned(xf: DrawXform) -> ShapeState {
    let mirror = |is_flipped: bool| if is_flipped { -1.0 } else { 1.0 };
    // A box without a size stands for its centre
    let centre = BoxPt { x: xf.cx, y: xf.cy, w: 0.0, h: 0.0 };
    ShapeState {
        sx: mirror(xf.flip_h),
        sy: mirror(xf.flip_v),
        rotate: xf.rot,
        shape_box: Some(centre),
        // Nothing of an animation
        visible: true,
        opacity: 1.0,
        dx: 0.0,
        dy: 0.0,
        clip: None,
        mask: None,
        tints: Vec::new(),
    }
}
