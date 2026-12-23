//! The door to the message catalogs: the caller passes its `t()`, so this library needs no catalog.

/// A value a message interpolates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg<'a> {
    Int(i64),
    Text(&'a str),
}

/// Key and parameters → the message in the user's language.
pub type Translate<'a> = &'a dyn Fn(&str, &[(&str, Arg<'_>)]) -> String;
