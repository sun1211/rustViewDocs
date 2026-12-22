//! L1: paged-view library (`$SRC` `features/{paged-view,render-plan}`): page layout, zoom, bitmap and tile plans,
//! render priorities and cache keys. Pure: no I/O and no engine calls beyond the handle getters.

pub mod cache_key;
pub mod coordinates;
pub mod handles;
pub mod layout;
pub mod plan;
pub mod tiles;
pub mod viewport;
pub mod zoom;

/// The byte-budgeted cache of `$SRC` `render-plan/lru-cache.ts`; it lives in `vd-doc-rules`.
pub use vd_doc_rules::lru::LruCache;
