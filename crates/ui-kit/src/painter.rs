//! Pixel-exact pictures (ARCHITECTURE §9.3, spike B): a bitmap of the engine is uploaded once and drawn at its own size
//! in device pixels, with its corner on a whole device pixel. Then every texel is one pixel of the screen.
//! The window must be made without dithering, which would change the pixels again.

use eframe::egui::epaint::RectShape;
use eframe::egui::{
    Color32, ColorImage, Context, CornerRadius, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2,
};
use vd_contracts::Bitmap;

use crate::style::app::{NO_TINT, WHOLE_TEXTURE};
use crate::theme::DEVICE_PIXEL;

/// Uploads a bitmap without filter and mipmaps. `None` for one that has no pixels, whose bytes do not fit its size or
/// that is larger than the graphics card takes: `egui` would end the program for each of them.
pub fn upload(ctx: &Context, name: &str, bitmap: &Bitmap) -> Option<TextureHandle> {
    let size = [usize::try_from(bitmap.width).ok()?, usize::try_from(bitmap.height).ok()?];
    // Four bytes per pixel, reckoned without overflow
    let bytes = size[0].checked_mul(size[1])?.checked_mul(size_of::<Color32>())?;
    let largest = ctx.input(|input| input.max_texture_side);
    if bytes == 0 || bytes != bitmap.rgba.len() || size[0].max(size[1]) > largest {
        return None;
    }
    // The engine gives straight alpha, `egui` wants it premultiplied
    let image = ColorImage::from_rgba_unmultiplied(size, &bitmap.rgba);
    Some(ctx.load_texture(name, image, TextureOptions::NEAREST))
}

/// `at` moved to the nearest corner of a device pixel.
pub fn snap_to_pixel(at: Pos2, pixels_per_point: f32) -> Pos2 {
    // Rounded in device pixels: whole points lie between two of them at 1.5×
    pos2((at.x * pixels_per_point).round(), (at.y * pixels_per_point).round()) / pixels_per_point
}

/// The place where a texture is seen pixel by pixel: its own size, from the device pixel nearest to `corner`.
pub fn exact_rect(texture: &TextureHandle, corner: Pos2, pixels_per_point: f32) -> Rect {
    Rect::from_min_size(snap_to_pixel(corner, pixels_per_point), texture.size_vec2() / pixels_per_point)
}

/// The place of a texture that stands for `area`: exact when it has as many pixels as the area, else stretched over it.
/// During a zoom the bitmap of the scale before is shown that way until the new one is there.
pub fn fit_rect(texture: &TextureHandle, area: Rect, pixels_per_point: f32) -> Rect {
    let missing = (area.size() * pixels_per_point - texture.size_vec2()).abs();
    // The engine rounds the size of a bitmap up, so it has less than a pixel more; another scale differs by a pixel at least
    if missing.max_elem() >= DEVICE_PIXEL { area } else { exact_rect(texture, area.min, pixels_per_point) }
}

/// A texture and its place on the screen.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub texture: &'a TextureHandle,
    pub rect: Rect,
}

/// Draws a picture as it is.
pub fn paint_picture(painter: &Painter, picture: Picture<'_>, radius: CornerRadius) {
    let shape = RectShape::filled(picture.rect, radius, NO_TINT);
    painter.add(shape.with_texture(picture.texture.id(), WHOLE_TEXTURE));
}

/// Draws the part of a picture in `area` again, multiplied with `tint` (`mix-blend-mode: multiply`): white takes the tint
/// and black stays black. `area` lies on whole device pixels.
pub fn paint_tinted(painter: &Painter, picture: Picture<'_>, area: Rect, radius: CornerRadius, tint: Color32) {
    let part = picture.rect.intersect(area);
    if !part.is_positive() {
        return;
    }
    // The same texels as below the mark, so the text does not move
    let to_uv = |at: Pos2| ((at - picture.rect.min) / picture.rect.size()).to_pos2();
    let uv = Rect::from_min_max(to_uv(part.min), to_uv(part.max));
    // Only a mark that lies in one picture has round corners; the parts of the others must meet
    let radius = if part == area { radius } else { CornerRadius::ZERO };
    painter.add(RectShape::filled(part, radius, tint).with_texture(picture.texture.id(), uv));
}

/// The colour to multiply with for a layer of `color` with an `opacity`.
pub fn multiply_tint(color: Color32, opacity: f32) -> Color32 {
    NO_TINT.lerp_to_gamma(color, opacity)
}
