//! JSON as `JSON.parse` reads it, with bounded memory: no recursion, a cap on the number of values, and containers
//! below the deepest level the model can reach are checked for syntax and dropped.
// Why: engine crates may not use serde_json (§5.4), and it also differs from JSON.parse (big numbers, lone surrogates)
// Ported: $SRC packages/engine-ts/src/vector/read.ts (the JSON.parse call)

/// Most values one file may hold (two million anchors with both handles need about twenty million).
pub const MAX_VALUES: usize = 24_000_000;
/// Deepest container kept. The model stops at 64 nodes, which is under 200 levels of JSON.
pub const MAX_KEPT_DEPTH: usize = 400;

/// A parsed value.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(Box<str>),
    Arr(Box<[Json]>),
    /// Members in the order first written; a repeated name keeps its place and takes the last value.
    Obj(Box<[(Box<str>, Json)]>),
}

/// Why bytes are not a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonError {
    Syntax,
    TooManyValues,
}
