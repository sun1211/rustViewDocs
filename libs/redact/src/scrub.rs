//! Removes paths, URLs and e-mail addresses from a message before any log sink (`$SRC` `log/redact.ts`). The
//! three patterns of `$SRC` are written out, so no regex library is needed.

/// Where a match that starts at `at` ends, if one does.
type Matcher = fn(&[char], usize) -> Option<usize>;

/// Ends a path or URL: white space (as JavaScript's `\s`) or a quote.
fn stops(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || matches!(c, '\u{feff}' | '"' | '\'')
}

/// `\w`: ASCII letters, digits and "_".
fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The end of the run of characters that `keep` accepts, starting at `from`.
fn run(text: &[char], from: usize, keep: impl Fn(char) -> bool) -> usize {
    from.saturating_add(text.get(from..).map_or(0, |t| t.iter().take_while(|c| keep(**c)).count()))
}

/// `\b[a-z][a-z0-9+.-]*://[^\s"']+`, any case.
fn url(text: &[char], at: usize) -> Option<usize> {
    let boundary = at.checked_sub(1).and_then(|p| text.get(p)).is_none_or(|c| !word(*c));
    if !boundary || !text.get(at)?.is_ascii_alphabetic() {
        return None;
    }
    // The scheme runs up to "://"
    // At least one character must follow it
    let colon = run(text, at, |c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    let body = colon.saturating_add(3);
    if text.get(colon..body)? != [':', '/', '/'] {
        return None;
    }
    let end = run(text, body, |c| !stops(c));
    (end > body).then_some(end)
}

/// A drive or "/" followed by at least one folder and a separator.
fn path(text: &[char], at: usize) -> Option<usize> {
    let body = if text.get(at) == Some(&'/') {
        at.saturating_add(1)
    } else if text.get(at)?.is_ascii_alphabetic()
        && text.get(at.saturating_add(1)..at.saturating_add(3))? == [':', '\\']
    {
        at.saturating_add(3)
    } else {
        return None;
    };
    // The whole run without spaces or quotes belongs to the path
    let end = run(text, body, |c| !stops(c));
    // A separator after at least one other character makes it a path
    let folder = text.get(body.saturating_add(1)..end).is_some_and(|rest| rest.iter().any(|c| matches!(c, '/' | '\\')));
    folder.then_some(end)
}

/// `[\w.+-]+@[\w-]+\.[\w.-]+`.
fn email(text: &[char], at: usize) -> Option<usize> {
    // Local part, then "@"
    // Then a host with at least one dot
    let sign = run(text, at, |c| word(c) || matches!(c, '.' | '+' | '-'));
    if sign == at || text.get(sign) != Some(&'@') {
        return None;
    }
    let host = sign.saturating_add(1);
    let dot = run(text, host, |c| word(c) || c == '-');
    if dot == host || text.get(dot) != Some(&'.') {
        return None;
    }
    let from = dot.saturating_add(1);
    let end = run(text, from, |c| word(c) || matches!(c, '.' | '-'));
    (end > from).then_some(end)
}

/// Replaces every match, leftmost first.
fn replace(message: &str, matcher: Matcher, with: &str) -> String {
    // Works on characters, so a match never splits one
    // Text outside the matches is copied unchanged
    let text: Vec<char> = message.chars().collect();
    let mut out = String::with_capacity(message.len());
    let mut at = 0usize;
    while let Some(c) = text.get(at) {
        if let Some(end) = matcher(&text, at) {
            out.push_str(with);
            at = end;
        } else {
            out.push(*c);
            at = at.saturating_add(1);
        }
    }
    out
}

#[must_use]
pub fn redact(message: &str) -> String {
    // URLs first: their slashes would otherwise look like paths
    let message = replace(message, url, "<url>");
    let message = replace(&message, path, "<path>");
    replace(&message, email, "<email>")
}

/// A file name cut to its extension, the only part of a name that may be logged.
#[must_use]
pub fn redact_file_name(name: &str) -> String {
    name.rsplit_once('.').map_or_else(|| "<file>".to_owned(), |(_, ext)| format!("<file>.{}", ext.to_lowercase()))
}
