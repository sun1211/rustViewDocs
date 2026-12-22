//! The English message catalogs and `t()` (port of `$SRC` `packages/ui-dom/src/i18n.ts` and core `format-message.ts`).

/// A value a message can interpolate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param<'a> {
    Int(i64),
    Text(&'a str),
}

/// Translates `key`, filling `{name}` placeholders and ICU plurals. An unknown key returns the key itself.
pub fn t(_key: &str, _params: &[(&str, Param<'_>)]) -> String {
    todo!()
}

/// True when the catalogs contain `key`.
pub fn has_message(_key: &str) -> bool {
    todo!()
}

/// All keys, in no particular order.
pub fn message_keys() -> Vec<&'static str> {
    todo!()
}
