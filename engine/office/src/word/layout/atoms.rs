//! Inlines to atoms: words and spaces measured, fields resolved per view, review markup applied.

use std::sync::Arc;

use vd_doc_rules::find::is_js_space;
use vd_engine_base::scene::{Crop, FontSpec, ItemKind, Paint, RectItem, SceneItem};

use super::WordLayout;
use super::boxes::{scaled, shifted};
use crate::word::model::{
    AlignH, BreakKind, Inline, LabelSuffix, LiveField, Para, Revision, RunStyle, VectorDraw, VectorResult,
};

/// Colours of review markup (Word's first-author defaults).
pub(super) const INS_COLOR: &str = "#b5082e";
const DEL_COLOR: &str = "#b5082e";
const COMMENT_FILL: &str = "#fff2a8";

/// A word or a run of spaces.
#[derive(Clone)]
pub(super) struct TextAtom {
    pub text: String,
    pub w: f64,
    pub style: Arc<RunStyle>,
    pub font: FontSpec,
    pub link: Option<Arc<str>>,
    pub field: Option<LiveField>,
    /// Stays on the line of the atom before it.
    pub glue: bool,
    /// Byte offsets of soft hyphens.
    pub soft: Vec<usize>,
    /// A soft hyphen follows the word.
    pub soft_after: bool,
}

/// A picture or a drawing that flows with the text.
#[derive(Clone, Default)]
pub(super) struct ObjectAtom {
    pub w: f64,
    pub h: f64,
    pub mime: String,
    pub bytes: Option<Arc<[u8]>>,
    pub link: Option<Arc<str>>,
    pub crop: Option<Crop>,
    pub draw: Option<VectorDraw>,
    /// The part below the baseline (equations).
    pub descent: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

#[derive(Clone)]
pub(super) enum Atom {
    Word(TextAtom),
    Space(TextAtom),
    Tab { style: Arc<RunStyle>, font: FontSpec, leader: &'static str, w: f64 },
    Br(BreakKind),
    Object(Box<ObjectAtom>),
}

impl Atom {
    pub(super) fn text(&self) -> Option<&TextAtom> {
        // Only words and spaces carry text
        match self {
            Self::Word(t) | Self::Space(t) => Some(t),
            _ => None,
        }
    }
}

/// Splits text into words and runs of white space, as `split(/(\s+)/)` does.
fn parts(text: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        // The first character says which kind of part this is
        let space = is_js_space(rest.chars().next()?);
        let end = rest.find(|c| is_js_space(c) != space).unwrap_or(rest.len());
        // Cut where the kind changes
        let (part, after) = rest.split_at_checked(end)?;
        rest = after;
        Some((space, part))
    })
}

/// Pieces of a small-capitals word: runs of lower-case letters and runs of everything else.
fn case_pieces(word: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut rest = word;
    std::iter::from_fn(move || {
        // The first letter's case names the piece
        let lower = rest.chars().next()?.is_lowercase();
        let end = rest.find(|c: char| c.is_lowercase() != lower).unwrap_or(rest.len());
        // Cut where the case changes
        let (piece, after) = rest.split_at_checked(end)?;
        rest = after;
        Some((lower, piece))
    })
}

impl WordLayout<'_> {
    /// Review markup: deleted text is hidden without markup, marked with it. `None` hides the run.
    fn review_style(&self, style: &Arc<RunStyle>) -> Option<Arc<RunStyle>> {
        let markup = self.view.markup;
        // Without markup a deletion disappears
        if style.revision == Some(Revision::Del) && !markup {
            return None;
        }
        let highlight = style.comment.is_some() && style.highlight.is_none();
        // Unchanged runs keep their style object, so they still merge
        if !markup || (style.revision.is_none() && !highlight) {
            return Some(style.clone());
        }
        let mut out = (**style).clone();
        // Insertions underlined, deletions struck through, both in the reviewer colour
        match style.revision {
            Some(Revision::Ins) => (out.color, out.underline) = (Some(INS_COLOR.to_owned()), true),
            Some(Revision::Del) => (out.color, out.strike) = (Some(DEL_COLOR.to_owned()), true),
            None => {}
        }
        if highlight {
            out.highlight = Some(COMMENT_FILL.to_owned());
        }
        Some(Arc::new(out))
    }

    /// The atoms of a run of text.
    fn words(
        &self,
        atoms: &mut Vec<Atom>,
        text: &str,
        style: &Arc<RunStyle>,
        link: Option<&Arc<str>>,
        field: Option<LiveField>,
    ) {
        let Some(style) = self.review_style(style) else { return };
        if style.size <= 0.0 {
            return;
        }
        let font = self.font_of(&style);
        let text = if style.caps { text.to_uppercase() } else { text.to_owned() };
        // Small capitals: lower-case letters become capitals at 80 %, in one style shared by the run so they merge
        let small = (style.small_caps && !style.caps).then(|| {
            let small = RunStyle { size: style.size * 0.8, small_caps: false, caps: true, ..(*style).clone() };
            let font = self.font_of(&small);
            (Arc::new(small), font)
        });
        // One measured atom in the run's style
        let atom = |text: String, style: &Arc<RunStyle>, font: &FontSpec| TextAtom {
            w: self.width(&text, font, style),
            text,
            style: style.clone(),
            font: font.clone(),
            link: link.cloned(),
            field,
            glue: false,
            soft: Vec::new(),
            soft_after: false,
        };
        for (space, part) in parts(&text) {
            if space {
                // Capped so hostile input cannot create huge atoms
                let spaces = " ".repeat(part.encode_utf16().count().min(8));
                atoms.push(Atom::Space(TextAtom { field: None, ..atom(spaces, &style, &font) }));
                continue;
            }
            if let Some((small_style, small_font)) = &small {
                // Pieces are glued so the line never breaks inside the word
                for (i, (lower, piece)) in case_pieces(part).enumerate() {
                    let (ps, pf) = if lower { (small_style, small_font) } else { (&style, &font) };
                    atoms.push(Atom::Word(TextAtom { glue: i > 0, ..atom(piece.to_uppercase(), ps, pf) }));
                }
                continue;
            }
            // Soft hyphens are break points only: removed from the text, their places kept
            let mut word = String::with_capacity(part.len());
            let mut soft = Vec::new();
            for c in part.chars() {
                if c == '\u{ad}' { soft.push(word.len()) } else { word.push(c) }
            }
            if word.is_empty() {
                // A run that is only a soft hyphen marks a break point after the word before it
                if let Some(Atom::Word(last)) = atoms.last_mut() {
                    last.soft_after = true;
                }
                continue;
            }
            atoms.push(Atom::Word(TextAtom { soft, ..atom(word, &style, &font) }));
        }
    }

    fn tab(&self, style: Arc<RunStyle>) -> Atom {
        Atom::Tab { font: self.font_of(&style), style, leader: "", w: 0.0 }
    }

    /// The atoms of a paragraph, and its floating objects, which do not flow with the text.
    pub(super) fn to_atoms(&self, p: &Para, max_width: f64) -> (Vec<Atom>, Vec<Inline>) {
        let (mut atoms, mut floats) = (Vec::new(), Vec::new());
        // The list label, then what separates it from the text
        if let Some(label) = p.props.label.as_deref().filter(|l| !l.is_empty()) {
            let style = p.props.label_style.clone().unwrap_or_else(|| {
                // It looks like the first run, without its lines
                let first = first_style(p);
                Arc::new(RunStyle { underline: false, strike: false, ..(*first).clone() })
            });
            self.words(&mut atoms, label, &style, None, None);
            match p.props.label_suffix {
                Some(LabelSuffix::Space) => self.words(&mut atoms, " ", &style, None, None),
                Some(LabelSuffix::Nothing) => {}
                _ => atoms.push(self.tab(style)),
            }
        }
        // Depth of a field whose result is being skipped (field-code view)
        let mut skipped = 0u32;
        // Inlines in order; fields, notes and objects each become atoms
        for inline in &p.inlines {
            if skipped > 0 {
                match inline {
                    Inline::FieldBegin { .. } => skipped = skipped.saturating_add(1),
                    Inline::FieldEnd => skipped = skipped.saturating_sub(1),
                    _ => {}
                }
                continue;
            }
            match inline {
                Inline::Text { text, style, link } => self.words(&mut atoms, text, style, link.as_ref(), None),
                Inline::Tab { style } => {
                    if let Some(style) = self.review_style(style) {
                        atoms.push(self.tab(style));
                    }
                }
                Inline::Br { kind, .. } => atoms.push(Atom::Br(*kind)),
                Inline::NoteRef { num, style, .. } => {
                    self.words(&mut atoms, &num.to_string(), style, None, None);
                }
                // Field codes replace the field's result
                Inline::FieldBegin { instr, live, style } => {
                    if self.view.field_codes {
                        self.words(&mut atoms, &format!("{{ {instr} }}"), style, None, None);
                        skipped = 1;
                    } else if live.is_some() {
                        // Measured as two digits; the value is filled in when drawn
                        self.words(&mut atoms, "00", style, None, *live);
                    }
                }
                Inline::FieldEnd => {}
                Inline::Rule { pct, h, color, align } => atoms.push(rule(*pct, *h, color, *align, max_width)),
                // Floating objects are placed by the paginator
                Inline::Image(image) if image.float.is_some() => floats.push(inline.clone()),
                Inline::Image(image) => {
                    // Wider than the text area: scaled down in proportion
                    let s = (max_width / image.w).min(1.0);
                    atoms.push(Atom::Object(Box::new(ObjectAtom {
                        w: image.w * s,
                        h: image.h * s,
                        mime: image.mime.clone(),
                        bytes: Some(image.bytes.clone()),
                        link: image.link.clone(),
                        crop: image.crop,
                        flip_h: image.flip_h,
                        flip_v: image.flip_v,
                        ..ObjectAtom::default()
                    })));
                }
                Inline::Vector(vector) => {
                    // Objects sized by font metrics are measured now
                    let fitted = vector.fit.as_ref().map(|fit| fit(self.fonts));
                    if let Some(mut float) = vector.float {
                        let mut placed = vector.clone();
                        if let Some(f) = fitted {
                            float.x += f.dx;
                            (placed.w, placed.h, placed.float) = (f.w, f.h, Some(float));
                        }
                        floats.push(Inline::Vector(placed));
                        continue;
                    }
                    // Wider than the text, the drawing shrinks in proportion
                    let (w0, h0) = fitted.map_or((vector.w, vector.h), |f| (f.w, f.h));
                    let s = (max_width / w0).min(1.0);
                    let (w, descent) = (w0 * s, fitted.map_or(0.0, |f| f.descent) * s);
                    let mut draw = if s < 1.0 { scaled(vector.draw.clone(), s) } else { vector.draw.clone() };
                    // Display equations take the whole line, the drawing shifted to their alignment
                    let dx = match vector.display {
                        Some(AlignH::Center) if w < max_width => (max_width - w) / 2.0,
                        Some(AlignH::Right) if w < max_width => max_width - w,
                        _ => 0.0,
                    };
                    if dx != 0.0 {
                        draw = shifted(draw, dx);
                    }
                    atoms.push(Atom::Object(Box::new(ObjectAtom {
                        w: if vector.display.is_some() { w.max(max_width) } else { w },
                        h: h0 * s,
                        draw: Some(draw),
                        descent,
                        link: vector.link.clone(),
                        ..ObjectAtom::default()
                    })));
                }
            }
        }
        (self.join_words(atoms), floats)
    }

    /// Words that continue the previous word with no space never break there: pieces with the same look become one
    /// word (so hyphenation sees all of it), others are glued. A soft hyphen between them keeps the break.
    fn join_words(&self, atoms: Vec<Atom>) -> Vec<Atom> {
        let mut out: Vec<Atom> = Vec::with_capacity(atoms.len());
        // A merged word is measured once, when nothing more can join it: measuring after every piece would cost the
        // square of the word's length
        let mut grown: Option<usize> = None;
        let measure = |out: &mut Vec<Atom>, grown: &mut Option<usize>| {
            if let Some(Atom::Word(word)) = grown.take().and_then(|at| out.get_mut(at)) {
                word.w = self.width(&word.text, &word.font, &word.style);
            }
        };
        // Each word looks back at the one before it
        for atom in atoms {
            let Atom::Word(mut word) = atom else {
                out.push(atom);
                continue;
            };
            let end = out.len().checked_sub(1);
            let Some(Atom::Word(previous)) = out.last_mut() else {
                out.push(Atom::Word(word));
                continue;
            };
            if word.glue || previous.soft_after || word.field.is_some() || previous.field.is_some() {
                out.push(Atom::Word(word));
                continue;
            }
            // The same look: same object or equal values
            let same = Arc::ptr_eq(&word.style, &previous.style) || word.style == previous.style;
            if same && word.link == previous.link && !previous.glue {
                // Soft hyphen places of the second piece move by the length of the first
                let shift = previous.text.len();
                previous.soft.extend(word.soft.iter().map(|k| k.saturating_add(shift)));
                previous.text.push_str(&word.text);
                previous.soft_after = word.soft_after;
                if grown != end {
                    measure(&mut out, &mut grown);
                    grown = end;
                }
            } else {
                // A format change inside a word: the pieces stay together
                word.glue = true;
                out.push(Atom::Word(word));
            }
        }
        measure(&mut out, &mut grown);
        out
    }
}

/// The style of the paragraph's first run of text, or the default.
pub(super) fn first_style(p: &Para) -> Arc<RunStyle> {
    // An empty paragraph still has a font to size its line
    let found = p.inlines.iter().find_map(|i| match i {
        Inline::Text { style, .. } => Some(style.clone()),
        _ => None,
    });
    found.unwrap_or_default()
}

/// A horizontal rule as an object of the whole line that draws one filled bar.
fn rule(pct: f64, h: f64, color: &str, align: AlignH, max_width: f64) -> Atom {
    let w = (max_width * pct).max(1.0);
    // The rule sits in the line by its alignment
    let x = match align {
        AlignH::Left => 0.0,
        AlignH::Right => max_width - w,
        AlignH::Center => (max_width - w) / 2.0,
    };
    let bar = RectItem { x, y: 0.0, w, h, fill: Some(Paint::Color(color.to_owned())), ..RectItem::default() };
    let item = SceneItem::from(ItemKind::Rect(bar));
    // It flows as an object as wide as the line
    let draw: VectorDraw = Arc::new(move |_, _| VectorResult { items: vec![item.clone()], ..VectorResult::default() });
    Atom::Object(Box::new(ObjectAtom { w: max_width, h, draw: Some(draw), ..ObjectAtom::default() }))
}
