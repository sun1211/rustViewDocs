//! The texture painter: a bitmap is drawn at its pixel size divided by the pixel ratio, on a whole device pixel.

use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, TextureOptions, Vec2, pos2, vec2};

/// An opaque bitmap made by a function of (x, y).
pub fn bitmap(width: usize, height: usize, pixel: impl Fn(usize, usize) -> Color32) -> egui::ColorImage {
    let pixels = (0..width * height).map(|i| pixel(i % width, i / width)).collect();
    egui::ColorImage::new([width, height], pixels)
}

/// One-pixel checkerboard: any resampling turns it grey.
pub fn checker(x: usize, y: usize) -> Color32 {
    if (x + y) % 2 == 0 { Color32::BLACK } else { Color32::WHITE }
}

/// A page of one-pixel lines, horizontal and vertical, with a colour ramp so a shifted tile cannot match by accident.
pub fn lines(x: usize, y: usize) -> Color32 {
    if y % 4 == 0 || x % 7 == 0 {
        Color32::from_rgb((x % 251) as u8, (y % 241) as u8, 40)
    } else {
        Color32::WHITE
    }
}

/// Uploads without filtering or mipmaps.
pub fn upload(ctx: &egui::Context, name: &str, image: egui::ColorImage) -> TextureHandle {
    ctx.load_texture(name, image, TextureOptions::NEAREST)
}

/// The rectangle in points that covers exactly the bitmap's pixels, with its corner on a device pixel.
pub fn exact_rect(origin_px: Pos2, size_px: [usize; 2], pixels_per_point: f32) -> Rect {
    // Snap in device pixels, then convert: snapping in points would land between pixels at 1.5×
    let corner = pos2(origin_px.x.round() / pixels_per_point, origin_px.y.round() / pixels_per_point);
    let size: Vec2 = vec2(size_px[0] as f32, size_px[1] as f32) / pixels_per_point;
    Rect::from_min_size(corner, size)
}

/// Draws the whole texture into the rectangle.
pub fn draw(painter: &egui::Painter, texture: &TextureHandle, rect: Rect) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), rect, whole, Color32::WHITE);
}
