//! A decoder for the kiwi binary schema format that a Figma `.fig` file uses for its document. Every read is
//! bounds-checked, nesting is capped, array counts cannot exceed the bytes left and the number of values is capped.
// Ported: $SRC packages/engine-ts/src/design/figma/kiwi.ts
// Engine: $FIGCRAFT format (fig/kiwi: Schema::decode, decode_message_within, value_budget)

use std::sync::Arc;

use vd_contracts::{CancelToken, EngineError};

/// A decoded value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Num(f64),
    Str(Arc<str>),
    /// A `byte` array.
    Bytes(Arc<[u8]>),
    List(Arc<[Value]>),
    Obj(Arc<Obj>),
}

/// A decoded struct or message: its fields, sorted by name.
#[derive(Debug, Default, PartialEq)]
pub struct Obj(Box<[(Arc<str>, Value)]>);

/// A decoded schema.
pub struct Schema {
    defs: Vec<Def>,
}

/// One definition of a schema.
struct Def;

/// What to keep of a message, by definition and field name; the rest is read past without building anything.
pub type KeepField<'a> = &'a dyn Fn(&str, &str) -> bool;

/// Most values decoded from a file whose compressed canvas is `packed` bytes.
#[must_use]
pub fn value_budget(packed: u64) -> u64 {
    todo!()
}

/// Decodes a binary schema.
///
/// # Errors
/// `CorruptDocument` for a schema that cannot be read or is over a count limit.
pub fn decode_schema(data: &[u8]) -> Result<Schema, EngineError> {
    todo!()
}

/// Decodes a message of the definition named `root`, within `budget` values.
///
/// # Errors
/// `CorruptDocument` for damaged data, `Cancelled`.
pub fn decode_message(
    schema: &Schema,
    root: &str,
    data: &[u8],
    budget: u64,
    keep: Option<KeepField<'_>>,
    cancel: &CancelToken,
) -> Result<Value, EngineError> {
    todo!()
}
