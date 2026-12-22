//! Box layout of equations: fractions, scripts, radicals, n-ary operators, delimiters and matrices (`$SRC`
//! `word/math.ts`). Layout constants are fixed fractions of the em; stretched signs are drawn as paths.

use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::js;
use vd_engine_base::scene::{
    FontSpec, ItemKind, LineItem, Paint, PathItem, RectItem, SceneItem, TextItem, offset_item,
};

use super::math::{MAX_NODES, Node, Script};
use crate::word::model::RunStyle;

/// Font family equations are set in (the font database substitutes it).
const MATH_FONT: &str = "Cambria Math";

/// Spacing class of an atom.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Class {
    #[default]
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punct,
}

/// A laid-out box: width, extent above and below the baseline (y down), items relative to (0, baseline).
#[derive(Clone, Default)]
pub(super) struct Box_ {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub items: Vec<SceneItem>,
    class: Class,
    /// Alignment points (`&`).
    marks: Vec<f64>,
}

/// Font, base size, colour, display style, script level and the node budget.
#[derive(Clone, Copy)]
struct Env<'a> {
    fonts: &'a FontDb,
    size: f64,
    color: &'a str,
    display: bool,
    level: usize,
}

impl Env<'_> {
    /// Font size at this level (text, script, script-script).
    fn em(&self) -> f64 {
        self.size * [1.0, 0.7, 0.5].get(self.level).copied().unwrap_or(0.5)
    }

    /// One level smaller, never in display style.
    fn smaller(&self) -> Self {
        Self { level: (self.level + 1).min(2), display: false, ..*self }
    }

    /// The math axis, and rule thickness (never thinner than 0.4 pt).
    fn axis(&self) -> f64 {
        0.25 * self.em()
    }

    fn thickness(&self) -> f64 {
        (0.05 * self.em()).max(0.4)
    }

    fn stroke(&self, d: String, width: f64) -> SceneItem {
        let stroke = Some(self.color.to_owned());
        ItemKind::Path(PathItem { d, fill: None, stroke, stroke_width: Some(width), dash: false }).into()
    }

    fn rule(&self, x: f64, y: f64, w: f64, h: f64) -> SceneItem {
        let fill = Some(Paint::Color(self.color.to_owned()));
        ItemKind::Rect(RectItem { x, y, w, h, fill, ..RectItem::default() }).into()
    }

    fn line(&self, x1: f64, y1: f64, x2: f64, y2: f64) -> SceneItem {
        let color = self.color.to_owned();
        ItemKind::Line(LineItem { x1, y1, x2, y2, color, width: self.thickness(), dash: false }).into()
    }
}

/// A number as it is written into path data.
fn n(value: f64) -> String {
    js::number_to_string(value)
}

/// Items shifted.
fn moved(items: &[SceneItem], dx: f64, dy: f64) -> Vec<SceneItem> {
    if dx == 0.0 && dy == 0.0 { items.to_vec() } else { items.iter().map(|i| offset_item(i, dx, dy)).collect() }
}

/// Class of one character.
fn class_of(c: char) -> Class {
    // Operators and brackets by table
    if "+−±∓×÷·∗∘∙⊕⊖⊗⊘∪∩∧∨∖⋅".contains(c) {
        Class::Bin
    } else if "=<>≤≥≠≈≡≢∼≃≅≆∝→←↔⇒⇐⇔↦∈∉∋⊂⊃⊆⊇⊄⊅≪≫≺≻∣∥⊥:≔≝≜".contains(c)
    {
        Class::Rel
    } else if ",;".contains(c) {
        // Everything else is an ordinary atom
        Class::Punct
    } else if "([{⟨⌊⌈".contains(c) {
        Class::Open
    } else if ")]}⟩⌋⌉!".contains(c) {
        Class::Close
    } else {
        Class::Ord
    }
}

/// A text atom: measured width, extents approximated from the em (only advances are measured).
fn text_box(e: Env<'_>, text: &str, italic: bool, bold: bool, class: Class, size: f64) -> Box_ {
    // Width from the font metrics
    let font = FontSpec { family: MATH_FONT.to_owned(), size, bold, italic };
    let width = e.fonts.measure(text, &font);
    let descends = text.chars().any(|c| "gjpqyβγζημξρςφχψ,;()[]{}|/@Q".contains(c));
    let item = TextItem {
        x: 0.0,
        y: 0.0,
        // Descenders, brackets and commas reach below the baseline
        text: text.to_owned(),
        font,
        color: e.color.to_owned(),
        width,
        underline: false,
        strike: false,
        anchor: None,
        // One text item at the origin
        stretch: None,
        tracking: None,
        underline_style: None,
        underline_color: None,
        rotate: None,
        origin: None,
    };
    // Glyph extents are fixed fractions of the size
    Box_ {
        width,
        ascent: size * 0.72,
        descent: if descends { size * 0.22 } else { 0.0 },
        items: vec![ItemKind::Text(item).into()],
        class,
        marks: Vec::new(),
    }
}

/// A character of the math text style.
fn glyph(e: Env<'_>, text: &str, class: Class) -> Box_ {
    text_box(e, text, false, false, class, e.em())
}

/// Letters drawn in math italic by default (Latin, and lower-case Greek).
fn italic_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) || "ϑϕϖϱϵ".contains(c)
}

/// Atoms of one run; `&` becomes an alignment mark.
fn run_boxes(e: Env<'_>, text: &str, style: Option<&str>, normal: bool, upright: bool, out: &mut Vec<Box_>) {
    // Ordinary characters collect into one atom
    let mut word = String::new();
    let mut slanted = false;
    let bold = matches!(style, Some("b" | "bi"));
    let flush = |word: &mut String, slanted: bool, out: &mut Vec<Box_>| {
        if !word.is_empty() {
            out.push(text_box(e, word, slanted, bold, Class::Ord, e.em()));
            word.clear();
        }
    };
    for raw in text.chars().take(10_000) {
        // Word shows a hyphen-minus in an equation as a minus sign
        let c = if raw == '-' && !normal { '−' } else { raw };
        if c == '&' {
            flush(&mut word, slanted, out);
            out.push(Box_ { marks: vec![0.0], ..Box_::default() });
            // Each operator is its own atom
            continue;
        }
        let class = if normal { Class::Ord } else { class_of(c) };
        // An explicit style wins; otherwise letters are italic
        let italic =
            !upright && !normal && (matches!(style, Some("i" | "bi")) || (style.is_none() && italic_letter(c)));
        if class != Class::Ord {
            flush(&mut word, slanted, out);
            out.push(text_box(e, c.encode_utf8(&mut [0; 4]), false, bold, class, e.em()));
            continue;
        }
        if italic != slanted {
            flush(&mut word, slanted, out);
        }
        word.push(c);
        slanted = italic;
    }
    flush(&mut word, slanted, out);
}

/// Space between two atoms, in eighteenths of the em.
fn space_between(left: Class, right: Class) -> f64 {
    // Nothing inside brackets or before punctuation
    if left == Class::Open || right == Class::Close || right == Class::Punct {
        0.0
    } else if left == Class::Rel || right == Class::Rel {
        // Relations widest, then binary operators
        if left == right { 0.0 } else { 5.0 }
    } else if left == Class::Bin || right == Class::Bin {
        4.0
    } else if left == Class::Punct || (left == Class::Op && matches!(right, Class::Ord | Class::Open)) {
        3.0
    } else {
        0.0
    }
}

/// A horizontal row with inter-atom spacing; a binary operator with nothing to its left becomes unary.
fn row_of(e: Env<'_>, boxes: &[Box_]) -> Box_ {
    // Boxes are placed left to right
    let mut out = Box_::default();
    let mut previous = None;
    for b in boxes {
        // Alignment marks only record their position
        if !b.marks.is_empty() && b.items.is_empty() && b.width == 0.0 {
            out.marks.push(out.width);
            continue;
        }
        let unary = b.class == Class::Bin
            && matches!(previous, None | Some(Class::Bin | Class::Rel | Class::Open | Class::Punct | Class::Op));
        let class = if unary { Class::Ord } else { b.class };
        // Spacing applies only at text size
        if let Some(previous) = previous.filter(|_| e.level == 0) {
            out.width += (space_between(previous, class) / 18.0) * e.em();
        }
        out.items.extend(moved(&b.items, out.width, 0.0));
        out.width += b.width;
        (out.ascent, out.descent) = (out.ascent.max(b.ascent), out.descent.max(b.descent));
        previous = Some(class);
    }
    out
}

/// The layout of one equation: the environment and the node budget its whole tree shares.
struct Layout {
    budget: u32,
}

impl Layout {
    /// An argument as a row.
    fn row(&mut self, e: Env<'_>, arg: &[Node]) -> Box_ {
        // Each node becomes a box (a run several)
        let mut boxes = Vec::new();
        for node in arg {
            if self.budget == 0 {
                break;
            }
            // The budget bounds the work of a hostile equation
            self.budget -= 1;
            match node {
                Node::Run { text, style, normal } => {
                    run_boxes(e, text, style.as_deref(), *normal, false, &mut boxes);
                }
                other => boxes.push(self.node(e, other)),
            }
        }
        row_of(e, &boxes)
    }

    fn fraction(&mut self, e: Env<'_>, kind: &str, num: &[Node], den: &[Node]) -> Box_ {
        // Linear and skewed fractions sit on the baseline
        if kind == "lin" || kind == "skw" {
            // Baselines clear the bar by a gap
            let parts = [self.row(e, num), glyph(e, "/", Class::Ord), self.row(e, den)];
            return row_of(e, &parts);
        }
        // Stacked: display fractions keep the size, inline ones shrink a level
        let inner = if e.display { Env { display: false, ..e } } else { e.smaller() };
        let (num, den) = (self.row(inner, num), self.row(inner, den));
        let (em, axis, t) = (e.em(), e.axis(), e.thickness());
        let pick = |display: f64, inline: f64| (if e.display { display } else { inline }) * em;
        let gap = pick(0.12, 0.04);
        let up = pick(0.68, 0.39).max(axis + t / 2.0 + gap + num.descent);
        let down = pick(0.69, 0.34).max(gap + den.ascent - axis + t / 2.0);
        let width = num.width.max(den.width) + 2.0 * (0.08 * em);
        let mut items = moved(&num.items, (width - num.width) / 2.0, -up);
        items.extend(moved(&den.items, (width - den.width) / 2.0, down));
        if kind == "bar" {
            items.push(e.rule(0.0, -axis - t / 2.0, width, t));
        }
        Box_ { width, ascent: up + num.ascent, descent: down + den.descent, items, ..Box_::default() }
    }

    fn scripts(&mut self, e: Env<'_>, kind: Script, base: &[Node], sub: &[Node], sup: &[Node]) -> Box_ {
        // Scripts one level smaller, shifted from the base's extents, kept apart by a minimum gap
        let base = self.row(e, base);
        // Raise and drop from the base's extents
        let small = e.smaller();
        // Extents cover whichever scripts exist
        let sub = if kind == Script::Sup { Box_::default() } else { self.row(small, sub) };
        let sup = if kind == Script::Sub { Box_::default() } else { self.row(small, sup) };
        let em = e.em();
        let up = (0.36 * em).max(base.ascent - 0.25 * em).max(sup.descent + 0.11 * em);
        let mut down = (0.2 * em).max(base.descent + 0.05 * em).max(sub.ascent - 0.36 * em);
        if matches!(kind, Script::Both | Script::Pre) {
            let gap = (up - sup.descent) - (sub.ascent - down);
            if gap < 0.2 * em {
                down += 0.2 * em - gap;
            }
        }
        // A pre-script sits before its base
        let side = sub.width.max(sup.width);
        let pre = kind == Script::Pre;
        let (base_x, script_x) = if pre { (side, 0.0) } else { (0.0, base.width) };
        let mut items = moved(&base.items, base_x, 0.0);
        if kind != Script::Sub {
            items.extend(moved(&sup.items, script_x + if pre { side - sup.width } else { 0.0 }, -up));
        }
        if kind != Script::Sup {
            items.extend(moved(&sub.items, script_x + if pre { side - sub.width } else { 0.0 }, down));
        }
        let ascent = base.ascent.max(if kind == Script::Sub { 0.0 } else { up + sup.ascent });
        let descent = base.descent.max(if kind == Script::Sup { 0.0 } else { down + sub.descent });
        Box_ { width: base.width + side + 0.05 * em, ascent, descent, items, ..Box_::default() }
    }

    fn radical(&mut self, e: Env<'_>, degree: &[Node], hide: bool, body: &[Node]) -> Box_ {
        // A stroked tick plus the overbar above the body
        let body = self.row(e, body);
        // The sign grows with the body
        let (em, t) = (e.em(), e.thickness());
        let gap = (if e.display { 0.15 } else { 0.05 }) * em + t;
        let (top, bottom) = (-(body.ascent + gap + t / 2.0), body.descent + 0.06 * em);
        let h = bottom - top;
        let sign = 0.56 * em + h * 0.05;
        let level = Env { level: 2, display: false, ..e };
        let degree = (!hide && !degree.is_empty()).then(|| self.row(level, degree));
        // A wide degree pushes the whole radical right
        let x = degree.as_ref().map_or(0.0, |d| (d.width - sign * 0.55).max(0.0));
        let d = format!(
            "M{} {} L{} {} L{} {} L{} {} L{} {}",
            n(x),
            // The degree is set smallest
            n(bottom - h * 0.42),
            n(x + sign * 0.22),
            n(bottom - h * 0.5),
            n(x + sign * 0.5),
            n(bottom),
            n(x + sign),
            n(top),
            n(x + sign + body.width + 0.05 * em),
            n(top)
        );
        let mut items = vec![e.stroke(d, t)];
        // Tick, down stroke, up stroke, overbar
        items.extend(moved(&body.items, x + sign, 0.0));
        let mut degree_top = 0.0;
        if let Some(degree) = &degree {
            items.extend(moved(&degree.items, x + sign * 0.55 - degree.width, bottom - h * 0.55));
            degree_top = -(bottom - h * 0.55) + degree.ascent;
        }
        Box_ {
            width: x + sign + body.width + 0.1 * em,
            ascent: (-top + t / 2.0).max(degree_top),
            descent: bottom,
            items,
            ..Box_::default()
        }
    }

    /// An n-ary operator: the enlarged sign centred on the axis, limits above and below or beside it, the operand.
    #[allow(clippy::too_many_arguments)]
    fn nary(
        &mut self,
        e: Env<'_>,
        chr: &str,
        under_over: Option<bool>,
        sub: Option<&[Node]>,
        sup: Option<&[Node]>,
        body: &[Node],
    ) -> Box_ {
        // Integrals take their limits beside, other operators above and below
        let (em, axis) = (e.em(), e.axis());
        // The box spans operator, limits and operand
        let integral = chr.chars().any(|c| "∫∬∭∮∯∰∱∲∳⨌".contains(c));
        let stacked = under_over.unwrap_or(!integral);
        // Larger in display style; its middle sits on the math axis
        let size = em * if e.display { 1.6 } else { 1.25 };
        let op = text_box(e, chr, false, false, Class::Op, size);
        let dy = 0.25 * size - axis;
        let (top, bottom) = (0.75 * size - dy, 0.25 * size + dy);
        let small = e.smaller();
        let sub = sub.map(|a| self.row(small, a)).unwrap_or_default();
        let sup = sup.map(|a| self.row(small, a)).unwrap_or_default();
        let mut items = Vec::new();
        // The sign is centred on the axis
        let (mut ascent, mut descent) = (top, bottom);
        let width = if stacked {
            let width = op.width.max(sub.width).max(sup.width);
            items.extend(moved(&op.items, (width - op.width) / 2.0, dy));
            let gap = 0.1 * em;
            if sup.width != 0.0 {
                let y = -(top + gap + sup.descent);
                items.extend(moved(&sup.items, (width - sup.width) / 2.0, y));
                ascent = -y + sup.ascent;
            }
            if sub.width != 0.0 {
                let y = bottom + gap + sub.ascent;
                // Limits one level smaller
                items.extend(moved(&sub.items, (width - sub.width) / 2.0, y));
                descent = y + sub.descent;
            }
            width
        } else {
            // Beside the sign, the upper one nudged right for the integral's slant
            items.extend(moved(&op.items, 0.0, dy));
            let (sup_y, sub_y) = (-(top - sup.ascent * 0.6), bottom - sub.ascent * 0.3);
            let slant = if integral { 0.1 * size } else { 0.0 };
            if sup.width != 0.0 {
                items.extend(moved(&sup.items, op.width + slant, sup_y));
                ascent = ascent.max(-sup_y + sup.ascent);
            }
            if sub.width != 0.0 {
                items.extend(moved(&sub.items, op.width, sub_y));
                descent = descent.max(sub_y + sub.descent);
            }
            // The operand follows after a thin space
            op.width + sub.width.max(sup.width + slant)
        };
        let body = self.row(e, body);
        let gap = if body.width == 0.0 { 0.0 } else { (3.0 / 18.0) * em };
        items.extend(moved(&body.items, width + gap, 0.0));
        Box_ {
            width: width + gap + body.width,
            ascent: ascent.max(body.ascent),
            descent: descent.max(body.descent),
            items,
            class: Class::Op,
            marks: Vec::new(),
        }
    }

    /// Delimiters around elements: characters at normal height, paths stretched when the content is taller.
    fn delimiters(&mut self, e: Env<'_>, beg: &str, end: &str, sep: &str, elems: &[Vec<Node>]) -> Box_ {
        // One delimiter or separator
        let (em, axis) = (e.em(), e.axis());
        // Tall content gets stretched paths
        let elems: Vec<Box_> = elems.iter().map(|x| self.row(e, x)).collect();
        let above = elems.iter().fold(0.0, |m: f64, b| m.max(b.ascent));
        let below = elems.iter().fold(0.0, |m: f64, b| m.max(b.descent));
        let tall = above > 0.82 * em || below > 0.3 * em;
        // Symmetric about the axis, covering the content
        let half = (above - axis).max(below + axis).max(0.5 * em) + 0.08 * em;
        let (top, bottom) = (-axis - half, -axis + half);
        let width = (0.3 * em).max(0.33 * em + (bottom - top) * 0.04);
        let t = (0.06 * em).max(0.5);
        let piece = |ch: &str, class: Class| -> Box_ {
            if ch.is_empty() {
                return Box_::default();
            }
            match tall.then(|| delimiter_path(ch, width, top, bottom)).flatten() {
                // Elements separated by the separator
                Some(d) => {
                    let items = vec![e.stroke(d, t)];
                    Box_ { width, ascent: -top, descent: bottom, items, class, marks: Vec::new() }
                }
                None => glyph(e, ch, class),
            }
        };
        let mut parts = vec![piece(beg, Class::Open)];
        for (i, b) in elems.into_iter().enumerate() {
            if i > 0 {
                // A little room on both sides of the separator
                let mut s = piece(sep, Class::Ord);
                let pad = 0.1 * em;
                s.items = moved(&s.items, pad, 0.0);
                s.width += 2.0 * pad;
                parts.push(s);
            }
            parts.push(Box_ { class: Class::Ord, ..b });
        }
        parts.push(piece(end, Class::Close));
        row_of(e, &parts)
    }

    /// An accent over the base: arrows and the overline span it, others are characters centred over it.
    fn accent(&mut self, e: Env<'_>, chr: &str, body: &[Node]) -> Box_ {
        // Wide accents span the base
        let base = self.row(e, body);
        let (em, t) = (e.em(), e.thickness());
        let y = -(base.ascent + 0.12 * em);
        if matches!(chr, "\u{305}" | "\u{20d7}" | "\u{20d6}" | "\u{20e1}") {
            let width = base.width.max(0.5 * em);
            let head = 0.12 * em;
            let mut items = moved(&base.items, (width - base.width) / 2.0, 0.0);
            items.push(e.line(0.0, y, width, y));
            // Heads of the arrow forms
            if matches!(chr, "\u{20d7}" | "\u{20e1}") {
                let x = width - head * 1.5;
                let d = format!("M{} {} L{} {} L{} {}", n(x), n(y - head), n(width), n(y), n(x), n(y + head));
                items.push(e.stroke(d, t));
            }
            if matches!(chr, "\u{20d6}" | "\u{20e1}") {
                let x = n(head * 1.5);
                let d = format!("M{x} {} L0 {} L{x} {}", n(y - head), n(y), n(y + head));
                items.push(e.stroke(d, t));
            }
            return Box_ { width, ascent: -y + head + t, descent: base.descent, items, ..Box_::default() };
        }
        // The spacing form of a combining accent, raised by how far the base reaches above the x-height
        let spacing = match chr {
            // The character form
            "\u{300}" => "`",
            "\u{301}" => "´",
            "\u{302}" => "ˆ",
            "\u{303}" => "˜",
            "\u{304}" => "¯",
            "\u{306}" => "˘",
            "\u{307}" => "˙",
            "\u{308}" => "¨",
            "\u{30a}" => "˚",
            // Centred over the base
            "\u{30c}" => "ˇ",
            other => other,
        };
        let mark = glyph(e, spacing, Class::Ord);
        let width = base.width.max(mark.width);
        let dy = -(base.ascent - 0.45 * em).max(0.0);
        let mut items = moved(&base.items, (width - base.width) / 2.0, 0.0);
        items.extend(moved(&mark.items, (width - mark.width) / 2.0, dy));
        let ascent = base.ascent.max(-dy + 0.78 * em);
        Box_ { width, ascent, descent: base.descent, items, ..Box_::default() }
    }

    /// A group character under or over the base: braces and brackets stretched across it, arrows as lines.
    fn group(&mut self, e: Env<'_>, chr: &str, top: bool, body: &[Node]) -> Box_ {
        // The band the character takes
        let base = self.row(e, body);
        let (em, t) = (e.em(), e.thickness());
        let (gap, height, w) = (0.1 * em, 0.3 * em, base.width);
        // Below the base, or above it mirrored so the brace opens towards the base
        let y0 = if top { -(base.ascent + gap) } else { base.descent + gap };
        let y1 = if top { y0 - height } else { y0 + height };
        let ym = (y0 + y1) / 2.0;
        let r = height.min(w / 4.0);
        let d = match chr {
            "⏟" | "⏞" => Some(format!(
                "M0 {a} Q0 {m} {r0} {m} L{l} {m} Q{h} {m} {h} {b} Q{h} {m} {rr} {m} L{e} {m} Q{w} {m} {w} {a}",
                a = n(y0),
                // Braces, brackets and parentheses as paths
                m = n(ym),
                b = n(y1),
                r0 = n(r),
                l = n(w / 2.0 - r),
                h = n(w / 2.0),
                rr = n(w / 2.0 + r),
                e = n(w - r),
                w = n(w)
            )),
            "⎵" | "⎴" => Some(format!("M0 {a} L0 {m} L{w} {m} L{w} {a}", a = n(y0), m = n(ym), w = n(w))),
            "⏝" | "⏜" => {
                // Arrows as lines with heads
                let control = y1 + (y1 - y0) * 0.5;
                Some(format!("M0 {a} Q{} {} {} {a}", n(w / 2.0), n(control), n(w), a = n(y0)))
            }
            "→" | "←" | "↔" | "⇒" | "⇐" | "⇔" => {
                // A line with heads at the pointing ends
                let head = 0.12 * em;
                let mut d = format!("M0 {m} L{} {m}", n(w), m = n(ym));
                if matches!(chr, "→" | "↔" | "⇒" | "⇔") {
                    let x = n(w - head * 1.5);
                    d += &format!(" M{x} {} L{} {} L{x} {}", n(ym - head), n(w), n(ym), n(ym + head));
                }
                if matches!(chr, "←" | "↔" | "⇐" | "⇔") {
                    let x = n(head * 1.5);
                    d += &format!(" M{x} {} L0 {} L{x} {}", n(ym - head), n(ym), n(ym + head));
                }
                Some(d)
            }
            _ => None,
        };
        if let Some(d) = d {
            let ascent = if top { base.ascent + gap + height + t } else { base.ascent };
            let descent = if top { base.descent } else { base.descent + gap + height + t };
            // A drawn path leaves the base where it is
            let mut items = base.items;
            items.push(e.stroke(d, t));
            return Box_ { width: w, ascent, descent, items, class: Class::Op, marks: Vec::new() };
        }
        // Any other character is text centred under or over the base
        let mark = glyph(e, chr, Class::Ord);
        let width = w.max(mark.width);
        let y = if top { -(base.ascent + gap + mark.descent) } else { base.descent + gap + mark.ascent };
        let mut items = moved(&base.items, (width - w) / 2.0, 0.0);
        items.extend(moved(&mark.items, (width - mark.width) / 2.0, y));
        let ascent = if top { -y + mark.ascent } else { base.ascent };
        let descent = if top { base.descent } else { y + mark.descent };
        Box_ { width, ascent, descent, items, class: Class::Op, marks: Vec::new() }
    }

    /// One structure node.
    fn node(&mut self, e: Env<'_>, node: &Node) -> Box_ {
        // Fractions, scripts and radicals
        let (em, axis) = (e.em(), e.axis());
        match node {
            // Runs are laid out by the row that holds them
            Node::Run { .. } => Box_::default(),
            Node::Frac { kind, num, den } => self.fraction(e, kind, num, den),
            Node::Script { kind, base, sub, sup } => self.scripts(e, *kind, base, sub, sup),
            Node::Rad { degree, hide, body } => self.radical(e, degree, *hide, body),
            Node::Nary { chr, under_over, sub_hide, sup_hide, sub, sup, body } => {
                // The operator with its limits
                let sub = (!sub_hide).then_some(sub.as_slice());
                let sup = (!sup_hide).then_some(sup.as_slice());
                self.nary(e, chr, *under_over, sub, sup, body)
            }
            Node::Delim { beg, end, sep, elems } => self.delimiters(e, beg, end, sep, elems),
            Node::Func { name, body } => {
                // The function name is upright, then a thin space and its argument
                let mut parts = Vec::new();
                for x in name {
                    match x {
                        Node::Run { text, style, normal } => {
                            run_boxes(e, text, style.as_deref(), *normal, style.is_none(), &mut parts);
                        }
                        other => parts.push(self.node(e, other)),
                    }
                }
                // A function name keeps upright letters
                let mut name = row_of(e, &parts);
                let arg = self.row(e, body);
                let gap = if arg.width == 0.0 { 0.0 } else { (3.0 / 18.0) * em };
                name.items.extend(moved(&arg.items, name.width + gap, 0.0));
                name.width += gap + arg.width;
                (name.ascent, name.descent) = (name.ascent.max(arg.ascent), name.descent.max(arg.descent));
                // Space only when there is an argument
                (name.class, name.marks) = (Class::Ord, Vec::new());
                name
            }
            Node::Lim { upper, body, limit } => {
                // The limit one level smaller, centred under or over the base
                let (base, lim) = (self.row(e, body), self.row(e.smaller(), limit));
                let width = base.width.max(lim.width);
                let gap = 0.1 * em;
                let y = if *upper { -(base.ascent + gap + lim.descent) } else { base.descent + gap + lim.ascent };
                // A lower or upper limit
                let mut items = moved(&base.items, (width - base.width) / 2.0, 0.0);
                items.extend(moved(&lim.items, (width - lim.width) / 2.0, y));
                let ascent = if *upper { -y + lim.ascent } else { base.ascent };
                let descent = if *upper { base.descent } else { y + lim.descent };
                Box_ { width, ascent, descent, items, class: Class::Op, marks: Vec::new() }
            }
            Node::Accent { chr, body } => self.accent(e, chr, body),
            // The limit is centred on the base
            Node::Bar { top, body } => {
                // A rule over or under the base with a gap
                let base = self.row(e, body);
                let (t, gap) = (e.thickness(), 0.15 * em);
                let y = if *top { -(base.ascent + gap + t) } else { base.descent + gap };
                let extra = gap + t + 0.05 * em;
                let ascent = base.ascent + if *top { extra } else { 0.0 };
                let descent = base.descent + if *top { 0.0 } else { extra };
                // Accents and bars
                let mut items = base.items;
                items.push(e.rule(0.0, y, base.width, t));
                Box_ { width: base.width, ascent, descent, items, ..Box_::default() }
            }
            Node::Boxed { border, hide, strike, body } => {
                let base = self.row(e, body);
                if !border {
                    return Box_ { class: Class::Ord, ..base };
                }
                // Padded, each unhidden side drawn, then the strike lines
                let pad = 0.1 * em;
                // A plain box only groups
                let (w, a, d) = (base.width + 2.0 * pad, base.ascent + pad, base.descent + pad);
                let mut items = moved(&base.items, pad, 0.0);
                let lines = [
                    (!hide[0], (0.0, -a, w, -a)),
                    (!hide[1], (0.0, d, w, d)),
                    (!hide[2], (0.0, -a, 0.0, d)),
                    (!hide[3], (w, -a, w, d)),
                    (strike[0], (0.0, -axis, w, -axis)),
                    (strike[1], (w / 2.0, -a, w / 2.0, d)),
                    (strike[2], (0.0, d, w, -a)),
                    (strike[3], (0.0, -a, w, d)),
                ];
                items.extend(lines.iter().filter(|(on, _)| *on).map(|&(_, l)| e.line(l.0, l.1, l.2, l.3)));
                Box_ { width: w, ascent: a, descent: d, items, ..Box_::default() }
            }
            Node::Group { chr, top, body } => self.group(e, chr, *top, body),
            // Matrix cells are centred in columns
            Node::EqArr { rows } => {
                // Rows aligned at their first &, centred on the math axis
                let rows: Vec<Vec<Box_>> = rows.iter().map(|r| vec![self.row(e, r)]).collect();
                stack(e, &rows, 0.1 * em, 1.1 * em, 0.0)
            }
            Node::Matrix { rows } => {
                let rows: Vec<Vec<Box_>> = rows.iter().map(|r| r.iter().map(|c| self.row(e, c)).collect()).collect();
                stack(e, &rows, 0.25 * em, 1.2 * em, 0.8 * em)
            }
            Node::Phantom { show, zero_w, zero_a, zero_d, body } => {
                // Keeps (or zeroes) the extents of its content and draws it only when shown
                let base = self.row(e, body);
                Box_ {
                    width: if *zero_w { 0.0 } else { base.width },
                    ascent: if *zero_a { 0.0 } else { base.ascent },
                    descent: if *zero_d { 0.0 } else { base.descent },
                    items: if *show { base.items } else { Vec::new() },
                    ..Box_::default()
                }
            }
        }
    }
}

/// Path of a stretched delimiter `w` wide from `top` to `bottom`; `None` for characters drawn as text.
fn delimiter_path(ch: &str, w: f64, top: f64, bottom: f64) -> Option<String> {
    // Parentheses, brackets and braces
    let (mid, h) = ((top + bottom) / 2.0, bottom - top);
    // Closing shapes mirror the opening ones
    let mirror = ")]}⟩〉⌋⌉".contains(ch);
    let x = |f: f64| n((if mirror { 1.0 - f } else { f }) * w);
    let (t, m, b) = (n(top), n(mid), n(bottom));
    Some(match ch {
        "(" | ")" => format!("M{a} {t} Q{} {m} {a} {b}", x(-0.3), a = x(0.8)),
        "[" | "]" => format!("M{a} {t} L{i} {t} L{i} {b} L{a} {b}", a = x(0.75), i = x(0.3)),
        "{" | "}" => {
            // Two quarter turns at each end and a cusp in the middle
            let r = (w * 0.35).min(h / 4.0);
            // Angle brackets, floors, ceilings and bars
            let (o, i, c) = (x(0.85), x(0.45), x(0.1));
            format!(
                "M{o} {t} Q{i} {t} {i} {} L{i} {} Q{i} {m} {c} {m} Q{i} {m} {i} {} L{i} {} Q{i} {b} {o} {b}",
                n(top + r),
                n(mid - r),
                n(mid + r),
                n(bottom - r)
            )
        }
        "⟨" | "⟩" | "〈" | "〉" => format!("M{a} {t} L{} {m} L{a} {b}", x(0.2), a = x(0.8)),
        "⌊" | "⌋" => format!("M{i} {t} L{i} {b} L{} {b}", x(0.8), i = x(0.3)),
        "⌈" | "⌉" => format!("M{} {t} L{i} {t} L{i} {b}", x(0.8), i = x(0.3)),
        "|" => format!("M{a} {t} L{a} {b}", a = n(w / 2.0)),
        "‖" => format!("M{a} {t} L{a} {b} M{c} {t} L{c} {b}", a = n(w * 0.35), c = n(w * 0.65)),
        _ => return None,
    })
}

/// Rows of cells stacked with a minimum gap and baseline skip, centred on the math axis. A single column aligns its
/// rows at their first mark (equation arrays); several columns centre each cell (matrices).
fn stack(e: Env<'_>, rows: &[Vec<Box_>], gap: f64, skip: f64, column_gap: f64) -> Box_ {
    // Column widths, or for one aligned column the widths about the mark
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    // Baselines follow the tallest and deepest of each row
    if columns == 0 {
        return Box_::default();
    }
    let most = |values: &mut dyn Iterator<Item = f64>| values.fold(0.0, f64::max);
    let first = |r: &'_ Vec<Box_>| r.first().cloned().unwrap_or_default();
    let left_of = |b: &Box_| b.marks.first().copied().unwrap_or(b.width / 2.0);
    let single = columns == 1 && rows.iter().any(|r| r.first().is_some_and(|b| !b.marks.is_empty()));
    let max_left = if single { most(&mut rows.iter().map(|r| left_of(&first(r)))) } else { 0.0 };
    let widths: Vec<f64> =
        (0..columns).map(|c| most(&mut rows.iter().map(|r| r.get(c).map_or(0.0, |b| b.width)))).collect();
    // Width of the whole block
    let width = if single {
        most(&mut rows.iter().map(|r| max_left - left_of(&first(r)) + first(r).width))
    } else {
        widths.iter().sum::<f64>() + column_gap * (columns - 1) as f64
    };
    // Each row at least `skip` below the previous one, and `gap` clear of it
    let mut items = Vec::new();
    let (mut y, mut previous) = (0.0, 0.0);
    let top = -rows.first().map_or(0.0, |r| most(&mut r.iter().map(|b| b.ascent)));
    for (i, r) in rows.iter().enumerate() {
        let ascent = most(&mut r.iter().map(|b| b.ascent));
        let descent = most(&mut r.iter().map(|b| b.descent));
        if i > 0 {
            // Cells placed row by row
            y += skip.max(previous + gap + ascent);
        }
        let mut x = 0.0;
        for (c, b) in r.iter().enumerate() {
            let column = widths.get(c).copied().unwrap_or(0.0);
            let at = if single {
                max_left - left_of(b)
            } else if columns == 1 {
                (width - b.width) / 2.0
            } else {
                x + (column - b.width) / 2.0
            };
            items.extend(moved(&b.items, at, y));
            x += column + column_gap;
        }
        previous = descent;
    }
    // The block's middle moves to the axis
    let bottom = y + previous;
    let shift = -e.axis() - (top + bottom) / 2.0;
    Box_ { width, ascent: -(top + shift), descent: bottom + shift, items: moved(&items, 0.0, shift), ..Box_::default() }
}

/// Lays an equation out in the paragraph's run style; `display` for equations on their own line.
pub(super) fn layout_equation(arg: &[Node], fonts: &FontDb, style: &RunStyle, display: bool) -> Box_ {
    let color = style.color.as_deref().unwrap_or("#000000");
    let e = Env { fonts, size: style.size, color, display, level: 0 };
    Layout { budget: MAX_NODES }.row(e, arg)
}
