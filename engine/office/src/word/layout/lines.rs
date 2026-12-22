//! Greedy line breaking with tab stops, hyphenation, text wrap and long-word splitting.

use std::rc::Rc;

use super::atoms::{Atom, TextAtom, first_style};
use super::{BreakAfter, Draw, LineDraw, ParaPos, Unit, Units, WordLayout};
use crate::word::model::{BreakKind, Inline, Leader, NoteKind, Para, TabAlign, TabStop};

/// Boxes text must avoid near a line that starts `y` below the paragraph's top and is about `h` tall, relative to the
/// paragraph's left edge and top: `[x, y, w, h]`.
pub(super) type Exclusion<'a> = dyn Fn(f64, f64) -> Vec<[f64; 4]> + 'a;

#[derive(Clone)]
pub(super) struct Placed {
    pub x: f64,
    pub atom: Atom,
    pub w: f64,
}

#[derive(Clone)]
pub(super) struct Line {
    pub placed: Vec<Placed>,
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
    pub gap: f64,
    pub ends_with_break: bool,
    pub has_image: bool,
    break_after: BreakAfter,
    /// Extra left and right indent and space above, from text wrapping around floating objects.
    pub in_left: f64,
    pub in_right: f64,
    pub drop: f64,
}

/// Longest prefix measured at once when a word wider than its line is split by characters.
const SPLIT_WINDOW: usize = 4096;

fn leader_text(leader: Leader) -> &'static str {
    // The character repeated across the gap
    match leader {
        // No leader, nothing drawn
        Leader::None => "",
        Leader::Dot => ".",
        Leader::Hyphen => "-",
        Leader::Underscore => "_",
        Leader::MiddleDot => "·",
    }
}

/// The state of the line being filled.
struct Breaker<'a, 'l> {
    lay: &'a WordLayout<'l>,
    para: &'a Para,
    width: f64,
    pitch: f64,
    exclude: Option<&'a Exclusion<'a>>,
    lines: Vec<Line>,
    current: Vec<Placed>,
    x: f64,
    limit: f64,
    /// Where the next line starts below the paragraph top, and its estimated height.
    y: f64,
    height: f64,
    in_left: f64,
    in_right: f64,
    drop: f64,
    /// An aligned tab waiting for the text after it: its index and stop.
    pending: Option<(usize, TabStop)>,
}

impl Breaker<'_, '_> {
    /// Indents for the boxes beside this line; with too little room left, the line moves below the box.
    fn begin(&mut self, first: bool) {
        let props = &self.para.props;
        (self.in_left, self.in_right, self.drop) = (0.0, 0.0, 0.0);
        // A few tries: each may push the line below one more box
        for _ in 0..6 {
            let Some(exclude) = self.exclude else { break };
            let (text_left, text_right) = (props.left, self.width - props.right);
            let (mut l, mut r, mut below) = (0.0f64, 0.0f64, 0.0f64);
            for [bx, by, bw, bh] in exclude(self.y + self.drop, self.height) {
                // A box left of the text centre pushes the left edge, otherwise the right one
                if bx + bw / 2.0 < (text_left + text_right) / 2.0 {
                    l = l.max(bx + bw - text_left);
                } else {
                    r = r.max(text_right - bx);
                }
                below = below.max(by + bh - (self.y + self.drop));
            }
            if text_right - text_left - l - r >= 48.0 || below <= 0.0 {
                (self.in_left, self.in_right) = (l.max(0.0), r.max(0.0));
                break;
            }
            self.drop += below;
        }
        // The first line also takes the first-line indent
        self.x = props.left + self.in_left + if first { props.first_line } else { 0.0 };
        self.limit = self.width - props.right - self.in_right;
    }

    fn put(&mut self, atom: Atom, w: f64) {
        self.current.push(Placed { x: self.x, atom, w });
        self.x += w;
    }

    /// Widens a pending tab so the text after it ends, centres or puts its decimal point on the stop.
    fn resolve_pending(&mut self) {
        let Some((index, stop)) = self.pending.take() else { return };
        // The segment is everything placed after the tab
        let after = self.current.get(index.saturating_add(1)..).unwrap_or_default();
        let total: f64 = after.iter().map(|p| p.w).sum();
        let mut before = total;
        // Decimal tabs put the first "." on the stop
        if stop.align == TabAlign::Decimal {
            before = 0.0;
            for p in after {
                if let Atom::Word(word) = &p.atom
                    && let Some((whole, _)) = word.text.split_once('.')
                {
                    before += self.lay.fonts.measure(whole, &word.font);
                    break;
                }
                before += p.w;
            }
        }
        // Where the segment has to start
        let want = if stop.align == TabAlign::Center { stop.pos - total / 2.0 } else { stop.pos - before };
        let Some(tab) = self.current.get_mut(index) else { return };
        let shift = (want - tab.x).max(0.0);
        tab.w = shift;
        // The tab atom carries the same width for drawing
        if let Atom::Tab { w, .. } = &mut tab.atom {
            *w = shift;
        }
        self.current.iter_mut().skip(index.saturating_add(1)).for_each(|p| p.x += shift);
        self.x += shift;
    }

    /// The first custom stop right of `pos`, the hanging indent, or the next default stop every 36 pt.
    fn stop_after(&self, pos: f64) -> TabStop {
        let props = &self.para.props;
        // Custom stops win
        if let Some(stop) = props.tabs.iter().find(|t| t.pos > pos + 0.5) {
            return *stop;
        }
        // Then the hanging indent, then the default grid
        let pos = if props.first_line < 0.0 && props.left > pos + 0.5 {
            props.left
        } else {
            ((pos / 36.0).floor() + 1.0) * 36.0
        };
        TabStop { pos, align: TabAlign::Left, leader: Leader::None }
    }

    fn finish(&mut self, ends_with_break: bool, break_after: BreakAfter, at_end: bool) {
        self.resolve_pending();
        // Trailing spaces do not count toward the width
        while matches!(self.current.last(), Some(Placed { atom: Atom::Space(_), .. })) {
            self.current.pop();
        }
        // A line broken right after a soft hyphen shows the hyphen
        if !at_end
            && !ends_with_break
            && let Some(tail) = self.current.last_mut()
            && let Atom::Word(word) = &mut tail.atom
            && word.soft_after
        {
            word.text.push('-');
            word.w = self.lay.width(&word.text, &word.font, &word.style);
            word.soft_after = false;
            tail.w = word.w;
        }
        // Metrics: the largest of the fonts on the line; pictures raise the ascent
        let (mut ascent, mut descent, mut gap, mut image, mut largest) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for placed in &self.current {
            let font = match &placed.atom {
                Atom::Object(o) => {
                    // Pictures stand on the baseline; equations also reach below it
                    image = image.max(o.h - o.descent);
                    descent = descent.max(o.descent);
                    continue;
                }
                Atom::Br(_) => continue,
                Atom::Tab { font, .. } => font,
                Atom::Word(t) | Atom::Space(t) => &t.font,
            };
            let v = self.lay.fonts.vertical(font);
            ascent = ascent.max(v.ascent);
            descent = descent.max(v.descent);
            gap = gap.max(v.line_gap);
            largest = largest.max(font.size);
        }
        // Empty lines take the metrics of the paragraph's first run
        if largest == 0.0 {
            let v = self.lay.fonts.vertical(&self.lay.font_of(&first_style(self.para)));
            (ascent, descent, gap) = (v.ascent, v.descent, v.line_gap);
        }
        // The finished line records its width and the space it took
        let end = self.current.last().map_or(self.para.props.left + self.in_left, |p| p.x + p.w);
        let line = Line {
            placed: std::mem::take(&mut self.current),
            width: end,
            ascent: ascent.max(image),
            descent,
            gap,
            ends_with_break,
            has_image: image > 0.0,
            break_after,
            in_left: self.in_left,
            in_right: self.in_right,
            drop: self.drop,
        };
        // The next line starts below this one
        self.height = self.lay.line_height(self.para, &line, self.pitch);
        self.y += self.drop + self.height;
        self.lines.push(line);
        self.begin(false);
    }
}

impl WordLayout<'_> {
    fn break_lines(
        &self,
        p: &Para,
        atoms: Vec<Atom>,
        width: f64,
        exclude: Option<&Exclusion>,
        pitch: f64,
    ) -> Vec<Line> {
        let props = &p.props;
        let top_border = props.borders.as_ref().and_then(|b| b.top.as_ref()).map_or(0.0, |b| b.width + 1.0);
        // The first line starts after spacing and the top border
        let mut b = Breaker {
            lay: self,
            para: p,
            width,
            pitch,
            exclude,
            lines: Vec::new(),
            current: Vec::new(),
            x: props.left + props.first_line,
            limit: width - props.right,
            y: props.before + top_border,
            height: self.font_of(&first_style(p)).size * 1.2,
            in_left: 0.0,
            in_right: 0.0,
            drop: 0.0,
            pending: None,
        };
        b.begin(true);
        // Width of the glued pieces after each atom (small capitals split a word into pieces)
        let mut ahead = vec![0.0f64; atoms.len()];
        let mut glued = 0.0;
        for (atom, slot) in atoms.iter().zip(&mut ahead).rev() {
            *slot = glued;
            glued = match atom {
                Atom::Word(w) if w.glue => w.w + glued,
                _ => 0.0,
            };
        }
        // Lines in a row that ended with a hyphen (Word's limit)
        let mut hyphens = 0u32;
        for (atom, glued) in atoms.into_iter().zip(ahead) {
            match atom {
                // Explicit breaks end the line; page and column breaks travel to the paginator
                Atom::Br(kind) => {
                    let after = match kind {
                        BreakKind::Line => BreakAfter::None,
                        BreakKind::Page => BreakAfter::Page,
                        BreakKind::Column => BreakAfter::Column,
                    };
                    b.finish(true, after, false);
                }
                // Left tabs widen now; other alignments wait for their text
                Atom::Tab { style, font, .. } => {
                    b.resolve_pending();
                    let stop = b.stop_after(b.x);
                    let w = if stop.align == TabAlign::Left { (stop.pos.min(b.limit) - b.x).max(0.0) } else { 0.0 };
                    if stop.align != TabAlign::Left {
                        b.pending = Some((b.current.len(), stop));
                    }
                    b.put(Atom::Tab { style, font, leader: leader_text(stop.leader), w }, w);
                }
                // Spaces at the start of a wrapped line are dropped
                Atom::Space(space) => {
                    if !b.current.is_empty() {
                        let w = space.w;
                        b.put(Atom::Space(space), w);
                    }
                }
                // A picture that does not fit goes to the next line
                Atom::Object(object) => {
                    if b.x + object.w + glued > b.limit + 0.01 && has_content(&b.current) {
                        b.finish(false, BreakAfter::None, false);
                        hyphens = 0;
                    }
                    let w = object.w;
                    b.put(Atom::Object(object), w);
                }
                // A glued piece always follows its word
                Atom::Word(word) if word.glue => {
                    let w = word.w;
                    b.put(Atom::Word(word), w);
                }
                // Wrap, hyphenating when allowed
                Atom::Word(mut word) => {
                    // Wrap when the word does not fit and the line has content; it may first be hyphenated
                    if b.x + word.w + glued > b.limit + 0.01 && has_content(&b.current) {
                        let split =
                            (glued == 0.0).then(|| self.hyphen_split(p, &word, b.limit - b.x, hyphens)).flatten();
                        if let Some((head, rest)) = split {
                            let w = head.w;
                            b.put(Atom::Word(head), w);
                            b.finish(false, BreakAfter::None, false);
                            hyphens = hyphens.saturating_add(1);
                            word = rest;
                        } else {
                            b.finish(false, BreakAfter::None, false);
                            hyphens = 0;
                        }
                    }
                    // Still wider than a whole line: cut it
                    if b.x + word.w > b.limit + 0.01 && b.limit - props.left > 8.0 {
                        self.split_by_characters(&mut b, word);
                        continue;
                    }
                    let w = word.w;
                    b.put(Atom::Word(word), w);
                }
            }
        }
        b.finish(false, BreakAfter::None, true);
        b.lines
    }

    /// A single word wider than the line is cut into the longest pieces that fit, at least one character each.
    fn split_by_characters(&self, b: &mut Breaker, word: TextAtom) {
        let mut rest = word.text.as_str();
        while !rest.is_empty() {
            // Prefix widths of a window, so a huge word costs the same per piece as a small one
            let window_end = rest.char_indices().nth(SPLIT_WINDOW).map_or(rest.len(), |(i, _)| i);
            let window = rest.get(..window_end).unwrap_or(rest);
            // One measurement gives every prefix width
            let edges = self.edges_of(window, &word.font, &word.style);
            let (mut units, mut cut) = (0usize, 0usize);
            for (i, c) in window.char_indices() {
                units = units.saturating_add(c.len_utf16());
                if cut > 0 && !(b.x + edges.get(units).copied().unwrap_or(f64::INFINITY) <= b.limit) {
                    break;
                }
                cut = i.saturating_add(c.len_utf8());
            }
            // Place the piece and carry the rest to the next line
            let Some((piece, after)) = rest.split_at_checked(cut) else { break };
            let w = self.width(piece, &word.font, &word.style);
            b.put(Atom::Word(TextAtom { text: piece.to_owned(), w, ..word.clone() }), w);
            rest = after;
            if !rest.is_empty() {
                b.finish(false, BreakAfter::None, false);
            }
        }
    }

    /// Splits a word at its last break point that still fits `room` with a hyphen: soft hyphens first, then automatic
    /// points when the document asks for them.
    fn hyphen_split(&self, p: &Para, word: &TextAtom, room: f64, run: u32) -> Option<(TextAtom, TextAtom)> {
        let automatic = self.hyph.as_ref().filter(|h| {
            let s = h.settings;
            // Where Word would hyphenate: on, the paragraph allows it, room beyond the zone, limit, capitals
            s.auto
                && !p.props.no_hyphens
                && room >= s.zone
                && (s.limit == 0 || run < s.limit)
                && (s.caps || word.text != word.text.to_uppercase())
        });
        // Soft hyphens win over automatic points
        let points = match automatic {
            _ if !word.soft.is_empty() => word.soft.clone(),
            Some(h) if word.field.is_none() => h.hyphenator.points(&word.text, word.style.lang.as_deref()),
            _ => Vec::new(),
        };
        // The longest head that fits with its hyphen
        for &at in points.iter().rev() {
            if at == 0 || at >= word.text.len() {
                continue;
            }
            let Some((head, rest)) = word.text.split_at_checked(at) else { continue };
            let head = format!("{head}-");
            let w = self.width(&head, &word.font, &word.style);
            if w > room + 0.01 {
                continue;
            }
            // The rest keeps the soft hyphens after the cut
            let soft = word.soft.iter().filter(|&&k| k > at).map(|k| k.saturating_sub(at)).collect();
            let rest_w = self.width(rest, &word.font, &word.style);
            let tail = TextAtom { text: rest.to_owned(), w: rest_w, soft, ..word.clone() };
            return Some((TextAtom { text: head, w, soft: Vec::new(), ..word.clone() }, tail));
        }
        None
    }

    /// Pictures use their natural height; exact, at-least and multiple spacing per paragraph.
    pub(super) fn line_height(&self, p: &Para, line: &Line, pitch: f64) -> f64 {
        let natural = line.ascent + line.descent + line.gap;
        if line.has_image {
            return line.ascent + line.descent;
        }
        // Exact spacing fixes the height
        if let Some(exact) = p.props.line_exact {
            return exact;
        }
        // Document grid: a line takes whole grid steps
        let snapped =
            if pitch > 0.0 && p.props.snap_to_grid { (natural / pitch - 0.01).ceil().max(1.0) * pitch } else { 0.0 };
        let base = if snapped == 0.0 { natural } else { snapped };
        p.props.line_at_least.map_or(base * p.props.line_mul, |least| base.max(least))
    }

    /// A paragraph as one unit per line.
    pub(super) fn para_units<'m>(&self, p: &'m Para, width: f64, exclude: Option<&Exclusion>, pitch: f64) -> Units<'m> {
        let props = &p.props;
        let id = self.paragraphs.get().saturating_add(1);
        self.paragraphs.set(id);
        // Measure the pieces, then break them into lines
        let (atoms, floats) = self.to_atoms(p, (width - props.left - props.right).max(24.0));
        let lines = self.break_lines(p, atoms, width, exclude, pitch);
        // Heading text for the outline, white space collapsed
        let heading = props.heading.filter(|&level| level > 0).and_then(|level| {
            let text: String = p
                .inlines
                .iter()
                .map(|i| match i {
                    Inline::Text { text, .. } => text.as_str(),
                    Inline::Tab { .. } => " ",
                    _ => "",
                })
                .collect();
            let words: Vec<&str> = text.split(vd_doc_rules::find::is_js_space).filter(|w| !w.is_empty()).collect();
            (!words.is_empty()).then(|| (words.join(" "), level))
        });
        // Floats and the heading go on the first line's unit
        let count = lines.len();
        let mut floats = Some(floats);
        let mut heading = heading;
        let unit = |(index, line): (usize, Line)| {
            // Paragraph spacing and borders only on the first and last line
            let (first, last) = (index == 0, index.saturating_add(1) == count);
            // Borders add their width and 1 pt of padding
            let line_height = self.line_height(p, &line, pitch);
            let borders = props.borders.as_ref();
            let pad = |b: Option<&crate::word::model::BorderLine>| b.map_or(0.0, |b| b.width + 1.0);
            let border_top = if first { pad(borders.and_then(|b| b.top.as_ref())) } else { 0.0 };
            let border_bottom = if last { pad(borders.and_then(|b| b.bottom.as_ref())) } else { 0.0 };
            let (before, after) = (if first { props.before } else { 0.0 }, if last { props.after } else { 0.0 });
            // Footnote numbers on the line: superscript digits matching a note reference of this paragraph
            let footnotes = line.placed.iter().filter_map(|placed| match &placed.atom {
                Atom::Word(w) if w.style.vert == Some(crate::word::model::VertAlign::Sup) => note_of(p, &w.text),
                _ => None,
            });
            let extra = (line_height - (line.ascent + line.descent + line.gap)) / 2.0;
            // Where line numbers sit, computed as the text is drawn
            let baseline = before + border_top + line.drop + extra.max(0.0) + line.gap / 2.0 + line.ascent;
            // Drawing is deferred: the paginator decides where the line goes
            Rc::new(Unit {
                h: before + border_top + line.drop + line_height + border_bottom + after,
                keep_next: props.keep_next || (props.keep_lines && !last),
                break_before: first && props.page_break_before,
                break_after: line.break_after,
                heading: if first { heading.take() } else { None },
                footnotes: footnotes.collect(),
                para: Some(ParaPos {
                    id,
                    line: index,
                    lines: count,
                    widow: props.widow_control,
                    keep_lines: props.keep_lines,
                }),
                table: None,
                floats: if first { floats.take().unwrap_or_default() } else { Vec::new() },
                line_number: Some((baseline, props.suppress_line_numbers)),
                draw: Draw::Line(Box::new(LineDraw {
                    para: p,
                    line,
                    width,
                    line_height,
                    first,
                    last,
                    before,
                    after,
                    border_top,
                    border_bottom,
                    pitch,
                    can_relayout: first && exclude.is_none(),
                })),
            })
        };
        lines.into_iter().enumerate().map(unit).collect()
    }
}

/// Whether the line holds anything but spaces.
fn has_content(placed: &[Placed]) -> bool {
    placed.iter().any(|p| !matches!(p.atom, Atom::Space(_)))
}

/// The footnote number `text` refers to, when it is one of the paragraph's footnote references.
fn note_of(p: &Para, text: &str) -> Option<u32> {
    // A superscript number is a footnote only when the paragraph references it
    p.inlines.iter().find_map(|i| match i {
        Inline::NoteRef { num, kind: NoteKind::Foot, .. } if num.to_string() == text => Some(*num),
        _ => None,
    })
}
