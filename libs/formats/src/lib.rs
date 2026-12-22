//! L1: formats library.

mod detect;
mod limits;
mod links;
mod support;
mod zip_directory;

pub use detect::{Container, Detection, detect_kind};
pub use limits::{
    LimitOverrides, LimitsProfile, bitmap_cache_budget_for, limits_for, resolve_limits, search_limits_for,
};
pub use links::{Blocked, LinkClass, LinkScheme, SafeUrl, classify_link};
pub use support::{FormatSupport, SUPPORTED_FORMATS, extensions_for, format_for_extension};
pub use zip_directory::{list_zip_names, read_stored_entry};
