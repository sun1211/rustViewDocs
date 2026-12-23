//! Defaults and pure updates of the view preferences (`$SRC` `view-settings/view-settings.ts`).

use serde::{Deserialize, Serialize};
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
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
    // A patch cannot unset the theme
    // Field by field: what the patch names wins, the rest stays
    ViewSettings {
        zoom: clamp_zoom(patch.zoom.unwrap_or(settings.zoom)),
        layout: patch.layout.unwrap_or(settings.layout),
        paper: patch.paper.unwrap_or(settings.paper),
        app_theme: patch.app_theme.or(settings.app_theme),
        show_markup: patch.show_markup.unwrap_or(settings.show_markup),
        show_field_codes: patch.show_field_codes.unwrap_or(settings.show_field_codes),
        show_gridlines: patch.show_gridlines.unwrap_or(settings.show_gridlines),
        show_formulas: patch.show_formulas.unwrap_or(settings.show_formulas),
        show_sidebar: patch.show_sidebar.unwrap_or(settings.show_sidebar),
        show_status_bar: patch.show_status_bar.unwrap_or(settings.show_status_bar),
    }
}

/// The engine view of a Word document derived from the preferences.
#[must_use]
pub fn word_view_from(settings: &ViewSettings, mode: WordMode) -> WordView {
    // Markup, field codes and paper follow the preferences
    // `web_width_pt` is set by the screen that knows its width
    WordView {
        mode,
        markup: settings.show_markup,
        field_codes: settings.show_field_codes,
        paper: settings.paper,
        web_width_pt: None,
    }
}
