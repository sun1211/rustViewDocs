//! Word number formats for list labels and page numbers (`$SRC` `word/numfmt.ts`).

/// Roman numerals; above 3999 Word shows digits, which also keeps hostile values from building huge strings.
fn roman(n: i64, lower: bool) -> String {
    if n <= 0 || n > 3999 {
        return n.to_string();
    }
    // Each value with its sign, subtractive pairs included
    const STEPS: [(i64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    // What is left to write, and the numeral so far
    let (mut left, mut out) = (n, String::new());
    // Largest value first, as often as it fits
    for (value, sign) in STEPS {
        while left >= value {
            out.push_str(sign);
            left = left.saturating_sub(value);
        }
    }
    // Case is applied once, at the end
    if lower { out.to_lowercase() } else { out }
}

/// Bijective base-26 letters (a … z, aa …); the length grows with the logarithm, so any value is cheap.
fn letters(n: i64, lower: bool) -> String {
    let mut out = Vec::new();
    let mut k = n;
    // Digits from the right; there is no zero digit
    while k > 0 {
        let index = k.saturating_sub(1);
        out.push(char::from(b'A'.saturating_add(u8::try_from(index % 26).unwrap_or(0))));
        k = index / 26;
    }
    // Digits were collected from the right
    let out: String = out.into_iter().rev().collect();
    if lower { out.to_lowercase() } else { out }
}

/// A list counter or page number in a Word number format.
#[must_use]
pub fn format_num(n: i64, format: &str) -> String {
    match format {
        "lowerLetter" => letters(n, true),
        "upperLetter" => letters(n, false),
        "lowerRoman" => roman(n, true),
        "upperRoman" => roman(n, false),
        // Two digits at least, the sign counting as `padStart` counts it
        "decimalZero" => format!("{:0>2}", n.to_string()),
        "none" => String::new(),
        // Page numbers written as "- 1 -"
        "numberInDash" => format!("- {n} -"),
        // CJK and other systems fall back to decimal digits
        _ => n.to_string(),
    }
}
