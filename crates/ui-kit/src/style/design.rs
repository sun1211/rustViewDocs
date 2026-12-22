//! The design parser (ARCHITECTURE §21.2): reads the `<style>` block of a design file and compares every `.vd-*` rule and
//! declaration with the entries of [`super`]. It takes the file's text, so a modified copy can be compared too.

use std::collections::BTreeMap;

use super::{Decl, Flex, Font, Len, Line, LineStyle, NOT_SHOWN, Paint, Transform, rule};
use crate::theme::{AppTheme, ColorToken, Rgba, TokenValue, token};

/// Declarations by selector (with its `@media` prefix); a selector set in several places is the union of them.
type Sheet = BTreeMap<String, Vec<String>>;

/// Properties whose value holds no number or colour; it is compared as text.
const KEYWORDS: &[&str] = &[
    "align-items",
    "align-self",
    "border-collapse",
    "content",
    "cursor",
    "display",
    "fill",
    "flex-direction",
    "font-style",
    "font-variant-numeric",
    "justify-content",
    "overflow",
    "overflow-wrap",
    "overflow-x",
    "pointer-events",
    "position",
    "resize",
    "scrollbar-width",
    "stroke",
    "stroke-linecap",
    "stroke-linejoin",
    "text-align",
    "text-overflow",
    "text-transform",
    "white-space",
    "word-break",
];

/// Removes `/* … */` comments.
fn without_comments(css: &str) -> String {
    // Keep the text between comments
    let mut out = String::new();
    let mut rest = css;
    while let Some((before, comment)) = rest.split_once("/*") {
        out.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    // An unclosed comment has already emptied `rest`
    out.push_str(rest);
    out
}

/// The index of the brace that closes the block `body` starts in.
fn block_end(body: &str) -> usize {
    // Count nested braces (`@media`, `@keyframes`)
    let mut depth = 0_u32;
    for (at, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return at,
            '}' => depth -= 1,
            _ => {}
        }
    }
    // An unclosed block runs to the end of the text
    body.len()
}

/// Reads `head { body }` blocks; `@media` and `@supports` prefix their rules, `@keyframes` are not component rules.
fn read_blocks(mut css: &str, prefix: &str, into: &mut Sheet) {
    while let Some((head, rest)) = css.split_once('{') {
        let (body, after) = rest.split_at(block_end(rest));
        let head = head.trim();
        if head.starts_with("@media") || head.starts_with("@supports") {
            read_blocks(body, &format!("{prefix}{head} "), into);
        } else if !head.starts_with('@') {
            // Every selector of a comma list gets all the declarations
            for selector in head.split(',') {
                let selector = selector.split_whitespace().collect::<Vec<_>>().join(" ");
                let declarations = body.split(';').map(str::trim).filter(|d| !d.is_empty()).map(str::to_owned);
                into.entry(format!("{prefix}{selector}")).or_default().extend(declarations);
            }
        }
        // Continue after the closing brace
        css = after.get(1..).unwrap_or_default();
    }
}

/// The component rules of the design file's stylesheet: the design page's own layout classes are not part of the app.
fn component_rules(html: &str) -> Result<Sheet, String> {
    let style = html.split_once("<style").and_then(|(_, rest)| rest.split_once('>'));
    let (css, _) = style.and_then(|(_, rest)| rest.split_once("</style>")).ok_or("no <style> block")?;
    let mut sheet = Sheet::new();
    read_blocks(&without_comments(css), "", &mut sheet);
    sheet.retain(|selector, _| selector.contains(".vd-"));
    // An empty sheet would agree with everything
    (!sheet.is_empty()).then_some(sheet).ok_or_else(|| "no .vd-* rule in the stylesheet".to_owned())
}

/// The selectors of the design's component rules.
pub fn selectors(html: &str) -> Result<Vec<String>, String> {
    Ok(component_rules(html)?.into_keys().collect())
}

/// The token name of `var(--name)`.
fn var_name(value: &str) -> Option<&str> {
    value.strip_prefix("var(--")?.strip_suffix(')')
}

/// A pixel value: `12px`, `0` or a pixel token.
fn px(value: &str) -> Option<f32> {
    // A variable must name a length token
    if let Some(name) = var_name(value) {
        return match token(name, AppTheme::Light)? {
            TokenValue::Px(px) => Some(px),
            _ => None,
        };
    }
    // The only length written without a unit
    if value == "0" {
        return Some(0.0);
    }
    value.strip_suffix("px")?.parse().ok()
}

/// `12%` as 12.
fn percent(value: &str) -> Option<f32> {
    value.strip_suffix('%')?.parse().ok()
}

/// `100ms` as 100.
fn ms(value: &str) -> Option<u32> {
    // `0` and `0ms` are the same time
    if value == "0" {
        return Some(0);
    }
    value.strip_suffix("ms")?.parse().ok()
}

/// A layer number: a literal, a token, or `calc(token ± n)`.
fn layer(value: &str) -> Option<i32> {
    // `calc(var(--z-drawer) - 1)` sits just below a layer
    if let Some(sum) = value.strip_prefix("calc(").and_then(|v| v.strip_suffix(')')) {
        let mut parts = sum.split_whitespace();
        let (base, sign, step) = (layer(parts.next()?)?, parts.next()?, layer(parts.next()?)?);
        // One operator, plus or minus
        return match sign {
            "+" => base.checked_add(step),
            "-" => base.checked_sub(step),
            _ => None,
        };
    }
    // Else a token or a plain number
    match var_name(value) {
        Some(name) => match token(name, AppTheme::Light)? {
            TokenValue::Int(layer) => Some(layer),
            _ => None,
        },
        None => value.parse().ok(),
    }
}

/// A length, with the `calc` and `min` forms the design uses.
fn len(value: &str) -> Option<Len> {
    // Keywords and functions first
    if value == "auto" {
        return Some(Len::Auto);
    }
    if let Some(sum) = value.strip_prefix("calc(").and_then(|v| v.strip_suffix(')')) {
        let mut parts = sum.split_whitespace();
        let (first, sign, second) = (parts.next()?, parts.next()?, parts.next()?);
        let sign = match sign {
            "+" => 1.0,
            "-" => -1.0,
            _ => return None,
        };
        // Either pixels plus pixels, or a percentage with a pixel offset
        return match percent(first) {
            Some(percent) => Some(Len::Offset { percent, px: sign * px(second)? }),
            None => Some(Len::Px(px(first)? + sign * px(second)?)),
        };
    }
    if let Some(pair) = value.strip_prefix("min(").and_then(|v| v.strip_suffix(')')) {
        let (a, b) = pair.split_once(',')?;
        let (px_part, percent_part) = if a.ends_with('%') { (b, a) } else { (a, b) };
        return Some(Len::Min { px: px(px_part.trim())?, percent: percent(percent_part.trim())? });
    }
    // Then a plain percentage or length
    percent(value).map(Len::Percent).or_else(|| px(value).map(Len::Px))
}

/// The four sides of a 1 to 4 value box shorthand, as top, right, bottom, left.
fn sides<T: Copy>(value: &str, one: impl Fn(&str) -> Option<T>) -> Option<[T; 4]> {
    // Every value must parse, or the whole shorthand is unknown
    let values = value.split_whitespace().map(one).collect::<Option<Vec<T>>>()?;
    // CSS order: missing sides copy the opposite one
    match *values.as_slice() {
        [a] => Some([a, a, a, a]),
        [a, b] => Some([a, b, a, b]),
        [a, b, c] => Some([a, b, c, b]),
        [a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}

/// `#RRGGBB` or `#RRGGBBAA`.
fn hex(value: &str) -> Option<Rgba> {
    let digits = value.strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    // Six digits or eight; the short forms are not used by the design
    match digits.len() {
        // Without an alpha byte the colour is opaque
        6 => Some(Rgba((number << 8) | 0xFF)),
        8 => Some(Rgba(number)),
        _ => None,
    }
}

/// A colour token by its `var(--name)`.
fn color_token(value: &str) -> Option<ColorToken> {
    let name = var_name(value)?;
    ColorToken::ALL.into_iter().find(|t| t.name() == name)
}

/// A fill or text colour.
fn paint(value: &str) -> Option<Paint> {
    // Keywords and the special variables
    match value {
        "transparent" => Some(Paint::Transparent),
        "inherit" => Some(Paint::Inherit),
        "currentColor" => Some(Paint::CurrentColor),
        "var(--brand-gradient)" => Some(Paint::BrandGradient),
        "var(--tone)" => Some(Paint::Tone),
        "var(--tone-ink)" => Some(Paint::ToneInk),
        _ => {
            // Else a mix, a colour token or a written colour
            if let Some(mix) = value.strip_prefix("color-mix(in srgb,").and_then(|v| v.strip_suffix(",transparent)")) {
                let (color, share) = mix.trim().rsplit_once(' ')?;
                return Some(Paint::Mix(color_token(color)?, percent(share)?));
            }
            color_token(value).map(Paint::Token).or_else(|| hex(value).map(Paint::Literal))
        }
    }
}

/// `<width> solid|dashed <colour>`.
fn line(value: &str) -> Option<Line> {
    let mut parts = value.splitn(3, ' ');
    // Width, style, colour; the colour may hold spaces
    let width = px(parts.next()?)?;
    let style = match parts.next()? {
        "solid" => LineStyle::Solid,
        "dashed" => LineStyle::Dashed,
        _ => return None,
    };
    // The colour is everything that is left
    Some(Line { width, style, paint: paint(parts.next()?)? })
}

/// The `font` shorthand: `[italic] <weight> <size>/<line> var(--font-sans|mono)`.
fn font(value: &str) -> Option<Decl> {
    // `inherit` takes the parent's font whole
    if value == "inherit" {
        return Some(Decl::FontInherit);
    }
    let (italic, value) = match value.strip_prefix("italic ") {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let mut parts = value.split_whitespace();
    // Weight, then `size/line`, then the family variable
    let weight = parts.next()?.parse().ok()?;
    let (size, line) = parts.next()?.split_once('/')?;
    // Only the two font variables are families
    let mono = match parts.next()? {
        "var(--font-sans)" => false,
        "var(--font-mono)" => true,
        _ => return None,
    };
    Some(Decl::Font(Font { italic, weight, size: px(size)?, line: px(line)?, mono }))
}

/// `none`, `1`, or `<grow> <shrink> <basis>`.
fn flex(value: &str) -> Option<Flex> {
    // One number is the grow factor; three are grow, shrink, basis
    if value == "none" {
        return Some(Flex::None);
    }
    // Anything else is unknown
    match *value.split_whitespace().collect::<Vec<_>>().as_slice() {
        [grow] => Some(Flex::Grow(grow.parse().ok()?)),
        [grow, shrink, basis] => {
            Some(Flex::Basis { grow: grow.parse().ok()?, shrink: shrink.parse().ok()?, px: px(basis)? })
        }
        _ => None,
    }
}

/// `none` or `translateX(<length>)`.
fn transform(value: &str) -> Option<Transform> {
    // Only horizontal moves are used
    if value == "none" {
        return Some(Transform::None);
    }
    let offset = value.strip_prefix("translateX(")?.strip_suffix(')')?;
    Some(Transform::TranslateX(len(offset)?))
}

/// The transitioned properties of the design, as the table names them.
fn transition(value: &str) -> Option<Decl> {
    // Property, duration and an optional delay
    let mut parts = value.split_whitespace();
    let property = ["background", "opacity", "transform"].into_iter().find(|p| Some(*p) == parts.clone().next())?;
    parts.next();
    let duration = ms(parts.next()?)?;
    let delay_ms = parts.next().map_or(Some(0), ms)?;
    Some(Decl::Transition { property, ms: duration, delay_ms })
}

/// The animations of the design: `vd-shake 150ms` and `vd-spin 800ms linear infinite`.
fn animation(value: &str) -> Option<Decl> {
    // Name and duration, then how it repeats
    let mut parts = value.split_whitespace();
    let name = parts.next()?;
    let name = ["vd-shake", "vd-spin"].into_iter().find(|n| *n == name)?;
    let duration = ms(parts.next()?)?;
    // `linear infinite` repeats; nothing runs once
    let repeats = match parts.collect::<Vec<_>>().as_slice() {
        [] => false,
        ["linear", "infinite"] => true,
        _ => return None,
    };
    Some(Decl::Animation { name, ms: duration, repeats })
}

/// A shadow token, or `none`.
fn shadow(value: &str) -> Option<Decl> {
    // A shadow is always a token in the design
    if value == "none" {
        return Some(Decl::Shadow(&[]));
    }
    // The variable must name a shadow, not some other token
    match token(var_name(value)?, AppTheme::Light)? {
        TokenValue::Shadow(layers) => Some(Decl::Shadow(layers)),
        _ => None,
    }
}

/// The declaration a `property: value` means; `None` for a property or form the table cannot express.
/// A keyword is matched by the caller, which has the entry's text to compare with.
fn declaration(property: &str, value: &str) -> Option<Decl> {
    Some(match property {
        // Size and place
        "width" => Decl::Width(len(value)?),
        "height" => Decl::Height(len(value)?),
        "min-width" => Decl::MinWidth(len(value)?),
        "min-height" => Decl::MinHeight(len(value)?),
        "max-width" => Decl::MaxWidth(len(value)?),
        "max-height" => Decl::MaxHeight(len(value)?),
        "top" => Decl::Top(len(value)?),
        "right" => Decl::Right(len(value)?),
        "bottom" => Decl::Bottom(len(value)?),
        "left" => Decl::Left(len(value)?),
        "inset" => Decl::Inset(len(value)?),
        // Spacing
        "padding" => Decl::Padding(sides(value, px)?),
        "padding-top" => Decl::PaddingTop(px(value)?),
        "padding-bottom" => Decl::PaddingBottom(px(value)?),
        "padding-left" => Decl::PaddingLeft(px(value)?),
        "margin" => Decl::Margin(sides(value, len)?),
        "margin-top" => Decl::MarginTop(len(value)?),
        "margin-right" => Decl::MarginRight(len(value)?),
        "margin-bottom" => Decl::MarginBottom(len(value)?),
        "margin-left" => Decl::MarginLeft(len(value)?),
        "gap" => Decl::Gap(px(value)?),
        // Corners, fills and lines
        // `inherit` follows the parent's corners
        "border-radius" if value == "inherit" => Decl::RadiusInherit,
        "border-radius" => Decl::Radius(sides(value, px)?),
        "background" => Decl::Background(paint(value)?),
        "color" => Decl::Color(paint(value)?),
        "border-color" => Decl::BorderColor(paint(value)?),
        "border-top-color" => Decl::BorderTopColor(paint(value)?),
        "border-right-color" => Decl::BorderRightColor(paint(value)?),
        "border-bottom-color" => Decl::BorderBottomColor(paint(value)?),
        // The checkbox tint and the toast level variables
        "accent-color" => Decl::AccentColor(paint(value)?),
        "--tone" => Decl::Tone(paint(value)?),
        "--tone-ink" => Decl::ToneInk(paint(value)?),
        "border" if value == "0" => Decl::Border(None),
        "border" => Decl::Border(Some(line(value)?)),
        "border-top" => Decl::BorderTop(line(value)?),
        "border-right" => Decl::BorderRight(line(value)?),
        "border-bottom" => Decl::BorderBottom(line(value)?),
        "border-width" => Decl::BorderWidth(sides(value, px)?),
        "outline" => Decl::Outline(line(value)?),
        "outline-offset" => Decl::OutlineOffset(px(value)?),
        "box-shadow" => shadow(value)?,
        // Type
        "font" => font(value)?,
        "font-size" => Decl::FontSize(px(value)?),
        "font-weight" => Decl::FontWeight(value.parse().ok()?),
        "line-height" => Decl::LineHeight(px(value)?),
        "letter-spacing" => Decl::LetterSpacingEm(value.strip_suffix("em")?.parse().ok()?),
        // Effects and motion
        "opacity" => Decl::Opacity(value.parse().ok()?),
        "filter" => Decl::Brightness(value.strip_prefix("brightness(")?.strip_suffix(')')?.parse().ok()?),
        "transition" => transition(value)?,
        "transition-delay" => Decl::TransitionDelayMs(ms(value)?),
        "animation" => animation(value)?,
        "transform" => Decl::Transform(transform(value)?),
        // Layout numbers
        "flex" => Decl::Flex(flex(value)?),
        "z-index" => Decl::ZIndex(layer(value)?),
        "aspect-ratio" => {
            let (w, h) = value.split_once('/')?;
            Decl::AspectRatio(w.trim().parse().ok()?, h.trim().parse().ok()?)
        }
        "stroke-width" => Decl::StrokeWidth(value.parse().ok()?),
        "border-spacing" => Decl::BorderSpacing(px(value)?),
        "grid-template-columns" => {
            let smallest = value.strip_prefix("repeat(auto-fill,minmax(")?.strip_suffix(",1fr))")?;
            Decl::GridColumnMin(px(smallest)?)
        }
        _ => return None,
    })
}

/// Why an entry does not satisfy one design declaration, if it does not.
fn mismatch(declaration_text: &str, decls: &[Decl]) -> Option<String> {
    let Some((property, value)) = declaration_text.split_once(':') else {
        return Some("is not a declaration".to_owned());
    };
    // Split at the first colon; a value may hold more
    let (property, value) = (property.trim(), value.trim());
    // A keyword property is compared as text
    if KEYWORDS.contains(&property) {
        let same = decls.iter().any(|d| matches!(d, Decl::Keyword(p, v) if *p == property && *v == value));
        return (!same).then(|| "is missing or different in the entry".to_owned());
    }
    // Equal as values: the spelling of a number does not matter
    match declaration(property, value) {
        Some(wanted) if decls.contains(&wanted) => None,
        Some(wanted) => Some(format!("is missing or different in the entry (the design means {wanted:?})")),
        None => Some("is a property or value the style table cannot express".to_owned()),
    }
}

/// Every finding of `html` against the style table, each naming the rule; empty when they agree.
pub fn check(html: &str) -> Result<Vec<String>, String> {
    let mut findings = Vec::new();
    for (selector, declarations) in component_rules(html)? {
        // A rule the desktop does not show is listed with its reason
        // Rules are reported in selector order (the sheet is sorted)
        if NOT_SHOWN.iter().any(|(listed, _)| *listed == selector) {
            continue;
        }
        // A shown rule needs an entry, and the entry every declaration of the rule
        let Some(entry) = rule(&selector) else {
            findings.push(format!("`{selector}`: no entry in ui-kit::style"));
            continue;
        };
        for text in &declarations {
            if let Some(why) = mismatch(text, entry.decls) {
                findings.push(format!("`{selector}` {{ {text} }}: {why}"));
            }
        }
    }
    Ok(findings)
}
