//! Comparing what v1.0 answered with what this engine answers: equal but for the last digits of numbers.
// Test code: each test binary uses only some helpers
#![allow(clippy::unwrap_used, clippy::panic, dead_code)]

use serde_json::Value;

/// The numbers and the rest of a printed value.
pub fn tokens(text: &str) -> (Vec<String>, String) {
    let (mut numbers, mut rest) = (Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_digit() {
            rest.push(c);
            continue;
        }
        // A run of digits and points
        let mut number = c.to_string();
        // Digits and the point only: an "e" after digits is part of a colour such as #b5082e, not an exponent
        while let Some(&d) = chars.peek().filter(|d| d.is_ascii_digit() || **d == '.') {
            number.push(d);
            chars.next();
        }
        // The number is replaced by a mark in the rest
        rest.push('#');
        numbers.push(number);
    }
    (numbers, rest)
}

/// Whether two printed values are the same but for the last digits of their numbers.
pub fn near(a: &str, b: &str) -> bool {
    let ((na, ta), (nb, tb)) = (tokens(a), tokens(b));
    // The same digits, or two numbers within the tolerance ("3.143.14" in a text is no number and must be equal)
    let close = |x: &String, y: &String| {
        x == y
            || x.parse::<f64>()
                .ok()
                .zip(y.parse::<f64>().ok())
                .is_some_and(|(x, y)| (x - y).abs() <= 1e-6_f64.max(x.abs() * 1e-14))
    };
    // The text between the numbers must match exactly
    ta == tb && na.len() == nb.len() && na.iter().zip(&nb).all(|(x, y)| close(x, y))
}

/// The difference of two values, if any.
pub fn differs<T: std::fmt::Debug>(what: &str, expected: &T, actual: &T) -> Option<String> {
    let (a, b) = (format!("{expected:?}"), format!("{actual:?}"));
    // Shown from just before the first character that differs
    let from = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count().saturating_sub(120);
    let cut = |s: &str| s.chars().skip(from).take(300).collect::<String>();
    (!near(&a, &b)).then(|| format!("{what} (from char {from})\n  expected {}\n  found    {}", cut(&a), cut(&b)))
}

/// The first element of two lists that differs.
pub fn each<T: std::fmt::Debug>(what: &str, expected: &[T], actual: &[T]) -> Option<String> {
    let found = expected.iter().zip(actual).enumerate().find_map(|(i, (a, b))| differs(&format!("{what}[{i}]"), a, b));
    found.or_else(|| differs(&format!("{what} length"), &expected.len(), &actual.len()))
}

pub fn parsed<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e} in {v}"))
}
