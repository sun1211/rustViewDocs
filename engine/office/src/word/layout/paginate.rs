//! Pagination: sections, columns, footnotes, widow and orphan control, table headers and row splitting.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use vd_contracts::{LinkTarget, WordMode};
use vd_engine_base::scene::{Anchor, FontSpec, ItemKind, Scene};

use super::decorate::{
    column_x, columns_of, draw_balloons, draw_float, draw_page_borders, draw_watermark, view_section, wrap_box,
};
use super::draw::{rule_item, text_item};
use super::{BreakAfter, Draw, Heading, LayoutResult, PageResult, Sink, Unit, Units, WordLayout};
use crate::word::model::{Block, Blocks, Restart, RunStyle, SectionProps, WordModel};
use crate::word::numfmt::format_num;

/// Height of the rule block above a page's footnotes.
const SEPARATOR: f64 = 10.0;

struct Page {
    /// Index into the sections.
    section: usize,
    number: i64,
    sink: Sink,
    notes: Vec<u32>,
    notes_height: f64,
    column: u32,
    /// Boxes of wrapping floats: x, y, w, h.
    wraps: Vec<[f64; 4]>,
}

struct Pager<'a, 'm> {
    lay: &'a WordLayout<'a>,
    model: &'m WordModel,
    sections: Vec<SectionProps>,
    pages: Vec<Page>,
    y: f64,
    page_number: i64,
    page_count: u32,
    footnotes: HashMap<u32, Rc<Units<'m>>>,
    web: bool,
}

impl<'m> Pager<'_, 'm> {
    /// The footnote's line units at its section's full width.
    fn note_units(&mut self, num: u32, section: usize) -> Rc<Units<'m>> {
        // A footnote is laid out once
        if let Some(units) = self.footnotes.get(&num) {
            return units.clone();
        }
        // Web view shows notes at the end instead
        let blocks = self.model.footnotes.get(&num).filter(|_| !self.web);
        let units = match (blocks, self.sections.get(section)) {
            (Some(blocks), Some(s)) => {
                let width = s.w - s.left - s.right;
                self.lay.block_units(blocks, width, 0, s.line_pitch.unwrap_or(0.0))
            }
            _ => Vec::new(),
        };
        let units = Rc::new(units);
        self.footnotes.insert(num, units.clone());
        units
    }

    /// Footnotes a unit adds to the page and their height, the separator counted once.
    fn extra(&mut self, page: usize, unit: &Unit) -> (Vec<u32>, f64) {
        let Some(p) = self.pages.get(page) else { return (Vec::new(), 0.0) };
        let section = p.section;
        let empty = p.notes.is_empty();
        // Only notes this page does not have yet
        let fresh: Vec<u32> = unit
            .footnotes
            .iter()
            .copied()
            .filter(|n| !p.notes.contains(n) && self.model.footnotes.contains_key(n))
            .collect();
        let mut height = 0.0;
        for &n in &fresh {
            height += self.note_units(n, section).iter().map(|u| u.h).sum::<f64>();
        }
        // The rule comes with the first note
        let separator = if !fresh.is_empty() && empty { SEPARATOR } else { 0.0 };
        (fresh, height + separator)
    }

    /// Starts a page at the section's top margin. The number restarts where a section asks for it.
    fn new_page(&mut self, section: usize) {
        let Some(s) = self.sections.get(section) else { return };
        // A section's start number applies on its first page
        let restart = self.pages.last().is_none_or(|p| p.section != section);
        self.page_number = match s.page_start {
            Some(start) if restart => start,
            _ => self.page_number.saturating_add(1),
        };
        let format = s.page_format.as_deref().unwrap_or("decimal");
        // The sink knows the page number fields show
        let sink = Sink {
            page: u32::try_from(self.pages.len()).unwrap_or(u32::MAX),
            pages: self.page_count,
            page_text: Some(format_num(self.page_number, format)),
            ..Sink::default()
        };
        self.y = s.top;
        // No notes, wraps or columns used yet
        self.pages.push(Page {
            section,
            number: self.page_number,
            sink,
            notes: Vec::new(),
            notes_height: 0.0,
            column: 0,
            wraps: Vec::new(),
        });
    }

    /// The next column of the page, or a new page after the last one.
    fn advance(&mut self, section: usize) {
        let Some(page) = self.pages.last_mut() else { return };
        let Some(s) = self.sections.get(page.section) else { return };
        // Another column of the same section
        if page.section == section && page.column.saturating_add(1) < columns_of(s).count {
            page.column = page.column.saturating_add(1);
            self.y = s.top;
            return;
        }
        // Else a new page
        self.new_page(section);
    }

    /// Where the text area of the current page ends, above its footnotes.
    fn bottom(&self) -> f64 {
        let Some(page) = self.pages.last() else { return 0.0 };
        self.sections.get(page.section).map_or(0.0, |s| s.h - s.bottom - page.notes_height)
    }

    /// Whether a unit of height `h` fits here; web view never breaks, and the top of a page always takes it.
    fn fits(&self, h: f64) -> bool {
        let top = self.pages.last().and_then(|p| self.sections.get(p.section)).map_or(0.0, |s| s.top);
        self.web || self.y + h <= self.bottom() + 0.01 || self.y <= top + 0.5
    }

    /// Left edge of the current column.
    fn x(&self) -> f64 {
        let Some(page) = self.pages.last() else { return 0.0 };
        self.sections.get(page.section).map_or(0.0, |s| s.left + column_x(s, page.column))
    }
}

/// Lays the model out into pages; `page_count` is what NUMPAGES shows while the body is drawn.
pub(super) fn paginate(lay: &WordLayout, model: &WordModel, page_count: u32) -> LayoutResult {
    let web = lay.view.mode == WordMode::Web;
    // A section's properties sit on its last paragraph; each section is made for the view once
    let mut sections = Vec::new();
    let mut section_of = vec![0usize; model.blocks.len()];
    let mut start = 0usize;
    for (i, block) in model.blocks.iter().enumerate() {
        if let Block::Para(p) = block
            && let Some(end) = &p.section_end
        {
            let index = sections.len();
            sections.push(view_section(end, &lay.view));
            let through = i.saturating_add(1);
            section_of.iter_mut().take(through).skip(start).for_each(|s| *s = index);
            start = through;
        }
    }
    // Blocks after the last section break use the final section
    let last = sections.len();
    sections.push(view_section(&model.final_section, &lay.view));
    section_of.iter_mut().skip(start).for_each(|s| *s = last);

    // Units at each section's column width; endnotes go after the last block
    let mut queue: Vec<(Rc<Unit>, usize)> = Vec::new();
    // Line units per block
    for (block, &section) in model.blocks.iter().zip(&section_of) {
        let Some(s) = sections.get(section) else { continue };
        let width = columns_of(s).width;
        let units = lay.block_units(std::slice::from_ref(block), width, 0, s.line_pitch.unwrap_or(0.0));
        queue.extend(units.into_iter().map(|u| (u, section)));
    }
    // Web view shows footnotes at the end too
    let mut at_end: BTreeMap<u32, &Blocks> = model.endnotes.iter().map(|(&n, b)| (n, b)).collect();
    if web {
        at_end.extend(model.footnotes.iter().map(|(&n, b)| (n, b)));
    }
    if let Some(s) = sections.get(last)
        && !at_end.is_empty()
    {
        let separator = Unit { h: 18.0, keep_next: true, draw: Draw::Separator, ..Unit::default() };
        queue.push((Rc::new(separator), last));
        let width = columns_of(s).width;
        for blocks in at_end.values() {
            let units = lay.block_units(blocks, width, 0, s.line_pitch.unwrap_or(0.0));
            queue.extend(units.into_iter().map(|u| (u, last)));
        }
    }
    // An empty document still has one page
    if queue.is_empty() {
        queue.push((Rc::new(Unit::default()), last));
    }

    // Placement state
    let mut pager = Pager {
        lay,
        model,
        sections,
        pages: Vec::new(),
        y: 0.0,
        page_number: 0,
        page_count,
        footnotes: HashMap::new(),
        web,
    };
    let max_pages = usize::try_from(lay.max_pages).unwrap_or(usize::MAX);
    let mut headings = Vec::new();
    let mut anchors = HashMap::new();
    let mut truncated = false;
    let mut force = BreakAfter::None;
    let mut last_table = None;
    // Line numbering: the counter and the page and section it last counted on
    let (mut line_number, mut number_page, mut number_section) = (0i64, None, None);
    let mut i = 0usize;
    // Place units one by one; splits and re-layouts edit the queue
    while let Some((unit, section)) = queue.get(i).map(|(u, s)| (u.clone(), *s)) {
        let Some(sec) = pager.sections.get(section) else { break };
        // Page and section transitions: first unit, a new non-continuous section, forced breaks, page-break-before
        let continues = pager.pages.last().is_some_and(|p| {
            sec.continuous && pager.sections.get(p.section).is_some_and(|c| c.w == sec.w && c.h == sec.h)
        });
        let changed = pager.pages.last().is_none_or(|p| p.section != section && !continues);
        let before = unit.break_before && pager.y > sec.top + 0.5 && !web;
        // Start a page where one is needed
        if changed || force == BreakAfter::Page || before {
            if pager.pages.len() >= max_pages {
                truncated = true;
                break;
            }
            pager.new_page(section);
        } else if force == BreakAfter::Column {
            pager.advance(section);
        }
        force = BreakAfter::None;
        let page = pager.pages.len().saturating_sub(1);
        // Height needed here, footnotes included
        let mut need = unit.h + pager.extra(page, &unit).1;
        // Widow and orphan control: a paragraph's first line is not left alone below, nor its last alone on top
        // Orphan and widow rules push the need past the page
        if let (false, Some(para)) = (web, unit.para)
            && para.lines > 1
        {
            let next = queue.get(i.saturating_add(1)).filter(|(n, _)| n.para.is_some_and(|p| p.id == para.id));
            if let Some((next, _)) = next {
                let pushes = pager.fits(need) && !pager.fits(need + next.h);
                if para.widow && para.line == 0 && pushes {
                    need = f64::INFINITY;
                }
                let last_but_one = para.line == para.lines.saturating_sub(2) && para.lines > 2;
                if para.widow && last_but_one && pager.fits(need) && !pager.fits(need + next.h) {
                    need = f64::INFINITY;
                }
            }
            // Keep-lines: the whole paragraph moves when it does not fit but would fit on a page
            if para.keep_lines && para.line == 0 {
                let own = queue.iter().skip(i).take_while(|(u, _)| u.para.is_some_and(|p| p.id == para.id));
                let total: f64 = own.map(|(u, _)| u.h).sum();
                let full = pager.pages.last().and_then(|p| pager.sections.get(p.section));
                if !pager.fits(total) && full.is_some_and(|s| total <= s.h - s.top - s.bottom) {
                    need = f64::INFINITY;
                }
            }
        }
        // Keep-with-next moves together with the following unit
        if !web
            && unit.keep_next
            && let Some((next, next_section)) = queue.get(i.saturating_add(1))
            && *next_section == section
            && pager.fits(need)
            && !pager.fits(need + next.h)
        {
            need = f64::INFINITY;
        }
        // It does not fit: split, or move on
        if !pager.fits(need) {
            // A row taller than the room splits when it may; else the next column or page
            let room = pager.bottom() - pager.y;
            if let Draw::Row(row) = &unit.draw
                && room > 24.0
                && let Some((first, rest)) = row.split(room)
            {
                queue.splice(i..=i, [(Rc::new(first), section), (Rc::new(rest), section)]);
                continue;
            }
            let count = pager
                .pages
                .last()
                .and_then(|p| Some((columns_of(pager.sections.get(p.section)?).count, p.column.saturating_add(1))));
            if pager.pages.len() >= max_pages && count.is_some_and(|(all, at)| all == at) {
                truncated = true;
                break;
            }
            pager.advance(section);
            // The table's header rows repeat at the top of the new page or column
            if let Draw::Row(row) = &unit.draw
                && let Some((id, false)) = unit.table
                && last_table == Some(id)
            {
                for header in row.repeat.iter() {
                    let x = pager.x();
                    if let Some(p) = pager.pages.last_mut() {
                        lay.draw_unit(&mut p.sink, header, x, pager.y);
                    }
                    pager.y += header.h;
                }
            }
        }
        // Text wrap: this paragraph's floats claim their boxes, then a paragraph beside a box is laid out again
        if let Draw::Line(line) = &unit.draw
            && line.can_relayout
            && !web
        {
            let (x0, top, bottom) = (pager.x(), pager.y, pager.bottom());
            let Some(p) = pager.pages.last_mut() else { break };
            if let Some(s) = pager.sections.get(p.section) {
                p.wraps.extend(unit.floats.iter().filter_map(|f| wrap_box(s, f, x0, top)));
            }
            let id = unit.para.map(|p| p.id);
            let own = queue.iter().skip(i).take_while(|(u, _)| u.para.map(|p| p.id) == id);
            let (count, total) = own.fold((0usize, 0.0), |(n, h), (u, _)| (n.saturating_add(1), h + u.h));
            let overlaps = p.wraps.iter().any(|&[_, ry, _, rh]| ry < top + total && ry + rh > top);
            if overlaps {
                let wraps = p.wraps.clone();
                // Boxes overlapping the queried line, relative to the paragraph; none below the text area
                let exclude = move |y: f64, h: f64| -> Vec<[f64; 4]> {
                    if top + y >= bottom {
                        return Vec::new();
                    }
                    let beside = wraps.iter().filter(|r| r[1] < top + y + h && r[1] + r[3] > top + y);
                    beside.map(|r| [r[0] - x0, r[1] - top, r[2], r[3]]).collect()
                };
                let wrapped = lay.para_units(line.para, line.width, Some(&exclude), line.pitch);
                queue.splice(i..i.saturating_add(count), wrapped.into_iter().map(|u| (u, section)));
                continue;
            }
        }
        // Draw here and record notes, anchors, headings and floats
        let page = pager.pages.len().saturating_sub(1);
        // Its footnotes take room from this page
        let (fresh, height) = pager.extra(page, &unit);
        let (x, y) = (pager.x(), pager.y);
        let Some(p) = pager.pages.last_mut() else { break };
        p.notes.extend(fresh);
        p.notes_height += height;
        lay.draw_unit(&mut p.sink, &unit, x, y);
        // Line numbers in the left margin, right-aligned before the text
        // Line numbers restart by page or section
        if let Some(numbering) = pager.sections.get(p.section).and_then(|s| s.line_numbers)
            && let Some((baseline, false)) = unit.line_number
            && !web
        {
            if (numbering.restart == Restart::Page && number_page != Some(page))
                || (numbering.restart == Restart::Section && number_section != Some(section))
            {
                line_number = 0;
            }
            (number_page, number_section) = (Some(page), Some(section));
            let n = numbering.start.saturating_add(line_number);
            line_number = line_number.saturating_add(1);
            if n.checked_rem(numbering.count_by) == Some(0) {
                let default = RunStyle::default();
                let font = FontSpec { family: default.font, size: default.size, bold: false, italic: false };
                let text = n.to_string();
                let width = lay.fonts.measure(&text, &font);
                let at = (x - numbering.distance, y + baseline);
                let mut item = text_item(at.0, at.1, text, &font, "#000000".to_owned(), width);
                item.anchor = Some(Anchor::End);
                p.sink.items.push(ItemKind::Text(item).into());
            }
        }
        if let Some(s) = pager.sections.get(p.section) {
            for float in &unit.floats {
                draw_float(lay, s, &mut p.sink, float, x, y);
            }
        }
        // Bookmarks and headings record their page
        let number = u32::try_from(page).unwrap_or(u32::MAX);
        for mark in p.sink.marks.drain(..) {
            anchors.entry(mark).or_insert(number);
        }
        if let Some((title, level)) = &unit.heading {
            headings.push(Heading { title: title.clone(), level: *level, page: number });
        }
        pager.y += unit.h;
        if let Some((id, _)) = unit.table {
            last_table = Some(id);
        }
        if unit.break_after != BreakAfter::None {
            force = unit.break_after;
        }
        i = i.saturating_add(1);
    }
    decorate_pages(&mut pager);
    finish(pager, anchors, headings, truncated)
}

/// Second pass, page numbers known: headers, footers, footnotes, watermark, borders and comment balloons.
fn decorate_pages(pager: &mut Pager) {
    let total = u32::try_from(pager.pages.len()).unwrap_or(u32::MAX);
    // Footnote units first: laying them out needs the whole pager
    let owed: Vec<(usize, Vec<u32>)> = pager.pages.iter().map(|p| (p.section, p.notes.clone())).collect();
    let notes: Vec<Vec<_>> =
        owed.into_iter().map(|(section, nums)| nums.iter().map(|&n| pager.note_units(n, section)).collect()).collect();
    let Pager { lay, model, sections, pages, web, .. } = pager;
    let (lay, model, web) = (*lay, *model, *web);
    // Header and footer blocks are shared by many pages: each is laid out once per section
    let mut laid: HashMap<(*const Block, usize), Rc<Units>> = HashMap::new();
    let mut previous = None;
    for ((index, page), notes) in pages.iter_mut().enumerate().zip(notes) {
        let section = page.section;
        let first = previous != Some(section);
        previous = Some(section);
        let Some(sec) = sections.get(section) else { continue };
        let sink = &mut page.sink;
        (sink.page, sink.pages) = (u32::try_from(index).unwrap_or(u32::MAX), total);
        // Title-page sections show the "first" variant on their first page only; even numbers take the even one
        let use_first = sec.title_pg && first;
        let even = !use_first && model.even_and_odd && page.number % 2 == 0;
        let mut units = |first: &'_ Option<Blocks>, even_one: &'_ Option<Blocks>, normal: &'_ Option<Blocks>| {
            let chosen = if use_first {
                first
            } else if even && even_one.is_some() {
                even_one
            } else {
                normal
            };
            let Some(blocks) = chosen.as_ref().filter(|_| !web) else { return Rc::default() };
            // The same blocks in the sections list, which outlives this loop
            let found = sections.iter().flat_map(section_blocks).find(|b| Arc::ptr_eq(b, blocks));
            let Some(blocks) = found else { return Rc::default() };
            let width = sec.w - sec.left - sec.right;
            laid.entry((blocks.as_ptr(), section))
                .or_insert_with(|| Rc::new(lay.block_units(blocks, width, 0, sec.line_pitch.unwrap_or(0.0))))
                .clone()
        };
        // The variants this page shows
        let header = units(&sec.first_header, &sec.even_header, &sec.header);
        let footer = units(&sec.first_footer, &sec.even_footer, &sec.footer);
        // The footer grows upwards from its distance
        let footer_height: f64 = footer.iter().map(|u| u.h).sum();
        // Headers and footers draw their floating objects too (logos, shapes, picture watermarks)
        let tops = [
            (header, sec.header_dist.unwrap_or(36.0)),
            (footer, sec.h - sec.footer_dist.unwrap_or(36.0) - footer_height),
        ];
        for (units, mut y) in tops {
            for unit in units.iter() {
                lay.draw_unit(sink, unit, sec.left, y);
                for float in &unit.floats {
                    draw_float(lay, sec, sink, float, sec.left, y);
                }
                y += unit.h;
            }
        }
        if !notes.is_empty() {
            // A short rule, then each footnote above the bottom margin
            let mut y = sec.h - sec.bottom - page.notes_height + SEPARATOR;
            let rule_y = y - SEPARATOR / 2.0;
            sink.items.push(rule_item((sec.left, rule_y), (sec.left + 72.0, rule_y), "#000000", 0.5, false));
            for unit in notes.iter().flat_map(|u| u.iter()) {
                lay.draw_unit(sink, unit, sec.left, y);
                y += unit.h;
            }
        }
        if !web && let Some(watermark) = &model.watermark {
            draw_watermark(sink, sec, watermark, lay.fonts);
        }
        if !web && let Some(borders) = &sec.page_borders {
            draw_page_borders(sink, sec, borders);
        }
        draw_balloons(sink, model, sec, lay.fonts);
    }
}

/// The header and footer blocks of a section.
fn section_blocks(s: &SectionProps) -> impl Iterator<Item = &Blocks> {
    let all = [&s.header, &s.footer, &s.first_header, &s.first_footer, &s.even_header, &s.even_footer];
    all.into_iter().flatten()
}

fn finish(pager: Pager, anchors: HashMap<String, u32>, headings: Vec<Heading>, truncated: bool) -> LayoutResult {
    let (y, web) = (pager.y, pager.web);
    let background = pager.model.background.clone().unwrap_or_else(|| "#ffffff".to_owned());
    let sections = pager.sections;
    let result = |page: Page| {
        let section = sections.get(page.section);
        let (w, h, bottom) = section.map_or((0.0, 0.0, 0.0), |s| (s.w, s.h, s.bottom));
        // Behind layer first, then the content
        let mut items = page.sink.behind;
        items.extend(page.sink.items);
        let mut links = page.sink.links;
        // Bookmark links become page targets now that every anchor has a page
        for link in &mut links {
            if let LinkTarget::Bookmark { name } = &link.target
                && let Some(&page) = anchors.get(name)
            {
                link.target = LinkTarget::Page { page };
            }
        }
        // Web view is one page as tall as its content
        let height = if web { (y + bottom).max(200.0) } else { h };
        let scene = Scene { width: w, height, background: Some(background.clone()), items };
        PageResult { scene, links, runs: page.sink.runs }
    };
    let pages = pager.pages.into_iter().map(result).collect();
    LayoutResult { pages, headings, anchors, truncated }
}
