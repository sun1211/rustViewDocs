//! Block-level content: paragraphs, drop caps, floating frames and tables, and the passes that need neighbours.

use std::sync::Arc;

use vd_contracts::EngineError;
use vd_engine_base::color::twip_to_pt;
use vd_engine_base::fonts::db::FontDb;
use vd_engine_base::package::xml::{XNode, attr, kid, num_attr, path};
use vd_engine_base::scene::{FontSpec, ItemKind, TextItem};

use super::inline::{Collected, Context, choose_alternate};
use super::table::positioned;
use super::{PendingCap, Reader};
use crate::word::layout::{TextBody, VAnchor, layout_text_box, measure_blocks};
use crate::word::model::{
    Block, BorderGroup, Fitted, FloatPos, Frame, Inline, Para, ParaBorders, ParaProps, RelH, RelV, RunStyle,
    VectorObject, VectorResult, Wrap,
};
use crate::word::symbol_fonts::is_symbol_font;

/// Deepest table nesting read.
const MAX_TABLE_DEPTH: u32 = 8;
/// The text width a frame or table without a stated width may use (6.5").
const FRAME_WIDTH: f64 = 468.0;
/// Containers whose content belongs to the container around them.
const WRAPPERS: [&str; 6] = ["sdt", "sdtContent", "ins", "customXml", "Choice", "Fallback"];

/// A drop cap's frame properties (`w:framePr` dropCap, lines, hSpace), if the paragraph is one.
fn drop_cap_of(p: &XNode) -> Option<(bool, f64, f64)> {
    let frame = path(Some(p), &["pPr", "framePr"]);
    // Only "drop" and "margin" frames are drop caps; other frames are ordinary text frames
    let margin = match attr(frame, "dropCap")? {
        "drop" => false,
        "margin" => true,
        _ => return None,
    };
    // Height in lines and gap to the text, each bounded
    let lines = num_attr(frame, "lines").unwrap_or(3.0).clamp(1.0, 10.0);
    Some((margin, lines, twip_to_pt(num_attr(frame, "hSpace").unwrap_or(0.0).clamp(0.0, 14_400.0))))
}

/// The style of the first text of a paragraph.
fn first_style(p: &Para) -> Arc<RunStyle> {
    // A paragraph without text has the default style
    let style = p.inlines.iter().find_map(|i| match i {
        Inline::Text { style, .. } => Some(style.clone()),
        _ => None,
    });
    style.unwrap_or_default()
}

/// Attaches a drop cap to the paragraph it introduces: the letter is a floating object `lines` lines tall that text
/// wraps around ("drop") or that hangs in the margin ("margin").
fn with_drop_cap(cap: &PendingCap, mut next: Para) -> Para {
    // The letter is all the text of the cap paragraph
    let letter: String = cap
        .para
        .inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let letter = letter.trim().to_owned();
    // A cap with no letter is dropped
    if letter.is_empty() {
        return next;
    }
    // The letter keeps its own run style; the body text sets the line height
    let style = first_style(&cap.para);
    let body = first_style(&next);
    let font = FontSpec { family: style.font.clone(), size: style.size, bold: style.bold, italic: style.italic };
    let body_font = FontSpec { family: body.font.clone(), size: body.size, bold: false, italic: false };
    // A dropped cap keeps at least 2 pt from the text
    let gap = cap.h_space.max(if cap.margin { 0.0 } else { 2.0 });
    let (lines, margin, line_mul) = (cap.lines, cap.margin, next.props.line_mul);
    // Line height, and the baseline of the last line the letter spans, from the body font
    let metrics = move |fonts: &FontDb| {
        let v = fonts.vertical(&body_font);
        let lh = (v.ascent + v.descent + v.line_gap) * line_mul;
        (lh, (lines - 1.0) * lh + v.line_gap / 2.0 + v.ascent)
    };
    // A first guess at the size; `fit` measures the real one
    let (w, h) = (font.size * letter.encode_utf16().count() as f64, font.size * 1.2);
    let fit = {
        let (font, letter, metrics) = (font.clone(), letter.clone(), metrics.clone());
        move |fonts: &FontDb| {
            // Letter width plus the gap; margin caps hang left of the text
            let w = fonts.measure(&letter, &font) + gap;
            Fitted { w, h: metrics(fonts).0 * lines, dx: if margin { -w } else { 0.0 }, descent: 0.0 }
        }
    };
    // The letter is one text primitive on the baseline of the last spanned line
    let color = style.color.clone().unwrap_or_else(|| "#000000".to_owned());
    let draw = move |fonts: &FontDb, _: Option<&crate::word::model::DrawAt>| {
        let item = TextItem {
            x: 0.0,
            y: metrics(fonts).1,
            text: letter.clone(),
            font: font.clone(),
            color: color.clone(),
            width: fonts.measure(&letter, &font),
            underline: false,
            strike: false,
            anchor: None,
            stretch: None,
            tracking: None,
            underline_style: None,
            underline_color: None,
            rotate: None,
            origin: None,
        };
        VectorResult { items: vec![ItemKind::Text(item).into()], ..VectorResult::default() }
    };
    // Text wraps around a dropped cap and not around one in the margin
    let wrap = (!margin).then(Wrap::default);
    let float = FloatPos {
        rel_h: RelH::Column,
        rel_v: RelV::Paragraph,
        x: 0.0,
        y: 0.0,
        align_h: None,
        align_v: None,
        behind: false,
        wrap,
    };
    let object = VectorObject {
        w,
        h,
        draw: Arc::new(draw),
        link: None,
        float: Some(float),
        fit: Some(Arc::new(fit)),
        display: None,
    };
    next.inlines.insert(0, Inline::Vector(object));
    next
}

/// A floating object holding Word blocks (a floating table or a text frame), sized by laying the blocks out. Without a
/// stated width it shrinks to its widest line.
fn floating_blocks(
    blocks: Vec<Block>,
    float: FloatPos,
    width: Option<f64>,
    height: Option<f64>,
    exact: bool,
) -> Inline {
    let blocks: Arc<[Block]> = blocks.into();
    let max_w = width.unwrap_or(FRAME_WIDTH);
    // Both sizing and drawing lay the blocks out at this width
    let size = {
        let blocks = blocks.clone();
        move |fonts: &FontDb| {
            let (w, h) = measure_blocks(&blocks, max_w, fonts, width.is_none());
            // An exact height wins; otherwise the stated one is a minimum
            let h = match height.filter(|h| exact && *h != 0.0) {
                Some(fixed) => fixed,
                None => height.unwrap_or(0.0).max(h),
            };
            (w, h)
        }
    };
    // The layout asks for the size once fonts are known
    let fit = {
        let size = size.clone();
        move |fonts: &FontDb| {
            let (w, h) = size(fonts);
            Fitted { w, h, dx: 0.0, descent: 0.0 }
        }
    };
    // Drawn at its measured size with no insets; the content lays out again with the page's view and hyphenation
    let body = TextBody { inset: [0.0; 4], anchor: VAnchor::Top, wrap: true, ..TextBody::default() };
    let draw = move |fonts: &FontDb, at: Option<&crate::word::model::DrawAt>| {
        layout_text_box(&blocks, size(fonts), &body, fonts, at)
    };
    Inline::Vector(VectorObject {
        w: max_w,
        h: height.unwrap_or(0.0),
        draw: Arc::new(draw),
        link: None,
        float: Some(float),
        fit: Some(Arc::new(fit)),
        display: None,
    })
}

/// Takes floating tables and text frames out of the flow: each becomes a floating object on the next paragraph
/// (consecutive paragraphs with the same frame are one frame).
fn float_out(blocks: &mut Vec<Block>) {
    let mut out = Vec::new();
    let mut pending: Vec<Inline> = Vec::new();
    let mut rest = std::mem::take(blocks).into_iter().peekable();
    // Blocks are moved one by one, so grouping can take the next ones
    while let Some(block) = rest.next() {
        match block {
            Block::Table(mut table) if table.float.is_some() => {
                // A floating table: its grid width, positioned by its tblpPr
                let width = table.indent + table.grid.iter().sum::<f64>();
                if let Some(float) = table.float.take() {
                    pending.push(floating_blocks(vec![Block::Table(table)], float, Some(width), None, false));
                }
            }
            Block::Para(mut p) if p.section_end.is_none() && p.props.frame.is_some() => {
                let Some(frame) = p.props.frame.take() else { continue };
                let mut group = vec![Block::Para(p)];
                // This paragraph and the following ones with the same frame properties
                let same = |b: &Block| match b {
                    Block::Para(q) => {
                        q.section_end.is_none() && q.props.frame.as_ref().is_some_and(|f| f.key == frame.key)
                    }
                    Block::Table(_) => false,
                };
                while let Some(mut next) = rest.next_if(same) {
                    if let Block::Para(q) = &mut next {
                        q.props.frame = None;
                    }
                    group.push(next);
                }
                pending.push(floating_blocks(group, frame.float, frame.w, frame.h, frame.exact));
            }
            // The first ordinary paragraph after them carries the floating objects
            Block::Para(mut p) if !pending.is_empty() => {
                pending.append(&mut p.inlines);
                p.inlines = std::mem::take(&mut pending);
                out.push(Block::Para(p));
            }
            other => out.push(other),
        }
    }
    // Nothing after them in this container: an empty paragraph carries them
    if !pending.is_empty() {
        pending.push(Inline::Text { text: String::new(), style: Arc::default(), link: None });
        let para = Para { props: ParaProps::default(), inlines: pending, bookmarks: Vec::new(), section_end: None };
        out.push(Block::Para(para));
    }
    *blocks = out;
}

/// The properties of a block that is a paragraph.
fn props(block: Option<&Block>) -> Option<&ParaProps> {
    // Tables have no paragraph properties
    match block {
        Some(Block::Para(p)) => Some(&p.props),
        _ => None,
    }
}

/// Automatic spacing: none before the first paragraph of a container, and none between two list items.
fn apply_auto_spacing(blocks: &mut [Block]) {
    // Each paragraph may also change the one before it
    for i in 0..blocks.len() {
        let (before, rest) = blocks.split_at_mut(i);
        let Some(Block::Para(cur)) = rest.first_mut() else { continue };
        let listed = cur.props.label.is_some();
        let previous = match before.last_mut() {
            Some(Block::Para(p)) => Some(p),
            _ => None,
        };
        let between_items = listed && previous.as_ref().is_some_and(|p| p.props.label.is_some());
        // The first paragraph of a container, or an item after an item
        if cur.props.before_auto && (i == 0 || between_items) {
            cur.props.before = 0.0;
        }
        // The item before loses its space after too
        if let Some(previous) = previous.filter(|p| p.props.after_auto && between_items) {
            previous.props.after = 0.0;
        }
    }
}

/// `w:contextualSpacing`: no space toward a neighbour of the same style.
fn apply_contextual_spacing(blocks: &mut [Block]) {
    for i in 1..blocks.len() {
        let (head, tail) = blocks.split_at_mut(i);
        let (Some(Block::Para(cur)), Some(Block::Para(next))) = (head.last_mut(), tail.first_mut()) else { continue };
        // Only adjacent paragraphs of one known style qualify
        if cur.props.style.is_none() || cur.props.style != next.props.style {
            continue;
        }
        // Each drops its own space toward the other
        if cur.props.contextual {
            cur.props.after = 0.0;
        }
        if next.props.contextual {
            next.props.before = 0.0;
        }
    }
}

/// Consecutive paragraphs with the same borders and indents are one bordered box: the top line only above the first, the
/// bottom only below the last, the "between" line between them.
fn group_borders(blocks: &mut [Block]) {
    let same = |a: Option<&Block>, b: Option<&Block>| {
        let (Some(a), Some(b)) = (props(a), props(b)) else { return false };
        a.borders.is_some() && a.borders == b.borders && a.left == b.left && a.right == b.right
    };
    // Membership is decided on the original borders first: rewriting changes what `same` would see
    let joined: Vec<bool> = (1..blocks.len()).map(|i| same(blocks.get(i.saturating_sub(1)), blocks.get(i))).collect();
    // Rewrite from the membership found above
    for (i, block) in blocks.iter_mut().enumerate() {
        let with_prev = i.checked_sub(1).and_then(|p| joined.get(p)).copied().unwrap_or(false);
        let with_next = joined.get(i).copied().unwrap_or(false);
        let Block::Para(cur) = block else { continue };
        if !(with_prev || with_next) {
            continue;
        }
        let Some(borders) = cur.props.borders.take() else { continue };
        // Inside a group the top becomes the between line and the bottom goes, except at the ends
        cur.props.borders = Some(ParaBorders {
            top: if with_prev { borders.between.clone() } else { borders.top },
            bottom: if with_next { None } else { borders.bottom },
            ..borders
        });
        cur.props.border_group = Some(BorderGroup { first: !with_prev, last: !with_next });
    }
}

/// Writes a note's number in front of its first paragraph.
pub(super) fn prefix_note_number(blocks: &mut [Block], num: u32) {
    // A note without a paragraph shows no number
    let first = blocks.iter_mut().find_map(|b| match b {
        Block::Para(p) => Some(p),
        Block::Table(_) => None,
    });
    let Some(first) = first else { return };
    // The number is small and raised
    let style = RunStyle { size: 9.0, vert: Some(crate::word::model::VertAlign::Sup), ..RunStyle::default() };
    first.inlines.insert(0, Inline::Text { text: format!("{num} "), style: Arc::new(style), link: None });
}

impl Reader<'_, '_> {
    /// Block-level content of a container (body, cell, header, note). Content controls are transparent.
    pub(super) fn parse_blocks(&mut self, parent: &XNode, out: &mut Vec<Block>, depth: u32) -> Result<(), EngineError> {
        for n in parent.elements() {
            if n.name == "p" {
                // A drop-cap frame paragraph becomes a floating letter at the start of the paragraph that follows it
                let cap = drop_cap_of(n);
                let para = self.parse_para(n)?;
                match (cap, self.pending_cap.take()) {
                    (Some((margin, lines, h_space)), None) => {
                        self.pending_cap = Some(PendingCap { para, margin, lines, h_space });
                    }
                    (_, Some(pending)) => out.push(Block::Para(with_drop_cap(&pending, para))),
                    (None, None) => out.push(Block::Para(para)),
                }
                continue;
            }
            // Anything else after a drop cap: the cap stays an ordinary paragraph
            if let Some(pending) = self.pending_cap.take() {
                out.push(Block::Para(pending.para));
            }
            match n.name.as_str() {
                "tbl" if depth < MAX_TABLE_DEPTH => out.push(Block::Table(self.parse_table(n, depth)?)),
                "sdt" | "sdtContent" | "ins" | "customXml" => self.parse_blocks(n, out, depth)?,
                // Alternate content around blocks: the chosen branch is read in place
                "AlternateContent" => {
                    if let Some(branch) = choose_alternate(n) {
                        self.parse_blocks(branch, out, depth)?;
                    }
                }
                _ => {}
            }
        }
        if WRAPPERS.contains(&parent.name.as_str()) {
            return Ok(());
        }
        // A drop cap at the end of a real container stays as text
        if let Some(pending) = self.pending_cap.take() {
            out.push(Block::Para(pending.para));
        }
        // These need the neighbours, so they run once the container's paragraphs are all known
        apply_auto_spacing(out);
        apply_contextual_spacing(out);
        group_borders(out);
        float_out(out);
        Ok(())
    }

    /// A paragraph: properties (defaults < style chain < direct), heading level, list label, inlines.
    fn parse_para(&mut self, p: &XNode) -> Result<Para, EngineError> {
        let ppr = kid(Some(p), "pPr");
        let mut props = ParaProps::default();
        let mut style = RunStyle::default();
        // 1. Document defaults, then what the table style gives this cell
        super::styles::apply_ppr(&mut props, self.doc_ppr);
        self.apply_rpr(&mut style, self.doc_rpr)?;
        for x in &self.cell_ppr {
            super::styles::apply_ppr(&mut props, Some(x));
        }
        for x in self.cell_rpr.clone() {
            self.apply_rpr(&mut style, Some(x))?;
        }
        // 2. Style chain (also collects numbering defined by a style)
        let style_id = attr(kid(ppr, "pStyle"), "val").or(self.default_para).map(str::to_owned);
        let chain = self.chain(style_id.as_deref());
        let mut num_from_style = None;
        for d in &chain {
            super::styles::apply_ppr(&mut props, d.ppr());
            self.apply_rpr(&mut style, d.rpr())?;
            num_from_style = kid(d.ppr(), "numPr").or(num_from_style);
        }
        // 3. Direct formatting; the paragraph mark's run properties size empty paragraphs
        super::styles::apply_ppr(&mut props, ppr);
        let mut mark = style.clone();
        self.apply_rpr(&mut mark, kid(ppr, "rPr"))?;
        // The style id lets contextual spacing recognise neighbours of the same style
        if let Some(id) = style_id.filter(|i| !i.is_empty()) {
            props.style = Some(id);
        }
        props.frame = kid(ppr, "framePr").and_then(frame_of).map(Arc::new).or(props.frame);
        // Headings by style name ("heading 1"), Title, or outline level
        let last = chain.last();
        let name = last.map_or("", |d| d.name).to_ascii_lowercase();
        let level = name.strip_prefix("heading").map(str::trim_start).filter(|rest| rest.len() == 1);
        let level = level.and_then(|d| d.parse::<u32>().ok());
        let outline = num_attr(kid(ppr, "outlineLvl"), "val")
            .or_else(|| num_attr(path(last.and_then(|d| d.ppr()), &["outlineLvl"]), "val"));
        props.heading = level
            .or_else(|| (name == "title").then_some(1))
            .or_else(|| outline.filter(|o| (0.0..9.0).contains(o)).map(|o| o as u32 + 1));
        // 4. List label and list indents (only when the paragraph has no indent of its own)
        let num_pr = kid(ppr, "numPr").or(num_from_style);
        let label = num_pr.and_then(|n| {
            let id = attr(kid(Some(n), "numId"), "val").unwrap_or("0");
            self.number_label(id, num_attr(kid(Some(n), "ilvl"), "val").unwrap_or(0.0))
        });
        if let Some(label) = label {
            props.label_suffix = label.level.suffix.or(props.label_suffix);
            let own = |name: &str| num_attr(path(ppr, &["ind"]), name);
            if let Some(left) = label.level.left.filter(|_| own("left").is_none()) {
                props.left = left;
            }
            if let Some(hanging) = label.level.hanging.filter(|_| own("hanging").is_none()) {
                props.first_line = -hanging;
            }
            props.label = Some(label.text);
            // The label looks like the paragraph mark plus the level's own run properties
            if let Some(rpr) = label.level.rpr {
                props.label_style = Some(Arc::new(self.label_style(&mark, rpr)?));
            }
        }
        let mut found = Collected::default();
        let context = Context { style: Arc::new(style), link: None, revision: None };
        self.runs_of(p, &context, &mut found)?;
        // Floating objects do not flow, so a paragraph holding only them is as tall as its mark
        let flows = found.inlines.iter().any(|i| match i {
            Inline::Image(picture) => picture.float.is_none(),
            Inline::Vector(vector) => vector.float.is_none(),
            _ => true,
        });
        if !flows {
            found.inlines.push(Inline::Text { text: String::new(), style: Arc::new(mark), link: None });
        }
        // A paragraph carrying sectPr ends a section
        let section_end = match kid(ppr, "sectPr") {
            Some(sect) => Some(Box::new(self.parse_sect_pr(Some(sect))?)),
            None => None,
        };
        Ok(Para { props, inlines: found.inlines, bookmarks: found.bookmarks, section_end })
    }

    /// The style of a list label. Symbol fonts were mapped to Unicode, so the label keeps the text font.
    fn label_style(&mut self, mark: &RunStyle, rpr: &XNode) -> Result<RunStyle, EngineError> {
        let mut style = mark.clone();
        let used = self.fonts.len();
        self.apply_rpr(&mut style, Some(rpr))?;
        // A swapped-out bullet font is not drawn with, so it is not reported as substituted either
        // The bullet character is already Unicode
        if is_symbol_font(&style.font) || style.font == "Courier New" {
            if self.fonts.len() > used && self.fonts.last() == Some(&style.font) {
                self.fonts.pop();
                self.font_set.remove(&style.font);
            }
            style.font.clone_from(&mark.font);
        }
        style.underline = false;
        style.strike = false;
        Ok(style)
    }
}

/// A text frame (`w:framePr` that is not a drop cap) positions the paragraph like an anchored object.
fn frame_of(fp: &XNode) -> Option<Frame> {
    let value = |name: &str| attr(Some(fp), name);
    if value("dropCap").is_some_and(|c| !c.is_empty()) || value("wrap") == Some("notBeside") {
        return None;
    }
    let names = ["hAnchor", "vAnchor", "x", "y", "xAlign", "yAlign"];
    let distances = ["hSpace", "hSpace", "vSpace", "vSpace"];
    let float = positioned(fp, names, distances, value("wrap") != Some("none"));
    // Width and height in twips, at most 22 inches
    let side = |name: &str| num_attr(Some(fp), name).filter(|v| *v > 0.0).map(|v| twip_to_pt(v).min(1584.0));
    // Paragraphs with the same frame properties share one frame
    let mut key: Vec<String> = fp.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
    key.sort();
    Some(Frame { key: key.join(";"), float, w: side("w"), h: side("h"), exact: value("hRule") == Some("exact") })
}
