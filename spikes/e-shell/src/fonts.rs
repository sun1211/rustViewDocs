//! The two UI font choices of SD9: the system font, mapped and not copied, or the bundled Inter.

use eframe::egui::{FontData, FontDefinitions, FontFamily, FontTweak};
use eframe::epaint::text::VariationCoords;
use std::sync::Arc;

/// Family of the 500 weight (labels, buttons, tabs, titles); `Proportional` is the 400 weight.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// Maps a file for the life of the process.
fn map(path: &str) -> Result<&'static [u8], String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    // SAFETY: a read-only mapping of a system font; the OS replaces fonts by rename, never in place
    let map = unsafe { memmap2::Mmap::map(&file) }.map_err(|e| e.to_string())?;
    Ok(&Box::leak(Box::new(map))[..])
}

pub fn definitions(system: bool) -> Result<FontDefinitions, String> {
    let mut defs = FontDefinitions::default();
    let (regular, medium_data) = if system {
        // macOS system font: one variable file, the weight picked by its `wght` axis
        let bytes = map("/System/Library/Fonts/SFNS.ttf")?;
        let face = |weight: f32| {
            FontData::from_static(bytes)
                .tweak(FontTweak { coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() })
        };
        (face(400.0), face(500.0))
    } else {
        (
            FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf")),
            FontData::from_static(include_bytes!("../assets/Inter-Medium.ttf")),
        )
    };
    defs.font_data.insert("ui-400".into(), Arc::new(regular));
    defs.font_data.insert("ui-500".into(), Arc::new(medium_data));
    // egui's own fonts stay behind as fallbacks for missing glyphs
    let fallbacks = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    defs.families.entry(FontFamily::Proportional).or_default().insert(0, "ui-400".into());
    defs.families.insert(medium(), std::iter::once("ui-500".to_string()).chain(fallbacks).collect());
    Ok(defs)
}
