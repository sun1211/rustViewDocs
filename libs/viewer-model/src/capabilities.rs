//! Platform and engine capabilities as data (`$SRC` `capabilities/capabilities.ts`, ADR 0004).

use std::collections::BTreeMap;
use vd_contracts::EngineCapabilities;

macro_rules! features {
    ($($variant:ident => $id:literal),+ $(,)?) => {
        /// Every feature the UI may show.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum ViewerFeature { $($variant),+ }

        /// All features, in `$SRC` order.
        pub const VIEWER_FEATURES: &[ViewerFeature] = &[$(ViewerFeature::$variant),+];

        impl ViewerFeature {
            /// The `$SRC` id.
            #[must_use]
            pub fn id(self) -> &'static str {
                todo!()
            }
        }
    };
}

features!(
    OpenWord => "open.word", OpenSheet => "open.sheet", OpenSlides => "open.slides",
    OpenPassword => "open.password", OpenLegacy => "open.legacy", ViewPaged => "view.paged",
    ViewReadMode => "view.read-mode", ViewDarkPaper => "view.dark-paper", ViewMarkup => "view.markup",
    ViewFieldCodes => "view.field-codes", Search => "search", Outline => "outline", Thumbnails => "thumbnails",
    TextSelection => "text-selection", Copy => "copy", LinksExternal => "links.external",
    SheetCharts => "sheet.charts", SheetImages => "sheet.images", SheetRecalc => "sheet.recalc",
    SheetCondFormat => "sheet.cond-format", SlidesShow => "slides.show", SlidesPresenter => "slides.presenter",
    SlidesTransitions => "slides.transitions", SlidesAnimations => "slides.animations",
    SlidesMedia => "slides.media", FontsSystem => "fonts.system", FontsEmbedded => "fonts.embedded",
    Print => "print", ExportPdf => "export.pdf", FileWatch => "file-watch", MultiWindow => "multi-window",
);

/// Support level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Full,
    Partial,
    None,
}

/// Support per feature. A declaration names some features; a derived map names all of them.
pub type PlatformCapabilities = BTreeMap<ViewerFeature, Support>;

/// What the platform declares, capped by what the engine can do.
#[must_use]
pub fn derive_capabilities(platform: &PlatformCapabilities, engine: &EngineCapabilities) -> PlatformCapabilities {
    todo!()
}

/// True when a feature is shown at all; only an explicit "none" hides it, as in `$SRC`.
#[must_use]
pub fn is_feature_visible(capabilities: &PlatformCapabilities, feature: ViewerFeature) -> bool {
    todo!()
}
