//! The UI font (chrome only) in the order of ARCHITECTURE SD9: Inter when installed, else the system font, else the
//! bundled Inter. Document fonts are the `@viewdocs/fonts` pack and are not set here.
//! Finding and mapping an installed file is platform code; this module only orders what it is given.

use std::sync::Arc;

use eframe::egui::{FontData, FontDefinitions, FontFamily};

/// Where the UI font comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiFontSource {
    InstalledInter,
    System,
    BundledInter,
}

/// The two weights of the design: 400 for text, 500 for labels and titles.
pub struct Faces {
    pub regular: FontData,
    pub medium: FontData,
}

/// Names of the two faces inside `egui`.
const REGULAR: &str = "ui-400";
const MEDIUM: &str = "ui-500";

/// The bundled Inter 4.1 (OFL, `assets/ATTRIBUTION.md`), the fallback.
pub fn bundled_inter() -> Faces {
    // Compiled in, so the fallback cannot be missing
    Faces {
        regular: FontData::from_static(include_bytes!("../../../../assets/fonts/inter/Inter-Regular.ttf")),
        medium: FontData::from_static(include_bytes!("../../../../assets/fonts/inter/Inter-Medium.ttf")),
    }
}

/// The faces to use, by the order of SD9.
pub fn choose(installed_inter: Option<Faces>, system: Option<Faces>) -> (UiFontSource, Faces) {
    // First found wins; the bundled faces are always there
    let installed = installed_inter.map(|faces| (UiFontSource::InstalledInter, faces));
    let system = system.map(|faces| (UiFontSource::System, faces));
    installed.or(system).unwrap_or_else(|| (UiFontSource::BundledInter, bundled_inter()))
}

/// The family of the 500 weight; `FontFamily::Proportional` is the 400 weight.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// The `egui` font set with these faces first.
pub fn definitions(faces: Faces) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // egui's own fonts stay behind as fallbacks for characters the UI face lacks
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.font_data.insert(REGULAR.to_owned(), Arc::new(faces.regular));
    fonts.font_data.insert(MEDIUM.to_owned(), Arc::new(faces.medium));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, REGULAR.to_owned());
    // The 500 family has no `egui` face of its own, so it gets the same fallbacks
    let medium_family = std::iter::once(MEDIUM.to_owned()).chain(fallbacks).collect();
    fonts.families.insert(medium(), medium_family);
    fonts
}
