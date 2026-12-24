//! The charts and pictures of the sheet on screen: drawn by the engine, in the scale they are shown in, and only while they
//! are in view.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use vd_contracts::{Bitmap, CellRange, DocId, EngineError, Origin, RectCss, SheetPicture};
use vd_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobEnv, JobKey, JobSpec, Pool,
};

use crate::tiles::{ask, internal, workbook};
use crate::{SheetData, SheetView};

/// The most pixels of one picture (16 MB). At a high zoom it is drawn with fewer and stretched.
pub const MAX_PICTURE_PIXELS: f64 = 4.0 * 1024.0 * 1024.0;
/// The longest side: graphics cards take no more in one texture.
pub const MAX_PICTURE_SIDE: f64 = 8192.0;
/// Around the cells in view, in CSS px, so that a short scroll finds its pictures ready.
const MARGIN: f64 = 256.0;

/// A chart or picture as the engine drew it.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnPicture {
    /// Device pixels per CSS px; the size of the bitmap says it only roughly.
    pub scale: f64,
    pub bitmap: Bitmap,
}

/// What the screen showed last.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Looked {
    /// The cells that scroll; pictures lie over these only.
    pub body: Option<CellRange>,
    pub scale: f64,
}

fn job_key(doc: DocId, picture: SheetPicture) -> JobKey {
    // Its place among the charts or among the pictures
    let (kind, at) = match picture {
        SheetPicture::Chart(at) => ("chart", at),
        SheetPicture::Image(at) => ("image", at),
    };
    JobKey(format!("sheet.picture/{}/{kind}/{at}", doc.0))
}

/// The scale a picture of this size is drawn in, when `wanted` is that of the screen.
fn scale_for(rect: &RectCss, wanted: f64) -> f64 {
    let by_area = (MAX_PICTURE_PIXELS / (rect.w * rect.h).max(1.0)).sqrt();
    let by_side = MAX_PICTURE_SIDE / rect.w.max(rect.h).max(1.0);
    wanted.min(by_area).min(by_side)
}

/// Everything that is drawn on a sheet, with its place.
fn objects(data: &SheetData) -> impl Iterator<Item = (SheetPicture, &RectCss)> {
    let charts = (0u32..).zip(&data.objects.charts).map(|(at, chart)| (SheetPicture::Chart(at), &chart.rect));
    charts.chain((0u32..).zip(&data.objects.images).map(|(at, image)| (SheetPicture::Image(at), &image.rect)))
}

/// The pictures in view, each with its scale.
fn wanted(data: &SheetData, looked: &Looked) -> Vec<(SheetPicture, f64)> {
    let Some(body) = looked.body.filter(|_| looked.scale > 0.0) else { return Vec::new() };
    let metrics = &data.metrics;
    // The cells in view as a part of the sheet
    let (x0, y0) = (metrics.col_x(body.first_col) - MARGIN, metrics.row_y(body.first_row) - MARGIN);
    let x1 = metrics.col_x(body.last_col.saturating_add(1)) + MARGIN;
    let y1 = metrics.row_y(body.last_row.saturating_add(1)) + MARGIN;
    let is_near = |rect: &RectCss| rect.x < x1 && rect.x + rect.w > x0 && rect.y < y1 && rect.y + rect.h > y0;
    // Each in the scale of the screen, or as large as it may be
    objects(data).filter(|(_, rect)| is_near(rect)).map(|(at, rect)| (at, scale_for(rect, looked.scale))).collect()
}

/// Lets the pictures follow what is on screen: asks for the missing ones and drops those that left.
pub(crate) fn follow(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let handle = workbook(ctx, doc)?.handle.clone();
    let view = ctx.document_mut::<SheetView>(doc)?;
    let (Some(sheet), Some(data)) = (view.sheet, view.data.clone()) else { return Ok(()) };
    let wanted = wanted(&data, &view.looked);
    let is_wanted = |picture: &SheetPicture| wanted.iter().any(|(at, _)| at == picture);
    // 1. Scrolled away
    let pictures = Arc::make_mut(&mut view.pictures);
    pictures.retain(|at, _| is_wanted(at));
    let left: Vec<SheetPicture> = view.drawing.keys().copied().filter(|at| !is_wanted(at)).collect();
    view.drawing.retain(|at, _| is_wanted(at));
    // 2. New, or shown in another scale. The old one stays until the new one is there
    let is_missing = |(at, scale): &(SheetPicture, f64)| view.drawing.insert(*at, *scale) != Some(*scale);
    let missing: Vec<(SheetPicture, f64)> = wanted.iter().copied().filter(is_missing).collect();
    for picture in left {
        ctx.cancel_job(&job_key(doc, picture));
    }
    for (picture, scale) in missing {
        let handle = handle.clone();
        let run = move |env: &JobEnv<'_>| {
            let result = Some(ask(&handle, env, |book| book.picture(sheet, picture, scale, env.cancel)));
            CommandRequest::of::<PictureRead>(PictureParams { doc, sheet, picture, scale, result })
        };
        // A newer scale replaces an older one
        let key = Some(job_key(doc, picture));
        ctx.start_job(JobSpec { pool: Pool::Io, key, name: "draw a picture", run: Box::new(run) });
    }
    Ok(())
}

/// Drops every picture: another sheet comes, or another version of this one.
pub(crate) fn clear(ctx: &mut Ctx<'_>, doc: DocId) -> Result<(), CommandError> {
    let view = ctx.document_mut::<SheetView>(doc)?;
    view.pictures = Arc::default();
    // What is still being drawn is not waited for
    for picture in std::mem::take(&mut view.drawing).into_keys() {
        ctx.cancel_job(&job_key(doc, picture));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct PictureParams {
    doc: DocId,
    sheet: u32,
    picture: SheetPicture,
    scale: f64,
    #[serde(skip)]
    result: Option<Result<Bitmap, EngineError>>,
}

struct PictureRead;

impl Command for PictureRead {
    const ID: &'static str = "sheet.pictureRead";
    type Params = PictureParams;
    type Output = ();

    fn metadata() -> CommandMeta {
        internal(&[Origin::Job])
    }

    fn run(ctx: &mut Ctx<'_>, params: PictureParams) -> Result<(), CommandError> {
        let PictureParams { doc, sheet, picture, scale, result } = params;
        // Closed, scrolled away or zoomed meanwhile
        let Ok(view) = ctx.document_mut::<SheetView>(doc) else { return Ok(()) };
        if view.sheet != Some(sheet) || view.drawing.get(&picture) != Some(&scale) {
            return Ok(());
        }
        // One that cannot be drawn is left out, and not asked for again
        if let Some(Ok(bitmap)) = result {
            Arc::make_mut(&mut view.pictures).insert(picture, DrawnPicture { scale, bitmap });
        }
        Ok(())
    }
}

pub(crate) fn install(installer: &mut Installer) -> Result<(), InstallError> {
    installer.command::<PictureRead>()
}
