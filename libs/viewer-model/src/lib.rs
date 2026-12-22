//! L1: viewer-model library (`$SRC` `packages/core/src/features/*` and `packages/ui-dom/src/logic/*`): what the viewer
//! shows and what a key, a menu or the palette asks for. Pure: no OS access, no clock, no drawing.
//!
//! Message formatting (`features/messages`) is not here: it is `vd_kernel::i18n::t`. The library only takes a
//! [`Translate`] function, so the caller owns the catalogs.

pub mod capabilities;
pub mod fit;
pub mod format;
pub mod goto;
pub mod host_policy;
pub mod keys;
pub mod links;
pub mod more_items;
pub mod notifications;
pub mod outline;
pub mod pager;
pub mod palette;
pub mod recents;
pub mod scope_keys;
pub mod screen_commands;
pub mod slide_show;
pub mod tabs;
mod translate;
pub mod view_settings;
pub mod viewport;
pub mod virtual_list;

pub use translate::{Arg, Translate};
/// Cell selection (`$SRC` `viewer-ui/sheet-selection.ts`); it lives in `vd-grid-view`.
pub use vd_grid_view::selection as sheet_selection;
