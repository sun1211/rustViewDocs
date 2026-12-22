//! Draws one line: shading and borders, text runs merged by style, pictures, leaders, links and the text layer.

use std::sync::Arc;

use vd_contracts::{LinkRegion, LinkTarget, RectPt, TextRun};
use vd_engine_base::fonts::bidi::{Class, bidi_class, bidi_levels, needs_bidi, reverse_run, visual_order};
use vd_engine_base::js;
use vd_engine_base::scene::{ImageItem, ItemKind, LineItem, Paint, RectItem, SceneItem, TextItem};

use super::atoms::{Atom, TextAtom};
use super::boxes::moved;
use super::lines::Placed;
use super::{LineDraw, Sink, WordLayout, baseline_shift};
use crate::word::model::{Align, BorderLine, BorderStyle, DrawAt, VectorResult};

const LINK_COLOR: &str = "#0563c1";
const BLACK: &str = "#000000";

pub(super) fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> SceneItem {
    let fill = Some(Paint::Color(fill.to_owned()));
    ItemKind::Rect(RectItem { x, y, w, h, fill, ..RectItem::default() }).into()
}

pub(super) fn rule_item(from: (f64, f64), to: (f64, f64), color: &str, width: f64, dash: bool) -> SceneItem {
    let ((x1, y1), (x2, y2)) = (from, to);
    ItemKind::Line(LineItem { x1, y1, x2, y2, color: color.to_owned(), width, dash }).into()
}

pub(super) fn text_item(
    x: f64,
    y: f64,
    text: String,
    font: &vd_engine_base::scene::FontSpec,
    color: String,
    width: f64,
    // Plain text: the decorations are switched on by the caller
) -> TextItem {
    TextItem {
        // Position, text and width are what every caller has
        x,
        y,
        text,
        font: font.clone(),
        color,
        width,
        // Decorations are the run's, set by the caller
        underline: false,
        // No stretch, tracking or turn unless the run asks
        strike: false,
        anchor: None,
        stretch: None,
        tracking: None,
        underline_style: None,
        underline_color: None,
        rotate: None,
        origin: None,
    }
}

/// The primitives of one border line: double lines as two thin rules, dashed and dotted ones dashed.
pub(super) fn border_items(b: &BorderLine, x1: f64, y1: f64, x2: f64, y2: f64) -> Vec<SceneItem> {
    if b.style != Some(BorderStyle::Double) {
        return vec![rule_item((x1, y1), (x2, y2), &b.color, b.width, b.style.is_some())];
    }
    // Two rules a line width apart, offset across the line's direction
    // The offset is across the line, whichever way it runs
    let (vertical, d, w) = (x1 == x2, b.width.max(0.75), (b.width / 2.0).max(0.25));
    let one = |o: f64| {
        let (dx, dy) = if vertical { (o, 0.0) } else { (0.0, o) };
        rule_item((x1 + dx, y1 + dy), (x2 + dx, y2 + dy), &b.color, w, false)
    };
    vec![one(-d), one(d)]
}

/// Puts a drawing's primitives, text runs and links on the page at (x, y).
pub(super) fn emit(
    items: &mut Vec<SceneItem>,
    runs: &mut Vec<TextRun>,
    links: &mut Vec<LinkRegion>,
    r: VectorResult,
    x: f64,
    y: f64,
) {
    // The drawing was made at the origin
    let at = moved(r, x, y);
    items.extend(at.items);
    runs.extend(at.runs);
    links.extend(at.links);
}

/// A link string as its target: "#bookmark" is internal, everything else a URL.
fn link_target(link: &str) -> LinkTarget {
    // The application applies the link policy later
    match link.strip_prefix('#') {
        Some(name) => LinkTarget::Bookmark { name: name.to_owned() },
        None => LinkTarget::Url { url: link.to_owned() },
    }
}

impl WordLayout<'_> {
    pub(super) fn draw_at(&self, sink: &Sink) -> DrawAt {
        // Drawings learn which page they are on
        DrawAt {
            // Page number and count as known at this point
            page: sink.page,
            pages: sink.pages,
            view: self.view,
            page_text: sink.page_text.clone(),
            hyph: self.hyph.clone(),
        }
    }

    pub(super) fn draw_line(&self, sink: &mut Sink, d: &LineDraw, x0: f64, y: f64) {
        let (p, line, width, height) = (d.para, &d.line, d.width, d.line_height);
        let props = &p.props;
        let top = y + d.before + d.border_top + line.drop;
        let box_top = y + line.drop + d.before;
        let box_height = d.border_top + height + d.border_bottom;
        // Bookmarks on the first line record their page when it is drawn
        if d.first {
            sink.marks.extend(p.bookmarks.iter().cloned());
        }
        let avail = width - props.left - props.right;
        // Shading and borders span the paragraph's text area
        if let Some(shade) = props.shade.as_deref().filter(|s| !s.is_empty()) {
            sink.items.push(rect(x0 + props.left, box_top, avail, box_height, shade));
        }
        if let Some(borders) = &props.borders {
            let mut draw = |b: &Option<BorderLine>, x1: f64, y1: f64, x2: f64, y2: f64| {
                if let Some(b) = b {
                    sink.items.extend(border_items(b, x1, y1, x2, y2));
                }
            };
            let (left, right) = (x0 + props.left, x0 + width - props.right);
            if d.first {
                draw(&borders.top, left, box_top, right, box_top);
            }
            if d.last {
                draw(&borders.bottom, left, box_top + box_height, right, box_top + box_height);
            }
            // Inside a bordered group the side lines also cross the spacing between paragraphs
            let group = props.border_group;
            let side_top = if d.first && group.is_some_and(|g| !g.first) { y + line.drop } else { box_top };
            let extend = d.last && group.is_some_and(|g| !g.last);
            let side_bottom = box_top + box_height + if extend { d.after } else { 0.0 };
            draw(&borders.left, left - 2.0, side_top, left - 2.0, side_bottom);
            draw(&borders.right, right + 2.0, side_top, right + 2.0, side_bottom);
        }
        // Alignment; right-to-left paragraphs start at the right, so left and right swap
        let align = match props.align {
            Align::Left if props.bidi => Align::Right,
            Align::Right if props.bidi => Align::Left,
            Align::Justify if props.bidi && (d.last || line.ends_with_break) => Align::Right,
            other => other,
        };
        let room = avail - line.in_left - line.in_right;
        // Free room decides the shift or the extra space
        let used = line.width - props.left - line.in_left;
        let (mut shift, mut extra) = (0.0, 0.0);
        if align == Align::Center {
            shift = (room - used) / 2.0;
        } else if align == Align::Right {
            shift = room - used;
        } else if props.align == Align::Justify && !d.last && !line.ends_with_break {
            let inner = line.placed.len().saturating_sub(1);
            let spaces = line
                .placed
                .iter()
                .enumerate()
                .filter(|(i, p)| matches!(p.atom, Atom::Space(_)) && *i > 0 && *i < inner);
            let (spaces, free) = (spaces.count(), width - props.right - line.in_right - line.width);
            if spaces > 0 && free > 0.0 {
                extra = free / spaces as f64;
            }
        }
        // The x of each atom: the shift plus one share of the extra space per gap before it
        let mut seen = 0u32;
        let mut xs = Vec::with_capacity(line.placed.len());
        for (i, placed) in line.placed.iter().enumerate() {
            xs.push(placed.x + shift + extra * f64::from(seen));
            if matches!(placed.atom, Atom::Space(_)) && i > 0 {
                seen = seen.saturating_add(1);
            }
        }
        // Right-to-left text is put in visual order
        let reorder = props.bidi || line.placed.iter().any(|p| p.atom.text().is_some_and(|t| needs_bidi(&t.text)));
        let visual;
        let placed: &[Placed] = if reorder {
            visual = self.visual_line(&line.placed, &xs, u8::from(props.bidi));
            xs = visual.iter().map(|p| p.x).collect();
            &visual
        } else {
            &line.placed
        };
        // Baseline: line top, half the extra leading, then the ascent
        let extra_leading = (height - (line.ascent + line.descent + line.gap)) / 2.0;
        let baseline = top + extra_leading.max(0.0) + line.gap / 2.0 + line.ascent;
        // Then the atoms are drawn along the baseline
        self.draw_atoms(sink, x0, placed, &xs, (top, height, baseline));
    }

    /// Walks the placed atoms: pictures, breaks and tabs one by one, text atoms merged into runs.
    fn draw_atoms(&self, sink: &mut Sink, x0: f64, placed: &[Placed], xs: &[f64], at: (f64, f64, f64)) {
        let (top, height, baseline) = at;
        let (mut run, mut edges) = (String::new(), Vec::<f64>::new());
        let mut i = 0;
        // One object, tab or run of text per turn
        while let (Some(first), Some(&x)) = (placed.get(i), xs.get(i)) {
            let px = x0 + x;
            let text = match &first.atom {
                Atom::Object(o) => {
                    // A drawing emits its primitives, a picture one image item
                    if let Some(draw) = &o.draw {
                        let result = draw(self.fonts, Some(&self.draw_at(sink)));
                        emit(&mut sink.items, &mut sink.runs, &mut sink.links, result, px, baseline - o.h + o.descent);
                    } else if let Some(bytes) = &o.bytes {
                        sink.items.push(
                            ItemKind::Image(ImageItem {
                                x: px,
                                y: baseline - o.h,
                                w: o.w,
                                h: o.h,
                                mime: o.mime.clone(),
                                bytes: bytes.clone(),
                                crop: o.crop,
                                flip_h: o.flip_h,
                                flip_v: o.flip_v,
                                alpha: None,
                                pixels: None,
                            })
                            .into(),
                        );
                    }
                    if let Some(link) = &o.link {
                        let rect = RectPt { x: px, y: top, w: o.w, h: height };
                        sink.links.push(LinkRegion { rect, target: link_target(link) });
                    }
                    i = i.saturating_add(1);
                    continue;
                }
                // Breaks took effect when the lines were made
                Atom::Br(_) => {
                    i = i.saturating_add(1);
                    continue;
                }
                Atom::Tab { style, font, leader, .. } => {
                    // Leaders fill the gap with repeated characters
                    // Only a tab with a leader and room draws anything
                    if !leader.is_empty() && first.w > 0.0 {
                        let one = self.fonts.measure(leader, font);
                        let one = if one == 0.0 || one.is_nan() { 1.0 } else { one };
                        let n = (first.w / one).floor();
                        // Never more than a page could show
                        if n > 0.0 {
                            let n = n.min(10_000.0);
                            let color = style.color.clone().unwrap_or_else(|| BLACK.to_owned());
                            let dots = leader.repeat(n as usize);
                            let item = text_item(px + first.w - n * one, baseline, dots, font, color, n * one);
                            sink.items.push(ItemKind::Text(item).into());
                        }
                    }
                    // The text layer records a tab as one character spanning the gap
                    if edges.is_empty() {
                        edges.push(px);
                    }
                    run.push('\t');
                    edges.push(px + first.w);
                    i = i.saturating_add(1);
                    continue;
                }
                Atom::Word(t) | Atom::Space(t) => t,
            };
            // Neighbours with the same style and link merge while they are contiguous
            // Collect the run that starts here
            let (mut joined, mut w, mut j) = (String::new(), 0.0, i);
            let mut end = 0.0;
            while let (Some(next), Some(&next_x)) = (placed.get(j), xs.get(j)) {
                let Some(t) = next.atom.text() else { break };
                if !Arc::ptr_eq(&t.style, &text.style) || t.link != text.link {
                    break;
                }
                if j > i && (next_x - end).abs() > 0.01 {
                    break;
                }
                if j > i && (t.field.is_some() || text.field.is_some()) {
                    break;
                }
                joined.push_str(&t.text);
                w += next.w;
                end = next_x + next.w;
                j = j.saturating_add(1);
            }
            // Draw it and add it to the line's text layer
            self.draw_run(sink, text, joined, (px, w, top, height, baseline), &mut run, &mut edges);
            i = j.max(i.saturating_add(1));
        }
        // The text layer is kept only when every unit has an edge
        let units = js::utf16_len(&run);
        let visible = !run.chars().all(vd_doc_rules::find::is_js_space);
        if let (true, Some(&from), Some(&to)) =
            (visible && edges.len() == units.saturating_add(1), edges.first(), edges.last())
        {
            let rect = RectPt { x: from, y: top, w: to - from, h: height };
            sink.runs.push(TextRun { rect, text: run, edges_pt: edges, turn: None });
        }
    }

    /// One merged run of text: its highlight, glyphs, link, comment mark and character edges.
    fn draw_run(
        &self,
        sink: &mut Sink,
        atom: &TextAtom,
        mut text: String,
        at: (f64, f64, f64, f64, f64),
        run: &mut String,
        edges: &mut Vec<f64>,
    ) {
        let (px, mut w, top, height, baseline) = at;
        let st = &atom.style;
        // Live fields show the page number or count known now
        if let Some(field) = atom.field {
            text = match field {
                crate::word::model::LiveField::Page => {
                    sink.page_text.clone().unwrap_or_else(|| sink.page.saturating_add(1).to_string())
                }
                crate::word::model::LiveField::Pages => sink.pages.to_string(),
            };
            w = self.width(&text, &atom.font, st);
        }
        // A link colours text that has no colour of its own
        let linked = atom.link.as_ref().filter(|l| !l.is_empty());
        let color = st.color.clone().unwrap_or_else(|| if linked.is_some() { LINK_COLOR } else { BLACK }.to_owned());
        if let Some(highlight) = st.highlight.as_deref().filter(|h| !h.is_empty()) {
            sink.items.push(rect(px, top, w, height, highlight));
        }
        // Glyphs, with their decorations
        let shift = baseline_shift(st, self.font_scale);
        let mut item = text_item(px, baseline + shift, text.clone(), &atom.font, color, w);
        item.underline = st.underline || (linked.is_some() && st.color.is_none());
        item.strike = st.strike;
        // Scaled runs stretch their glyphs; spacing is added in the unscaled space
        item.stretch = st.scale;
        item.tracking = st.spacing.map(|s| s / st.scale.unwrap_or(1.0));
        if st.underline {
            item.underline_style = st.underline_style;
            item.underline_color.clone_from(&st.underline_color);
        }
        sink.items.push(ItemKind::Text(item).into());
        if let Some(link) = linked {
            sink.links.push(LinkRegion { rect: RectPt { x: px, y: top, w, h: height }, target: link_target(link) });
        }
        // A shown comment is remembered for its balloon
        if let Some(comment) = st.comment.filter(|_| self.view.markup)
            && !sink.comments.iter().any(|c| c.0 == comment)
        {
            sink.comments.push((comment, top));
        }
        // Character edges in page coordinates; justified gaps belong to the space before them
        let own = self.edges_of(&text, &atom.font, st);
        match edges.last() {
            None => edges.push(px),
            Some(&last) if (last - px).abs() > 0.01 => {
                run.push(' ');
                edges.push(px);
            }
            Some(_) => {}
        }
        edges.extend(own.iter().skip(1).map(|e| px + e));
        run.push_str(&text);
    }

    /// The atoms of a line in visual order (UAX #9): split where the level changes, reordered, right-to-left pieces
    /// reversed and mirrored. Positions restart at the line's left edge, every piece keeping its advance.
    fn visual_line(&self, placed: &[Placed], xs: &[f64], paragraph: u8) -> Vec<Placed> {
        // One class per character; objects are neutral
        let mut classes = Vec::new();
        // Tabs separate segments
        for p in placed {
            match &p.atom {
                Atom::Word(t) | Atom::Space(t) => classes.extend(t.text.chars().map(bidi_class)),
                Atom::Tab { .. } => classes.push(Class::S),
                Atom::Br(_) => classes.push(Class::B),
                Atom::Object(_) => classes.push(Class::On),
            }
        }
        let levels = bidi_levels(&classes, paragraph);
        let mut level = levels.iter().copied();
        let mut next_level = move || level.next().unwrap_or(paragraph);
        // Pieces of one level inside each atom, with their advance (the last takes the rounding rest)
        let mut pieces: Vec<(Atom, f64, u8, f64)> = Vec::new();
        // Split each atom where the level changes
        for (i, p) in placed.iter().enumerate() {
            let advance = match (xs.get(i), xs.get(i.saturating_add(1))) {
                (Some(x), Some(next)) => next - x,
                _ => p.w,
            };
            let Some(atom) = p.atom.text() else {
                pieces.push((p.atom.clone(), p.w, next_level(), advance));
                continue;
            };
            let mut runs: Vec<(String, u8)> = Vec::new();
            for c in atom.text.chars() {
                let lv = next_level();
                match runs.last_mut() {
                    Some(last) if last.1 == lv => last.0.push(c),
                    _ => runs.push((c.to_string(), lv)),
                }
            }
            // One run keeps the atom as it is
            let count = runs.len();
            if let [(_, lv)] = runs.as_slice() {
                pieces.push((p.atom.clone(), p.w, *lv, advance));
                continue;
            }
            let mut used = 0.0;
            for (k, (text, lv)) in runs.into_iter().enumerate() {
                let w = self.fonts.measure(&text, &atom.font);
                let share = if k.saturating_add(1) == count { (advance - used).max(0.0) } else { w };
                used += w;
                let part = TextAtom { text, w, ..atom.clone() };
                let part = if matches!(p.atom, Atom::Space(_)) { Atom::Space(part) } else { Atom::Word(part) };
                pieces.push((part, w, lv, share));
            }
        }
        // UAX #9 L2 gives the visual order
        let order = visual_order(&pieces.iter().map(|p| p.2).collect::<Vec<_>>());
        let mut x = xs.first().copied().unwrap_or(0.0);
        let mut out = Vec::with_capacity(order.len());
        // Lay the pieces from the left, reversing right-to-left text
        for k in order {
            let Some((atom, w, level, advance)) = pieces.get(k) else { continue };
            let mut atom = atom.clone();
            if level % 2 == 1
                && let Atom::Word(t) | Atom::Space(t) = &mut atom
            {
                t.text = reverse_run(&t.text);
            }
            out.push(Placed { x, atom, w: *w });
            x += advance;
        }
        out
    }
}
