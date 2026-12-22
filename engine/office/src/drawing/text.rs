//! A text body laid out in its box: insets, anchoring, the style cascade, wrapping, autofit, bullets
//! (`$SRC` `slides/render.ts` `drawText`).

use std::collections::HashMap;

use vd_contracts::{EngineError, LinkRegion, LinkTarget, RectPt, ShowAction, TextRun};
use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};
use vd_engine_base::scene::{FontSpec, ItemKind, TextItem};

use super::DrawContext;
use super::query::{Placeholder, ph_of};
use super::theme::{EMU_PER_PT, Theme, color_of};

/// Automatic numbers beyond this are written as digits: roman numerals would grow without bound.
const MAX_LIST_NUMBER: f64 = 32_767.0;

/// The white space of a JavaScript `\s`.
pub(crate) fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// Spacing before or after a paragraph: points, or a fraction of the line.
#[derive(Clone, Copy, Debug)]
pub(super) enum Spacing {
    Points(f64),
    Percent(f64),
}

#[derive(Clone, Debug)]
pub(super) enum Bullet {
    None,
    Char(String),
    Auto { scheme: String, start: f64 },
}

/// Paragraph and run properties gathered through the style cascade.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextProps {
    pub(super) size: Option<f64>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    pub(super) underline: Option<bool>,
    pub(super) strike: Option<bool>,
    pub(super) color: Option<String>,
    pub(super) font: Option<String>,
    pub(super) baseline: Option<f64>,
    pub(super) align: Option<String>,
    pub(super) mar_l: Option<f64>,
    pub(super) indent: Option<f64>,
    pub(super) before: Option<Spacing>,
    pub(super) after: Option<Spacing>,
    pub(super) line_percent: Option<f64>,
    pub(super) line_points: Option<f64>,
    pub(super) bullet: Option<Bullet>,
    pub(super) bullet_color: Option<String>,
    pub(super) bullet_font: Option<String>,
}

fn spacing(node: Option<&XNode>) -> Option<Spacing> {
    node?;
    // Absolute (1/100 pt) or a share of the line (1/1000 %)
    let points = kid(node, "spcPts");
    Some(match points {
        Some(p) => Spacing::Points(num_attr(Some(p), "val").unwrap_or(0.0) / 100.0),
        None => Spacing::Percent(num_attr(kid(node, "spcPct"), "val").unwrap_or(0.0) / 100_000.0),
    })
}

/// Merges one list-style level, or a paragraph's `pPr`.
fn merge_level(into: &mut TextProps, p_pr: Option<&XNode>, theme: &Theme) {
    if p_pr.is_none() {
        return;
    }
    // Later levels override only what they state
    if let Some(align) = attr(p_pr, "algn").filter(|a| !a.is_empty()) {
        into.align = Some(align.to_owned());
    }
    into.mar_l = num_attr(p_pr, "marL").map(|v| v / EMU_PER_PT).or(into.mar_l);
    into.indent = num_attr(p_pr, "indent").map(|v| v / EMU_PER_PT).or(into.indent);
    into.before = spacing(kid(p_pr, "spcBef")).or(into.before);
    into.after = spacing(kid(p_pr, "spcAft")).or(into.after);
    // Line spacing is one of the two
    let line = kid(p_pr, "lnSpc");
    if let Some(percent) = kid(line, "spcPct") {
        into.line_percent = Some(num_attr(Some(percent), "val").unwrap_or(100_000.0) / 100_000.0);
        into.line_points = None;
    }
    if let Some(points) = kid(line, "spcPts") {
        into.line_points = Some(num_attr(Some(points), "val").unwrap_or(1200.0) / 100.0);
        into.line_percent = None;
    }
    // No bullet, a character, or automatic numbering
    if kid(p_pr, "buNone").is_some() {
        into.bullet = Some(Bullet::None);
    } else if let Some(c) = kid(p_pr, "buChar") {
        into.bullet = Some(Bullet::Char(c.attr("char").unwrap_or("•").to_owned()));
    } else if let Some(auto) = kid(p_pr, "buAutoNum") {
        let scheme = auto.attr("type").unwrap_or("arabicPeriod").to_owned();
        into.bullet = Some(Bullet::Auto { scheme, start: num_attr(Some(auto), "startAt").unwrap_or(1.0) });
    }
    // The bullet may have its own colour and font
    if let Some(color) = color_of(kid(p_pr, "buClr"), theme, None) {
        into.bullet_color = Some(color);
    }
    if let Some(font) = attr(kid(p_pr, "buFont"), "typeface").filter(|f| !f.is_empty()) {
        into.bullet_font = Some(font.to_owned());
    }
    // Default run properties of this level come last
    merge_run(into, kid(p_pr, "defRPr"), theme);
}

/// Merges run properties: size in 1/100 pt, theme fonts, colour, baseline shift.
fn merge_run(into: &mut TextProps, r: Option<&XNode>, theme: &Theme) {
    let Some(r) = r else { return };
    if let Some(size) = num_attr(Some(r), "sz").filter(|&s| s > 0.0 && s < 400_000.0) {
        into.size = Some(size / 100.0);
    }
    // Toggles change only when written
    let flag = |name: &str| r.attr(name).map(|v| v == "1" || v == "true");
    into.bold = flag("b").or(into.bold);
    into.italic = flag("i").or(into.italic);
    into.underline = r.attr("u").map(|u| u != "none").or(into.underline);
    into.strike = r.attr("strike").map(|s| s != "noStrike").or(into.strike);
    // Positive is superscript, negative subscript
    into.baseline = num_attr(Some(r), "baseline").map(|b| b / 100_000.0).or(into.baseline);
    // A solid colour, or the first stop of a gradient
    let fill = kid(Some(r), "solidFill").or_else(|| kid(Some(r), "gradFill"));
    if let Some(fill) = fill {
        let holder = if fill.name == "gradFill" { kid(kid(Some(fill), "gsLst"), "gs") } else { Some(fill) };
        if let Some(color) = color_of(holder, theme, None) {
            into.color = Some(color);
        }
    }
    // +mj-lt and +mn-lt name the theme's heading and body fonts
    if let Some(face) = attr(kid(Some(r), "latin"), "typeface").filter(|f| !f.is_empty()) {
        into.font = Some(
            match face {
                "+mj-lt" => &theme.major,
                "+mn-lt" => &theme.minor,
                _ => face,
            }
            .to_owned(),
        );
    }
}

fn roman(mut k: f64) -> String {
    // The subtractive pairs are steps of their own
    const STEPS: [(f64, &str); 13] = [
        (1000.0, "m"),
        (900.0, "cm"),
        (500.0, "d"),
        (400.0, "cd"),
        (100.0, "c"),
        (90.0, "xc"),
        (50.0, "l"),
        (40.0, "xl"),
        (10.0, "x"),
        (9.0, "ix"),
        (5.0, "v"),
        (4.0, "iv"),
        (1.0, "i"),
    ];
    let mut out = String::new();
    // Greedy by value
    // Each step is taken as often as it fits
    for (value, letters) in STEPS {
        while k >= value {
            out.push_str(letters);
            k -= value;
        }
    }
    out
}

/// Bijective base 26: a, b, ... z, aa.
fn alphabetic(k: f64) -> String {
    let mut out = Vec::new();
    let mut x = k;
    // There is no zero digit: z is followed by aa
    while x > 0.0 {
        let code = js::to_u32(97.0 + ((x - 1.0) % 26.0));
        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
        x = ((x - 1.0) / 26.0).floor();
    }
    // Digits came out least significant first
    out.into_iter().rev().collect()
}

/// An automatic bullet label.
fn auto_label(scheme: &str, n: f64) -> String {
    let bounded = n <= MAX_LIST_NUMBER;
    // The scheme name picks the numeral system
    // And the punctuation around it
    let base = match scheme {
        _ if bounded && scheme.starts_with("romanLc") => roman(n),
        _ if bounded && scheme.starts_with("romanUc") => roman(n).to_uppercase(),
        _ if bounded && scheme.starts_with("alphaLc") => alphabetic(n),
        _ if bounded && scheme.starts_with("alphaUc") => alphabetic(n).to_uppercase(),
        _ => js::number_to_string(n),
    };
    match scheme {
        _ if scheme.ends_with("ParenBoth") => format!("({base})"),
        _ if scheme.ends_with("ParenR") => format!("{base})"),
        _ if scheme.ends_with("Plain") => base,
        _ => format!("{base}."),
    }
}

/// A word or a space of one run, measured.
struct Atom<'x> {
    text: String,
    width: f64,
    /// Atoms merge only within one source run.
    run: usize,
    font: FontSpec,
    color: String,
    underline: bool,
    strike: bool,
    link: Option<&'x XNode>,
    space: bool,
    br: bool,
    dy: f64,
}

struct Laid<'x> {
    lines: Vec<Vec<Atom<'x>>>,
    props: TextProps,
    line_height: f64,
    label: Option<(String, FontSpec)>,
    label_color: Option<String>,
    before: f64,
    after: f64,
}

/// The layout or master placeholder matching a shape's: same index and type, else same type.
pub(crate) fn ph_match<'a>(list: &[&'a XNode], ph: Option<Placeholder<'_>>) -> Option<&'a XNode> {
    let ph = ph?;
    // Nothing matches a shape that is not a placeholder
    // Title-like and body-like types stand in for each other
    let norm = |t: Option<&str>| match t {
        Some("ctrTitle") => "title".to_owned(),
        Some("subTitle") | None => "body".to_owned(),
        Some(other) => other.to_owned(),
    };
    let wanted = norm(ph.kind);
    let by_index = ph
        .idx
        .and_then(|idx| list.iter().find(|s| ph_of(s).is_some_and(|p| p.idx == Some(idx) && norm(p.kind) == wanted)));
    let by_type = || {
        list.iter().find(|s| {
            let other = ph_of(s);
            // A shape with its own index only takes a same-type entry without one, except for titles
            norm(other.and_then(|p| p.kind)) == wanted
                && (ph.idx.is_none()
                    || other.and_then(|p| p.idx).is_none()
                    || matches!(ph.kind, Some("title" | "ctrTitle")))
        })
    };
    by_index.or_else(by_type).copied()
}

/// The master text style of a placeholder type.
fn style_key(kind: Option<&str>) -> &'static str {
    // Titles, body text and everything else have separate styles
    match kind {
        Some("title" | "ctrTitle") => "titleStyle",
        None | Some("body" | "subTitle" | "obj") => "bodyStyle",
        Some(_) => "otherStyle",
    }
}

/// `a:hlinkClick` as a link; external links are never fetched.
pub(crate) fn link_from(
    c: &mut DrawContext<'_, '_>,
    click: Option<&XNode>,
    rect: RectPt,
) -> Result<Option<LinkRegion>, EngineError> {
    let Some(click) = click else { return Ok(None) };
    let rel = c.rel(click.attr("r:id").or_else(|| click.attr("id")))?;
    // Built-in show actions are named in the action attribute
    let action = click.attr("action").unwrap_or_default();
    let step = |action| Some(LinkTarget::Action { action });
    // An external relationship is a web address; shown, then checked by the link policy
    let target = match rel {
        Some(r) if r.external => Some(LinkTarget::Url { url: r.target }),
        // A jump to a slide that is not in the list goes nowhere
        Some(r) if action.contains("sldjump") => c
            .slide_parts
            .iter()
            .position(|p| *p == r.target)
            .and_then(|i| u32::try_from(i).ok())
            .map(|slide| LinkTarget::Slide { slide }),
        _ if action.contains("nextslide") => step(ShowAction::Next),
        _ if action.contains("previousslide") || action.contains("prevslide") => step(ShowAction::Previous),
        _ if action.contains("firstslide") => step(ShowAction::First),
        _ if action.contains("lastslide") => step(ShowAction::Last),
        _ if action.contains("endshow") => step(ShowAction::EndShow),
        _ => None,
    };
    Ok(target.map(|target| LinkRegion { rect, target }))
}

/// Splits into words and runs of white space, keeping both.
fn split_spaces(text: &str) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let mut rest = text;
    // Each part is a maximal run of one class
    while let Some(first) = rest.chars().next() {
        let space = is_space(first);
        let end = rest.find(|c| is_space(c) != space).unwrap_or(rest.len());
        // The cut is on a character boundary because `find` returned it
        let (part, tail) = rest.split_at_checked(end).unwrap_or((rest, ""));
        out.push((part, space));
        rest = tail;
    }
    out
}

/// What the paragraphs of one text body share.
struct Body<'x> {
    paragraphs: Vec<&'x XNode>,
    sources: [Option<&'x XNode>; 4],
    defaults: TextProps,
    width: f64,
    wrap: bool,
    line_reduction: f64,
}

/// Lays out every paragraph at a font scale.
fn build<'x>(c: &mut DrawContext<'_, '_>, body: &Body<'x>, scale: f64) -> Vec<Laid<'x>> {
    let theme = c.theme;
    let mut out = Vec::new();
    // Automatic numbers count per list level
    let mut counters: HashMap<u64, f64> = HashMap::new();
    let mut run = 0usize;
    // One laid-out entry per paragraph
    for &p in &body.paragraphs {
        let p_pr = kid(Some(p), "pPr");
        // Levels past the ninth use the ninth
        let level = num_attr(p_pr, "lvl").unwrap_or(0.0).min(8.0);
        let mut props = body.defaults.clone();
        let name = format!("lvl{}pPr", js::number_to_string(level + 1.0));
        // Every source of the cascade is read at this level
        for source in body.sources {
            merge_level(&mut props, kid(source, &name), theme);
        }
        merge_level(&mut props, p_pr, theme);
        let mut atoms: Vec<Atom<'x>> = Vec::new();
        // Runs and fields become measured atoms; breaks force a new line
        for child in p.elements() {
            run = run.saturating_add(1);
            // A break carries the paragraph size so an empty line has a height
            if child.name == "br" {
                let font = FontSpec {
                    family: theme.minor.clone(),
                    size: props.size.unwrap_or(18.0) * scale,
                    bold: false,
                    italic: false,
                };
                atoms.push(Atom {
                    text: String::new(),
                    width: 0.0,
                    run,
                    font,
                    color: "#000000".to_owned(),
                    underline: false,
                    strike: false,
                    link: None,
                    space: false,
                    br: true,
                    dy: 0.0,
                });
                continue;
            }
            if child.name != "r" && child.name != "fld" {
                continue;
            }
            let mut rp = props.clone();
            merge_run(&mut rp, kid(Some(child), "rPr"), theme);
            // A slide-number field shows the live number; a date field its stored text
            let number = child.name == "fld" && child.attr("type").is_some_and(|t| t.starts_with("slidenum"));
            let raw = if number { c.slide_index.saturating_add(1).to_string() } else { text_of(kid(Some(child), "t")) };
            let shift = rp.baseline.unwrap_or(0.0);
            let full = rp.size.unwrap_or(18.0);
            // Raised and lowered text is two thirds as large
            let size = full * scale * if shift == 0.0 { 1.0 } else { 0.67 };
            let font = FontSpec {
                family: rp.font.clone().unwrap_or_else(|| theme.minor.clone()),
                size,
                bold: rp.bold == Some(true),
                italic: rp.italic == Some(true),
            };
            c.out.use_font(&font.family);
            // A link without a colour takes the theme link colour
            let link = kid(kid(Some(child), "rPr"), "hlinkClick");
            let color = rp.color.clone().unwrap_or_else(|| match link {
                Some(_) => theme.colors.get("hlink").cloned().unwrap_or_else(|| "#0563c1".to_owned()),
                None => "#000000".to_owned(),
            });
            // Words and spaces are measured apart so that lines break between words
            for (part, space) in split_spaces(&raw) {
                let text = if space { " " } else { part };
                atoms.push(Atom {
                    text: text.to_owned(),
                    width: c.fonts.measure(text, &font),
                    run,
                    font: font.clone(),
                    color: color.clone(),
                    underline: rp.underline == Some(true) || link.is_some(),
                    strike: rp.strike == Some(true),
                    link,
                    space,
                    br: false,
                    dy: -shift * full * scale,
                });
            }
        }
        let end_size = num_attr(kid(Some(p), "endParaRPr"), "sz").filter(|&s| s != 0.0);
        let level_key = level.to_bits();
        // Characters, or numbers per level; a paragraph without a bullet restarts the count
        let visible = atoms.iter().any(|a| !a.space);
        let label = match props.bullet.as_ref().filter(|b| visible && !matches!(b, Bullet::None)) {
            Some(Bullet::Auto { scheme, start }) => {
                let n = counters.get(&level_key).copied().unwrap_or(start - 1.0) + 1.0;
                counters.insert(level_key, n);
                Some(auto_label(scheme, n))
            }
            Some(Bullet::Char(c)) => Some(c.clone()),
            _ => {
                counters.remove(&level_key);
                None
            }
        };
        // The largest run sizes the line; an empty paragraph uses its end mark
        let size = match atoms.iter().map(|a| a.font.size).reduce(f64::max) {
            Some(largest) => largest,
            None => end_size.map_or_else(|| props.size.unwrap_or(18.0), |s| s / 100.0) * scale,
        };
        let first_family = atoms.first().map_or_else(|| theme.minor.clone(), |a| a.font.family.clone());
        let vertical = c.fonts.vertical(&FontSpec { family: first_family.clone(), size, bold: false, italic: false });
        // Font metrics times the percentage, or an absolute height
        let natural = vertical.ascent + vertical.descent + vertical.line_gap;
        let natural = if natural == 0.0 || natural.is_nan() { size * 1.2 } else { natural };
        let line_height = match props.line_points {
            Some(points) => points * scale,
            None => natural * (props.line_percent.unwrap_or(1.0) - body.line_reduction).max(0.5),
        };
        // Space before and after, a percentage being of the line
        let gap = |s: Option<Spacing>| match s {
            Some(Spacing::Points(points)) => points,
            Some(Spacing::Percent(share)) => share * size * 1.2,
            None => 0.0,
        };
        // A symbol font cannot draw the label, so the text's font does
        let label = label.filter(|l| !l.is_empty()).map(|label| {
            let symbol = |f: &str| {
                let f = f.to_ascii_lowercase();
                f.contains("symbol") || f.contains("wingding")
            };
            let family = props.bullet_font.clone().filter(|f| !symbol(f)).unwrap_or(first_family);
            let size = atoms.first().map_or(size, |a| a.font.size);
            (label, FontSpec { family, size, bold: false, italic: false })
        });
        let label_color =
            props.bullet_color.clone().or_else(|| atoms.iter().find(|a| !a.space).map(|a| a.color.clone()));
        // Greedy wrapping; the bullet sits in the hanging indent before the margin
        let mar_l = props.mar_l.unwrap_or(0.0);
        let mut lines: Vec<Vec<Atom<'x>>> = vec![Vec::new()];
        let mut x = mar_l;
        let mut has_word = false;
        for atom in atoms {
            // A break starts a new line at the margin
            if atom.br {
                lines.push(Vec::new());
                (x, has_word) = (mar_l, false);
                continue;
            }
            let Some(line) = lines.last_mut() else { break };
            if atom.space && line.is_empty() {
                continue;
            }
            if body.wrap && !atom.space && x + atom.width > body.width + 0.01 && has_word {
                (x, has_word) = (mar_l + atom.width, true);
                lines.push(vec![atom]);
                continue;
            }
            x += atom.width;
            has_word |= !atom.space;
            line.push(atom);
        }
        let (before, after) = (gap(props.before), gap(props.after));
        out.push(Laid { lines, props, line_height, label, label_color, before, after });
    }
    out
}

fn total(laid: &[Laid<'_>]) -> f64 {
    // Space before the first and after the last paragraph is not counted
    let last = laid.len().saturating_sub(1);
    laid.iter().enumerate().fold(0.0, |sum, (i, q)| {
        let lines = f64::from(u32::try_from(q.lines.len()).unwrap_or(u32::MAX));
        sum + if i > 0 { q.before } else { 0.0 } + lines * q.line_height + if i < last { q.after } else { 0.0 }
    })
}

/// A text item without underline or strike.
// Plain: the caller adds underline and strike
fn text_item(x: f64, y: f64, text: &str, font: &FontSpec, color: &str, width: f64) -> TextItem {
    TextItem {
        x,
        y,
        text: text.to_owned(),
        font: font.clone(),
        color: color.to_owned(),
        width,
        // Callers set these from the run
        underline: false,
        strike: false,
        anchor: None,
        // Slide text is never stretched or turned here
        stretch: None,
        tracking: None,
        underline_style: None,
        underline_color: None,
        rotate: None,
        // No rotation, so no origin
        origin: None,
    }
}

/// Where a paragraph's lines go.
struct LineBox {
    left: f64,
    width: f64,
}

/// Draws one line at `y`: the bullet, then the runs, their links and their text layer.
fn draw_line(
    c: &mut DrawContext<'_, '_>,
    q: &Laid<'_>,
    line: &[Atom<'_>],
    first: bool,
    at: &LineBox,
    y: f64,
) -> Result<(), EngineError> {
    // Trailing spaces take no part in the alignment
    let end = line.iter().rposition(|a| !a.space).map_or(0, |i| i.saturating_add(1));
    let line = line.get(..end).unwrap_or_default();
    let line_width: f64 = line.iter().fold(0.0, |sum, a| sum + a.width);
    // Centred and right aligned lines are measured without the trailing spaces
    let mar_l = q.props.mar_l.unwrap_or(0.0);
    let align = q.props.align.as_deref().unwrap_or("l");
    let baseline = y + q.line_height * 0.8;
    let mut x = at.left
        + match align {
            "ctr" => mar_l + (at.width - mar_l - line_width) / 2.0,
            "r" => at.width - line_width,
            _ => mar_l,
        };
    if let Some((label, font)) = q.label.as_ref().filter(|_| first) {
        // Left aligned text hangs the bullet at marL + indent; other alignments put it before the text
        let hanging = at.left + (mar_l + q.props.indent.unwrap_or(0.0)).max(0.0);
        let label_x = if align == "l" { hanging } else { x - c.fonts.measure(&format!("{label} "), font) };
        let color = q.label_color.as_deref().unwrap_or("#000000");
        let width = c.fonts.measure(label, font);
        c.emit(ItemKind::Text(text_item(label_x, baseline, label, font, color, width)).into());
    }
    let (mut texts, mut edges) = (String::new(), Vec::new());
    let mut i = 0usize;
    // Each group of like atoms is one text item
    while let Some(a) = line.get(i) {
        // Neighbours that look the same become one item
        let same = |b: &&Atom<'_>| {
            b.run == a.run && b.color == a.color && b.underline == a.underline && b.dy.to_bits() == a.dy.to_bits()
        };
        let (mut text, mut width) = (String::new(), 0.0);
        for b in line.iter().skip(i).take_while(same) {
            text.push_str(&b.text);
            width += b.width;
            i = i.saturating_add(1);
        }
        let mut item = text_item(x, baseline + a.dy, &text, &a.font, &a.color, width);
        (item.underline, item.strike) = (a.underline, a.strike);
        c.emit(ItemKind::Text(item).into());
        if a.link.is_some() {
            let rect = RectPt { x, y, w: width, h: q.line_height };
            if let Some(link) = link_from(c, a.link, rect)? {
                c.out.links.push(link);
            }
        }
        // Character edges across the merged runs
        if edges.is_empty() {
            edges.push(x);
        }
        edges.extend(c.fonts.edges(&text, &a.font).iter().skip(1).map(|e| x + e));
        texts.push_str(&text);
        x += width;
    }
    // A blank line, or one whose edges do not add up, has no text layer
    let complete = edges.len() == js::utf16_len(&texts).saturating_add(1);
    if let (false, true, Some(&from), Some(&to)) = (texts.chars().all(is_space), complete, edges.first(), edges.last())
    {
        let rect = RectPt { x: from, y, w: to - from, h: q.line_height };
        c.out.runs.push(TextRun { rect, text: texts, edges_pt: edges, turn: None });
    }
    Ok(())
}

fn list_style(shape: Option<&XNode>) -> Option<&XNode> {
    // A placeholder's own list style
    path(shape, &["txBody", "lstStyle"])
}

/// Lays out and draws a text body in `frame`.
pub(crate) fn draw_text(
    c: &mut DrawContext<'_, '_>,
    tx: &XNode,
    ph: Option<Placeholder<'_>>,
    frame: RectPt,
    is_cell: bool,
    defaults: TextProps,
) -> Result<(), EngineError> {
    let body_pr = kid(Some(tx), "bodyPr");
    // Insets in EMU, by default 0.1" at the sides and 0.05" above and below
    let inset = |name: &str, fallback: f64| num_attr(body_pr, name).unwrap_or(fallback) / EMU_PER_PT;
    let (l, top, r, b) =
        (inset("lIns", 91_440.0), inset("tIns", 45_720.0), inset("rIns", 91_440.0), inset("bIns", 45_720.0));
    // A box smaller than its insets still has room for something
    let width = (frame.w - l - r).max(4.0);
    let height = (frame.h - top - b).max(4.0);
    // Titles are centred vertically unless stated
    let title = matches!(ph.and_then(|p| p.kind), Some("title" | "ctrTitle"));
    let anchor = attr(body_pr, "anchor").unwrap_or(if title { "ctr" } else { "t" });
    let autofit = kid(body_pr, "normAutofit");
    let stored_scale = num_attr(autofit, "fontScale");
    // The cascade, weakest first: master text style, master shape, layout shape, the shape itself
    let key = ph.map_or("otherStyle", |p| style_key(p.kind));
    let master = c.master_styles;
    let sources = [
        kid(master, if is_cell { "otherStyle" } else { key }),
        list_style(ph_match(&c.master_ph, ph)),
        list_style(ph_match(&c.layout_ph, ph)),
        kid(Some(tx), "lstStyle"),
    ];
    let body = Body {
        paragraphs: kids(Some(tx), Some("p")),
        sources,
        defaults,
        width,
        wrap: attr(body_pr, "wrap") != Some("none"),
        line_reduction: num_attr(autofit, "lnSpcReduction").unwrap_or(0.0) / 100_000.0,
    };
    // The stored scale, else shrink by tenths until the text fits
    let mut scale = stored_scale.map_or(1.0, |s| s / 100_000.0);
    let mut laid = build(c, &body, scale);
    if autofit.is_some() && stored_scale.is_none() {
        for _ in 0..6 {
            if total(&laid) <= height {
                break;
            }
            scale *= 0.9;
            laid = build(c, &body, scale);
        }
    }
    // Anchoring moves the whole block
    let shift = match anchor {
        "ctr" => (height - total(&laid)) / 2.0,
        "b" => height - total(&laid),
        _ => 0.0,
    };
    let mut y = frame.y + top + shift;
    let at = LineBox { left: frame.x + l, width };
    // Paragraphs flow downward
    for (i, q) in laid.iter().enumerate() {
        if i > 0 {
            y += q.before;
        }
        for (k, line) in q.lines.iter().enumerate() {
            draw_line(c, q, line, k == 0, &at, y)?;
            y += q.line_height;
        }
        y += q.after;
    }
    Ok(())
}
