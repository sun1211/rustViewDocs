//! L1: search library (`$SRC` `packages/core/src/features/search`, ADR 0025): tokenizer, query parser, BM25 with typo
//! and prefix tolerance, rank fusion, chunking, snippets, the hybrid index and list ranking. Pure and in memory.
//! Every offset and length is in UTF-16 units, as in `$SRC`.

mod anchor;
mod chunking;
mod filters;
mod fold;
mod fusion;
mod fuzzy;
mod hybrid_index;
mod merge;
mod metrics;
mod ordered;
mod outline_filter;
mod query_parser;
mod rank_entries;
mod session;
mod snippet;
mod tokenizer;
mod unicode;

pub use anchor::*;
pub use chunking::*;
pub use filters::*;
pub use fold::*;
pub use fusion::*;
pub use fuzzy::*;
pub use hybrid_index::*;
pub use merge::*;
pub use metrics::*;
pub use outline_filter::*;
pub use query_parser::*;
pub use rank_entries::*;
pub use session::*;
pub use snippet::*;
pub use tokenizer::*;
// `$SRC` `features/search/query.ts` lives in doc-rules: the engine shares it
pub use vd_doc_rules::find::{MAX_QUERY_LENGTH, find_in_text, normalize_query};
