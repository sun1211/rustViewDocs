//! The English message catalogs and `t()` (port of `$SRC` `packages/ui-dom/src/i18n.ts` and core `format-message.ts`).
//! Document content (file names, sheet names, author) is only ever a parameter, never a key.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The catalogs, in the order `$SRC` merges them: a later one wins a repeated key.
const CATALOGS: [&str; 5] = [
    include_str!("../../../assets/i18n/en/errors.json"),
    include_str!("../../../assets/i18n/en/ui.json"),
    include_str!("../../../assets/i18n/en/search.json"),
    include_str!("../../../assets/i18n/en/viewer.json"),
    include_str!("../../../assets/i18n/en/warnings.json"),
];

/// A value a message can interpolate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param<'a> {
    Int(i64),
    Text(&'a str),
}

impl Param<'_> {
    /// The text that replaces a placeholder.
    fn text(self) -> String {
        // Numbers print without separators, as `String(number)` does
        match self {
            Param::Int(number) => number.to_string(),
            Param::Text(text) => text.to_owned(),
        }
    }
}

/// All messages by key.
fn messages() -> &'static HashMap<String, String> {
    // Parsed on first use and kept: the catalogs never change
    static MESSAGES: OnceLock<HashMap<String, String>> = OnceLock::new();
    MESSAGES.get_or_init(|| {
        // The catalogs are compiled in; a damaged one gives no keys, which the catalog tests report
        CATALOGS
            .iter()
            .flat_map(|text| serde_json::from_str::<HashMap<String, String>>(text).unwrap_or_default())
            .collect()
    })
}

/// Translates `key`, filling `{name}` placeholders and ICU plurals. An unknown key returns the key itself, so a
/// missing string is visible, never blank.
pub fn t(key: &str, params: &[(&str, Param<'_>)]) -> String {
    // The template first; the parameters are only filled into a known message
    match messages().get(key) {
        Some(template) => format_message(template, params),
        None => key.to_owned(),
    }
}

/// True when the catalogs contain `key`.
pub fn has_message(key: &str) -> bool {
    messages().contains_key(key)
}

/// All keys, in no particular order.
pub fn message_keys() -> Vec<&'static str> {
    messages().keys().map(String::as_str).collect()
}

/// The value given for `name`.
fn lookup<'a>(params: &[(&str, Param<'a>)], name: &str) -> Option<Param<'a>> {
    params.iter().find(|(n, _)| *n == name).map(|(_, value)| *value)
}

/// Splits a leading `\w+` (ASCII letters, digits and `_`) off `text`.
fn take_word(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

/// The `category {text}` branches and the rest after the closing brace of a plural.
type Branches<'a> = (Vec<(&'a str, &'a str)>, &'a str);

/// Reads the branches of a plural; a branch text holds no braces (one level of nesting, as in `$SRC`).
fn take_branches(mut text: &str) -> Option<Branches<'_>> {
    let mut branches = Vec::new();
    // One `category {text}` per turn until the brace that closes the plural
    while let Some((category, rest)) = take_word(text) {
        // Each branch is `{…}` with no brace inside it
        let body = rest.trim_start().strip_prefix('{')?;
        let end = body.find(['{', '}'])?;
        let after = body.get(end..)?.strip_prefix('}')?;
        branches.push((category, body.get(..end)?));
        text = after.trim_start();
    }
    let rest = text.strip_prefix('}')?;
    (!branches.is_empty()).then_some((branches, rest))
}

/// Replaces `{name, plural, …}` at the start of `text`; returns the chosen branch and what follows.
fn take_plural<'a>(text: &'a str, params: &[(&str, Param<'_>)]) -> Option<(String, &'a str)> {
    let (name, rest) = take_word(text.strip_prefix('{')?)?;
    let rest = rest.strip_prefix(',')?.trim_start().strip_prefix("plural,")?.trim_start();
    let (branches, rest) = take_branches(rest)?;
    // A missing count is 0, as in `$SRC`
    let count = lookup(params, name).map_or_else(|| "0".to_owned(), Param::text);
    // The English rule: exactly one is "one", everything else "other"
    let category = if count == "1" { "one" } else { "other" };
    let find = |wanted: &str| branches.iter().find(|(c, _)| *c == wanted).map(|(_, body)| *body);
    let body = find(category).or_else(|| find("other")).unwrap_or_default();
    Some((body.replace('#', &count), rest))
}

/// Replaces `{name}` at the start of `text` when a parameter of that name exists.
fn take_placeholder<'a>(text: &'a str, params: &[(&str, Param<'_>)]) -> Option<(String, &'a str)> {
    let (name, rest) = take_word(text.strip_prefix('{')?)?;
    // A missing parameter stays visible as `{name}`
    Some((lookup(params, name)?.text(), rest.strip_prefix('}')?))
}

/// One left-to-right pass: `take` replaces what it recognises at a `{`, all other text is kept.
fn replace_braces<'a>(mut text: &'a str, take: impl Fn(&'a str) -> Option<(String, &'a str)>) -> String {
    // Scan for `{`; everything before it is copied unchanged
    let mut out = String::new();
    while let Some(at) = text.find('{') {
        let (before, from_brace) = text.split_at(at);
        out.push_str(before);
        match take(from_brace) {
            Some((replacement, rest)) => {
                out.push_str(&replacement);
                text = rest;
            }
            // Not a match here: keep the brace and look for the next one
            None => {
                out.push('{');
                text = from_brace.get(1..).unwrap_or_default();
            }
        }
    }
    // The tail after the last brace
    out.push_str(text);
    out
}

/// Fills plurals first (they contain `#`), then plain `{name}` placeholders.
fn format_message(template: &str, params: &[(&str, Param<'_>)]) -> String {
    let plural = replace_braces(template, |text| take_plural(text, params));
    replace_braces(&plural, |text| take_placeholder(text, params))
}
