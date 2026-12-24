//! The names that `--grep` chooses. The cards write a few test ids in one: `F-DESK-(2[0-4]|39)`.

use std::iter::Peekable;
use std::str::Chars;

/// Every text that a pattern stands for: `(a|b)` is one of the parts, `[a0-3]` one of the characters, all else is itself.
#[must_use]
pub fn texts_of(pattern: &str) -> Vec<String> {
    // Names are compared without regard to letter case, as in v1.0
    one_of(&mut pattern.to_lowercase().chars().peekable())
}

/// The parts between `|`, up to the end of the group.
fn one_of(rest: &mut Peekable<Chars<'_>>) -> Vec<String> {
    let (mut done, mut now) = (Vec::new(), vec![String::new()]);
    while let Some(next) = rest.next_if(|next| *next != ')') {
        let tails = match next {
            '|' => {
                done.append(&mut now);
                now.push(String::new());
                continue;
            }
            '(' => {
                let inner = one_of(rest);
                // The closing bracket
                rest.next();
                inner
            }
            '[' => characters(rest),
            // Also the `[` of a test id is a set here, so ids are written without it
            other => vec![other.to_string()],
        };
        // Each beginning with each continuation
        now = now.iter().flat_map(|head| tails.iter().map(move |tail| format!("{head}{tail}"))).collect();
    }
    done.append(&mut now);
    done
}

/// The characters between `[` and `]`.
fn characters(rest: &mut Peekable<Chars<'_>>) -> Vec<String> {
    let mut found: Vec<char> = Vec::new();
    while let Some(next) = rest.next().filter(|next| *next != ']') {
        // `0-4` goes on from the character before; a `-` at an end is one itself
        match (next, found.last().copied(), rest.peek().copied()) {
            ('-', Some(from), Some(to)) if to != ']' => found.extend((from..=to).skip(1)),
            _ => found.push(next),
        }
    }
    // A range ends with a character that comes once more
    found.dedup();
    found.into_iter().map(String::from).collect()
}
