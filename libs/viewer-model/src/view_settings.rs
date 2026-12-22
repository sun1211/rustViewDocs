//! Defaults and pure updates of the view preferences (`$SRC` `view-settings/view-settings.ts`).

use vd_contracts::{AppTheme, PageLayoutMode, PaperTheme, ViewSettings, WordMode, WordView};
use vd_paged_view::zoom::clamp_zoom;

/// Used on first run and for invalid stored values. No theme is chosen until the UI takes the system's.
pub const DEFAULT_VIEW_SETTINGS: ViewSettings = ViewSettings {
    zoom: 1.0,
    layout: PageLayoutMode::Continuous,
    paper: PaperTheme::Light,
    app_theme: None,
    show_markup: true,
    show_field_codes: false,
    show_gridlines: true,
    show_formulas: false,
    show_sidebar: true,
    show_status_bar: true,
};

/// The preferences to change; `None` keeps the current value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewSettingsPatch {
    pub zoom: Option<f64>,
    pub layout: Option<PageLayoutMode>,
    pub paper: Option<PaperTheme>,
    pub app_theme: Option<AppTheme>,
    pub show_markup: Option<bool>,
    pub show_field_codes: Option<bool>,
    pub show_gridlines: Option<bool>,
    pub show_formulas: Option<bool>,
    pub show_sidebar: Option<bool>,
    pub show_status_bar: Option<bool>,
}

/// Applies a patch; the zoom is clamped so stored garbage cannot break layout.
#[must_use]
pub fn update_view_settings(settings: &ViewSettings, patch: &ViewSettingsPatch) -> ViewSettings {
    todo!()
}

/// The engine view of a Word document derived from the preferences.
#[must_use]
pub fn word_view_from(settings: &ViewSettings, mode: WordMode) -> WordView {
    todo!()
}
