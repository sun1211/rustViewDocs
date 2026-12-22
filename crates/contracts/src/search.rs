//! Search data (`$SRC` `domain/search.ts`, ADR 0025): plain serialisable data.

use crate::models::{DocumentKind, FindOptions};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One retriever.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchSignal {
    Exact,
    Lexical,
    Approximate,
}

/// A half-open range of UTF-16 offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

/// A plain-text excerpt with the ranges to emphasise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub text: String,
    pub marks: Vec<TextRange>,
    pub cut_before: bool,
    pub cut_after: bool,
}

/// Where a hit lives; indices are 0-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ChunkLocation {
    Page { index: u32 },
    Slide { index: u32 },
    Cell { sheet: u32, row: u32, col: u32 },
}

/// The engine's find options plus where stepping starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewerFindOptions {
    #[serde(flatten)]
    pub find: FindOptions,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub anchor: Option<ChunkLocation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChunkPart {
    Body,
    Notes,
    Comment,
}

/// Inclusive 1-based page or slide numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRange {
    pub from: u32,
    pub to: u32,
}

/// Constraints written in the query; each key narrows, values of one key are alternatives.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilters {
    pub docs: Vec<String>,
    pub kinds: Vec<DocumentKind>,
    #[serde(default)]
    pub pages: Option<PageRange>,
    pub sheets: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SearchScope {
    All,
    #[serde(rename_all = "camelCase")]
    Document {
        doc_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub query: String,
    pub scope: SearchScope,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub offset: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub candidate_limit: Option<u32>,
}

/// One ranked passage of an open document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub doc_id: String,
    pub doc_name: String,
    pub doc_kind: DocumentKind,
    pub location: ChunkLocation,
    pub part: ChunkPart,
    #[serde(default)]
    pub title: Option<String>,
    /// Sum of weight / (k + rank); only meaningful for ordering.
    pub score: f64,
    /// 1-based rank in each signal that found the passage.
    pub ranks: BTreeMap<SearchSignal, u32>,
    pub matched_by: Vec<SearchSignal>,
    pub snippet: Snippet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexState {
    Pending,
    Indexing,
    Ready,
    Failed,
}

/// Index progress of one open document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentCoverage {
    pub doc_id: String,
    pub name: String,
    pub state: IndexState,
    pub done: u64,
    pub total: u64,
    pub chunks: u64,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    /// The normalised query; never logged.
    pub query: String,
    pub hits: Vec<SearchHit>,
    pub total: u64,
    pub offset: u64,
    pub coverage: Vec<DocumentCoverage>,
    pub pending: u32,
    pub truncated_query: bool,
    pub ignored: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchIndexInfo {
    pub pending: u32,
    pub revision: u64,
}

/// Named limits of indexing and querying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchLimits {
    pub max_chunks_per_document: u32,
    pub max_chars_per_document: u64,
    pub max_index_millis: u64,
    pub slice_millis: u64,
    pub max_candidates: u32,
    pub max_page_size: u32,
}
