//! The pictures for `cargo xtask design`: every component in a window of its own, light and dark, drawn offscreen.

use std::path::Path;

use eframe::egui::{Frame, Ui};
use egui_kittest::Harness;
use vd_ui_kit::theme::{AppTheme, ColorToken};
use vd_ui_kit::widgets::{Look, prepare_context};

use crate::parts::{DesignPart, design_parts};

/// The space around a component, as in the examples of the design.
const AROUND: f32 = 12.0;

/// One component on the canvas of the theme, as a PNG file.
fn save(part: &DesignPart, theme: AppTheme, file: &Path) -> Result<(), String> {
    // Nothing moves, so the picture is the same every time
    let look = Look { theme, reduced_motion: true };
    let canvas = ColorToken::Canvas.color32(theme);
    let draw = part.draw;
    let app = move |ui: &mut Ui| {
        ui.painter().rect_filled(ui.ctx().content_rect(), 0.0, canvas);
        Frame::NONE.inner_margin(AROUND).show(ui, |ui| draw(ui, look));
    };
    let fonts = vd_ui_kit::fonts::definitions(vd_ui_kit::fonts::bundled_inter());
    // No window: the frames are drawn into a picture
    let mut harness = Harness::builder()
        .with_size(part.size)
        .with_context_setup(move |ctx| {
            ctx.set_fonts(fonts);
            prepare_context(ctx);
        })
        .wgpu()
        .build_ui(app);
    // Fonts, then sizes that are only known after a first frame
    harness.run_steps(4);
    harness.render()?.save(file).map_err(|error| format!("{}: {error}", file.display()))
}

/// Writes `<component>-light.png` and `<component>-dark.png` for each component into `folder`, which exists.
pub fn write(folder: &Path) -> Result<(), String> {
    for part in design_parts() {
        // One picture for each theme
        for (theme, name) in [(AppTheme::Light, "light"), (AppTheme::Dark, "dark")] {
            save(&part, theme, &folder.join(format!("{}-{name}.png", part.name)))?;
        }
    }
    Ok(())
}
