//! Named limits per platform profile (`$SRC` `formats/limits.ts`). The engine enforces its own bounds as well.

use vd_contracts::{OpenLimits, SearchLimits};

/// Platforms with different memory budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitsProfile {
    Desktop,
    Web,
    Mobile,
}

const MB: u64 = 1024 * 1024;

/// Generous, still bounded.
const DESKTOP: OpenLimits = OpenLimits {
    max_file_bytes: 512 * MB,
    soft_file_bytes: 100 * MB,
    max_open_millis: 60_000,
    max_pages: 5000,
    max_bitmap_side: 16384,
    max_render_scale: 16.0,
    max_cell_window: 200_000,
    max_search_results: 10_000,
    max_media_bytes: 512 * MB,
    max_zip_entries: 50_000,
    max_part_bytes: 512 * MB,
    max_total_bytes: 1024 * MB,
    max_compression_ratio: 1000.0,
    max_xml_depth: 256,
    max_xml_nodes: 20_000_000,
    max_decoded_image_bytes: 256 * MB,
};

/// The caps of a profile; web and mobile are lower.
#[must_use]
pub fn limits_for(profile: LimitsProfile) -> OpenLimits {
    // Each profile states only what differs from the desktop
    // The engine adds its own bounds on top of these
    match profile {
        LimitsProfile::Desktop => DESKTOP,
        // One browser tab's memory budget
        LimitsProfile::Web => OpenLimits {
            max_file_bytes: 200 * MB,
            soft_file_bytes: 50 * MB,
            max_part_bytes: 256 * MB,
            max_total_bytes: 512 * MB,
            max_bitmap_side: 8192,
            max_xml_nodes: 8_000_000,
            max_decoded_image_bytes: 128 * MB,
            ..DESKTOP
        },
        // Phones: the smallest caps
        LimitsProfile::Mobile => OpenLimits {
            max_file_bytes: 100 * MB,
            soft_file_bytes: 25 * MB,
            max_pages: 2000,
            max_bitmap_side: 4096,
            max_render_scale: 8.0,
            max_cell_window: 50_000,
            max_part_bytes: 128 * MB,
            max_total_bytes: 256 * MB,
            max_media_bytes: 128 * MB,
            max_xml_nodes: 4_000_000,
            max_decoded_image_bytes: 64 * MB,
            ..DESKTOP
        },
    }
}

/// Values that replace defaults, as they arrive from settings: any number, so bad ones can be refused.
#[derive(Clone, Copy, Debug, Default)]
pub struct LimitOverrides {
    pub max_file_bytes: Option<f64>,
    pub soft_file_bytes: Option<f64>,
    pub max_open_millis: Option<f64>,
    pub max_pages: Option<f64>,
    pub max_bitmap_side: Option<f64>,
    pub max_render_scale: Option<f64>,
    pub max_cell_window: Option<f64>,
    pub max_search_results: Option<f64>,
    pub max_media_bytes: Option<f64>,
    pub max_zip_entries: Option<f64>,
    pub max_part_bytes: Option<f64>,
    pub max_total_bytes: Option<f64>,
    pub max_compression_ratio: Option<f64>,
    pub max_xml_depth: Option<f64>,
    pub max_xml_nodes: Option<f64>,
    pub max_decoded_image_bytes: Option<f64>,
}

/// A usable override: finite and above zero, so a bad one never switches a check off.
fn sane(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v > 0.0)
}

/// `base` with the usable overrides applied. Fractions of a count are cut; a result of 0 would disable, so it is 1.
#[must_use]
pub fn resolve_limits(base: OpenLimits, overrides: &LimitOverrides) -> OpenLimits {
    // Settings are not trusted: only finite positive numbers replace a default
    // Counts have two widths, so there are two converters
    // Ratios and scales stay fractional
    let wide = |value: Option<f64>, old: u64| sane(value).map_or(old, |v| (v as u64).max(1));
    let narrow = |value: Option<f64>, old: u32| sane(value).map_or(old, |v| (v as u32).max(1));
    OpenLimits {
        max_file_bytes: wide(overrides.max_file_bytes, base.max_file_bytes),
        soft_file_bytes: wide(overrides.soft_file_bytes, base.soft_file_bytes),
        max_open_millis: wide(overrides.max_open_millis, base.max_open_millis),
        max_pages: narrow(overrides.max_pages, base.max_pages),
        max_bitmap_side: narrow(overrides.max_bitmap_side, base.max_bitmap_side),
        max_render_scale: sane(overrides.max_render_scale).unwrap_or(base.max_render_scale),
        max_cell_window: wide(overrides.max_cell_window, base.max_cell_window),
        max_search_results: narrow(overrides.max_search_results, base.max_search_results),
        max_media_bytes: wide(overrides.max_media_bytes, base.max_media_bytes),
        max_zip_entries: narrow(overrides.max_zip_entries, base.max_zip_entries),
        max_part_bytes: wide(overrides.max_part_bytes, base.max_part_bytes),
        max_total_bytes: wide(overrides.max_total_bytes, base.max_total_bytes),
        max_compression_ratio: sane(overrides.max_compression_ratio).unwrap_or(base.max_compression_ratio),
        max_xml_depth: narrow(overrides.max_xml_depth, base.max_xml_depth),
        max_xml_nodes: wide(overrides.max_xml_nodes, base.max_xml_nodes),
        max_decoded_image_bytes: wide(overrides.max_decoded_image_bytes, base.max_decoded_image_bytes),
    }
}

/// Byte budget of the host's bitmap cache: it only serves what the UI's own cache dropped.
/// (`renderBudgetFor` of `$SRC`; a `render_` name is reserved for UI functions here.)
#[must_use]
pub fn bitmap_cache_budget_for(profile: LimitsProfile) -> u64 {
    // A retina page is 13 to 19 MiB, so each holds a few pages
    match profile {
        LimitsProfile::Desktop => 64 * MB,
        LimitsProfile::Web => 32 * MB,
        LimitsProfile::Mobile => 16 * MB,
    }
}

/// Memory the search index may take and the work one query may ask for.
#[must_use]
pub fn search_limits_for(profile: LimitsProfile) -> SearchLimits {
    // Desktop: the whole of an ordinary document, bounded by text volume and time
    let desktop = SearchLimits {
        max_chunks_per_document: 100_000,
        max_chars_per_document: 24_000_000,
        max_index_millis: 120_000,
        slice_millis: 8,
        max_candidates: 1000,
        max_page_size: 200,
    };
    // Smaller profiles keep less text
    match profile {
        LimitsProfile::Desktop => desktop,
        LimitsProfile::Web => {
            SearchLimits { max_chunks_per_document: 50_000, max_chars_per_document: 12_000_000, ..desktop }
        }
        // A quarter of the desktop text volume and a shorter wait
        LimitsProfile::Mobile => SearchLimits {
            max_chunks_per_document: 20_000,
            max_chars_per_document: 6_000_000,
            max_index_millis: 60_000,
            max_candidates: 400,
            max_page_size: 100,
            ..desktop
        },
    }
}
