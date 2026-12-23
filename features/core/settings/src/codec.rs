//! `settings.json` as v1.0 writes it (ARCHITECTURE §13): each field falls back alone, unknown keys are kept.
// Ported: $SRC packages/core/src/services/settings-service.ts (decodeSettings, encodeSettings)

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use vd_contracts::{RecentFile, ViewSettings};
use vd_viewer_model::view_settings::{DEFAULT_VIEW_SETTINGS, ViewSettingsPatch, update_view_settings};

/// Storage key of the document.
pub const SETTINGS_KEY: &str = "settings.json";
/// The schema version written; older and newer ones are read.
pub const SETTINGS_VERSION: u32 = 1;

/// The parsed document.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsDocument {
    pub view: ViewSettings,
    /// Newest first, with the real source ids.
    pub recents: Vec<RecentFile>,
    /// Keys this version does not know.
    pub extra: Map<String, Value>,
}

impl Default for SettingsDocument {
    fn default() -> Self {
        Self { view: DEFAULT_VIEW_SETTINGS, recents: Vec::new(), extra: Map::new() }
    }
}

/// One field of `view`; a missing or invalid one keeps the default.
fn field<T: DeserializeOwned>(view: &Value, name: &str) -> Option<T> {
    serde_json::from_value(view.get(name)?.clone()).ok()
}

/// A stored recent file, or nothing when a field is missing or of the wrong type.
fn recent(value: &Value) -> Option<RecentFile> {
    let text = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    Some(RecentFile {
        name: text("name")?,
        source_id: text("sourceId")?,
        // The kind may be absent, but not wrong
        kind: match value.get("kind") {
            Some(kind) => Some(serde_json::from_value(kind.clone()).ok()?),
            None => None,
        },
        // A JSON number may carry a fraction; the time is whole milliseconds
        opened_at: value.get("openedAt")?.as_f64()? as i64,
    })
}

/// Parses the stored text; `None` when it is damaged (no JSON object).
#[must_use]
pub fn decode_settings(raw: &str) -> Option<SettingsDocument> {
    let Ok(Value::Object(mut extra)) = serde_json::from_str(raw) else { return None };
    // The known keys come out, the rest is kept for writing back
    extra.remove("version");
    let view = extra.remove("view").unwrap_or_default();
    let recents = extra.remove("recents").unwrap_or_default();
    // An old theme value such as "system" is no theme: not chosen yet
    let patch = ViewSettingsPatch {
        zoom: field(&view, "zoom"),
        layout: field(&view, "layout"),
        paper: field(&view, "paper"),
        app_theme: field(&view, "appTheme"),
        show_markup: field(&view, "showMarkup"),
        show_field_codes: field(&view, "showFieldCodes"),
        show_gridlines: field(&view, "showGridlines"),
        show_formulas: field(&view, "showFormulas"),
        // Newer than the first files
        show_sidebar: field(&view, "showSidebar"),
        show_status_bar: field(&view, "showStatusBar"),
    };
    Some(SettingsDocument {
        view: update_view_settings(&DEFAULT_VIEW_SETTINGS, &patch),
        recents: recents.as_array().into_iter().flatten().filter_map(recent).collect(),
        extra,
    })
}

/// The text to store: the current version, and unknown keys unchanged.
#[must_use]
pub fn encode_settings(document: &SettingsDocument) -> String {
    // Unknown keys first, as `$SRC` spreads them; a known key wins
    let mut out = document.extra.clone();
    out.insert("version".to_owned(), json!(SETTINGS_VERSION));
    out.insert("view".to_owned(), json!(document.view));
    out.insert("recents".to_owned(), json!(document.recents));
    Value::Object(out).to_string()
}
