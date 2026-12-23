//! What the desktop app supports.
// Ported: $SRC apps/desktop/src/engine/platform.ts

use vd_viewer_model::capabilities::{PlatformCapabilities, Support, ViewerFeature as F};

/// Print, PDF export, the presenter view, read mode, system fonts and more than one window are not built.
const SUPPORTED: &[F] = &[
    F::OpenWord,
    F::OpenSheet,
    F::OpenSlides,
    F::OpenPassword,
    F::OpenLegacy,
    F::ViewPaged,
    F::ViewDarkPaper,
    F::ViewMarkup,
    F::ViewFieldCodes,
    F::Search,
    F::Outline,
    F::Thumbnails,
    F::TextSelection,
    F::Copy,
    F::LinksExternal,
    F::SheetCharts,
    F::SheetImages,
    F::SheetRecalc,
    F::SheetCondFormat,
    F::SlidesShow,
    F::SlidesTransitions,
    F::SlidesAnimations,
    F::SlidesMedia,
    F::FontsEmbedded,
    F::FileWatch,
];

/// The declaration of the desktop; the engine's own answer caps it.
#[must_use]
pub fn desktop_platform() -> PlatformCapabilities {
    SUPPORTED.iter().map(|feature| (*feature, Support::Full)).collect()
}
