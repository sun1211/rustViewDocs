//! Identifier-aware tokenizer (`$SRC` `features/search/tokenizer.ts`).

/// Version of the tokenizer rules.
pub const TOKENIZER_VERSION: u32 = 1;
/// Most tokens one call returns (checked between words).
pub const MAX_TOKENS: usize = 100_000;

/// One term with the UTF-16 range it came from in the original text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub term: String,
    pub start: u32,
    pub end: u32,
}

/// Splits `text` into folded terms with their offsets.
#[must_use]
pub fn tokenize(text: &str) -> Vec<Token> {
    todo!()
}

/// The folded terms of `text`, in order, with repeats.
#[must_use]
pub fn terms_of(text: &str) -> Vec<String> {
    todo!()
}
