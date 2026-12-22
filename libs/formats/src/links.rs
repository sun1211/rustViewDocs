//! The link policy (`$SRC` `formats/links.ts`): only http, https and mailto leave the app.

/// A link that passed the policy. `classify_link` is the only way to make one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafeUrl(String);

impl SafeUrl {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkScheme {
    Http,
    Https,
    Mailto,
}

/// Why a link does not leave the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    ControlCharacters,
    NoScheme,
    InvalidUrl,
    Scheme,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkClass {
    /// "#name": a place in the document.
    Internal {
        anchor: String,
    },
    External {
        url: SafeUrl,
        scheme: LinkScheme,
    },
    Blocked {
        reason: Blocked,
    },
}

/// White space as JavaScript's `\s` sees it.
fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// The text before the first ":" when it is a URL scheme: a letter, then letters, digits, "+", "." or "-".
fn scheme_of(text: &str) -> Option<&str> {
    // No colon, no scheme
    let (scheme, _) = text.split_once(':')?;
    let ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    ok.then_some(scheme)
}

#[must_use]
pub fn classify_link(raw: &str) -> LinkClass {
    let text = raw.trim_matches(is_space);
    if let Some(anchor) = text.strip_prefix('#') {
        return LinkClass::Internal { anchor: anchor.to_owned() };
    }
    let blocked = |reason| LinkClass::Blocked { reason };
    // Control characters can hide a scheme ("java\tscript:")
    if text.chars().any(|c| u32::from(c) < 32 || u32::from(c) == 127) {
        return blocked(Blocked::ControlCharacters);
    }
    let Some(scheme) = scheme_of(text) else { return blocked(Blocked::NoScheme) };
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "http" => LinkScheme::Http,
        "https" => LinkScheme::Https,
        "mailto" => LinkScheme::Mailto,
        // file:, javascript:, data:, custom app schemes never leave the app
        _ => return blocked(Blocked::Scheme),
    };
    // http(s) needs "//" and a host
    let after = text.split_once(':').map_or("", |(_, rest)| rest);
    let has_host = after
        .strip_prefix("//")
        .is_some_and(|h| h.starts_with(|c: char| !matches!(c, '/' | '?' | '#') && !is_space(c)));
    if scheme != LinkScheme::Mailto && !has_host {
        return blocked(Blocked::InvalidUrl);
    }
    LinkClass::External { url: SafeUrl(text.to_owned()), scheme }
}
