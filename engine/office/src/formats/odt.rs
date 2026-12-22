//! ODT (`OpenDocument` Text) to the Word model (`$SRC` `formats/odt.ts`): paragraphs, headings, spans with automatic
//! styles, lists, tables, links, tabs, breaks, spaces, pictures stored in the package and the page layout.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::{EngineError, WarningCode};
use vd_engine_base::color::hex6;
use vd_engine_base::js;
use vd_engine_base::package::opc::{OpcPackage, mime_for_part};
use vd_engine_base::package::xml::{Child, XNode, attr, kid, kids, text_of};

use super::odf_units::odf_length;
use crate::word::model::{
    Align, Block, BreakKind, Inline, ParaProps, Picture, RunStyle, SectionProps, Table, TableCell, TableRow, VertAlign,
    WordModel, para,
};

/// Deepest nesting of tables, and of style parents (hostile input).
const MAX_TABLE_DEPTH: u32 = 6;
const MAX_STYLE_CHAIN: usize = 64;
/// Most spaces of one `text:s`, columns of a table and columns one cell spans.
const MAX_SPACES: f64 = 64.0;
const MAX_COLUMNS: usize = 1024;
const MAX_SPAN: f64 = 64.0;

/// What a style says about text and paragraphs; absent keeps what was there.
#[derive(Clone, Default)]
struct OdfStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    size: Option<f64>,
    color: Option<String>,
    font: Option<String>,
    highlight: Option<String>,
    vert: Option<VertAlign>,
    align: Option<Align>,
    left: Option<f64>,
    right: Option<f64>,
    before: Option<f64>,
    after: Option<f64>,
    first_line: Option<f64>,
    parent: Option<String>,
}

impl OdfStyle {
    fn read(style: &XNode) -> Self {
        // Text and paragraph properties of one style
        let text = kid(Some(style), "text-properties");
        let paragraph = kid(Some(style), "paragraph-properties");
        let t = |name: &str| attr(text, name);
        let length = |node: Option<&XNode>, name: &str| attr(node, name).and_then(|v| odf_length(v, 11.0));
        let colour = |name: &str| hex6(t(name).and_then(|c| c.get(1..)));
        let line = |name: &str| t(name).is_some_and(|v| v != "none");
        let weight = t("font-weight").map(js::to_number);
        // Flags, size, colours and font
        Self {
            bold: t("font-weight") == Some("bold") || weight.is_some_and(|w| w >= 600.0),
            italic: t("font-style") == Some("italic"),
            underline: line("text-underline-style"),
            strike: line("text-line-through-style"),
            size: length(text, "font-size").filter(|s| *s != 0.0),
            color: colour("color"),
            // Paragraph alignment and distances
            font: t("font-name").or_else(|| t("font-family")).filter(|f| !f.is_empty()).map(|f| f.replace('\'', "")),
            highlight: colour("background-color"),
            vert: t("text-position").and_then(|p| {
                let sup = p.starts_with("super").then_some(VertAlign::Sup);
                sup.or_else(|| p.starts_with("sub").then_some(VertAlign::Sub))
            }),
            align: attr(paragraph, "text-align").and_then(|a| match a {
                "center" => Some(Align::Center),
                // The parent for the cascade
                "end" | "right" => Some(Align::Right),
                "justify" => Some(Align::Justify),
                _ => None,
            }),
            left: length(paragraph, "margin-left"),
            right: length(paragraph, "margin-right"),
            before: length(paragraph, "margin-top"),
            after: length(paragraph, "margin-bottom"),
            first_line: length(paragraph, "text-indent"),
            parent: attr(Some(style), "parent-style-name").filter(|p| !p.is_empty()).map(str::to_owned),
        }
    }

    /// `over` wins wherever it says something.
    fn merge(&mut self, over: &Self) {
        // Flags add up
        (self.bold, self.italic) = (self.bold || over.bold, self.italic || over.italic);
        (self.underline, self.strike) = (self.underline || over.underline, self.strike || over.strike);
        self.size = over.size.or(self.size);
        self.color.clone_from(&over.color.clone().or_else(|| self.color.clone()));
        self.font.clone_from(&over.font.clone().or_else(|| self.font.clone()));
        // Values replace
        self.highlight.clone_from(&over.highlight.clone().or_else(|| self.highlight.clone()));
        self.vert = over.vert.or(self.vert);
        self.align = over.align.or(self.align);
        (self.left, self.right) = (over.left.or(self.left), over.right.or(self.right));
        (self.before, self.after) = (over.before.or(self.before), over.after.or(self.after));
        self.first_line = over.first_line.or(self.first_line);
    }

    fn run(&self, base: &RunStyle) -> Arc<RunStyle> {
        // Only what the style states changes the base
        let mut run = base.clone();
        (run.bold, run.italic) = (run.bold || self.bold, run.italic || self.italic);
        (run.underline, run.strike) = (run.underline || self.underline, run.strike || self.strike);
        run.size = self.size.unwrap_or(run.size);
        // Each call gives a new style object
        run.font = self.font.clone().unwrap_or(run.font);
        run.color = self.color.clone().or(run.color);
        run.highlight = self.highlight.clone().or(run.highlight);
        run.vert = self.vert.or(run.vert);
        Arc::new(run)
    }

    fn props(&self) -> ParaProps {
        // Paragraphs have 4 pt after unless stated
        let base = ParaProps { after: 4.0, ..ParaProps::default() };
        ParaProps {
            align: self.align.unwrap_or(base.align),
            left: self.left.unwrap_or(base.left),
            // Anything unstated keeps the default
            right: self.right.unwrap_or(base.right),
            before: self.before.unwrap_or(base.before),
            after: self.after.unwrap_or(base.after),
            first_line: self.first_line.unwrap_or(base.first_line),
            ..base
        }
    }
}

/// The reading of one package.
struct Reader<'a> {
    pkg: &'a mut OpcPackage,
    styles: HashMap<String, OdfStyle>,
    base: RunStyle,
    fonts: Vec<String>,
    named: HashSet<String>,
    pictures: u32,
}

/// The list place of a paragraph: indent and label.
struct Item {
    depth: u32,
    label: Option<String>,
}

fn link_run(run: &RunStyle) -> Arc<RunStyle> {
    let mut run = run.clone();
    (run.color, run.underline) = (Some("#0563c1".to_owned()), true);
    Arc::new(run)
}

fn text_inline(text: String, style: &Arc<RunStyle>, link: Option<&str>) -> Inline {
    Inline::Text { text, style: style.clone(), link: link.filter(|l| !l.is_empty()).map(Arc::from) }
}

impl Reader<'_> {
    /// A style with its parents, the root first; a cycle stops the walk.
    fn resolve(&self, name: Option<&str>) -> OdfStyle {
        // Collect the chain from the style up
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut next = name;
        while let Some(name) = next.filter(|n| chain.len() < MAX_STYLE_CHAIN && seen.insert(n.to_owned())) {
            let style = self.styles.get(name);
            // Merge the root first so the style wins
            chain.extend(style);
            next = style.and_then(|s| s.parent.as_deref());
        }
        let mut out = OdfStyle::default();
        chain.iter().rev().for_each(|s| out.merge(s));
        out
    }

    fn font(&mut self, name: &str) {
        if self.named.insert(name.to_owned()) {
            self.fonts.push(name.to_owned());
        }
    }

    /// Text nodes become runs; elements map to spans, links, tabs, breaks, spaces and frames.
    fn inlines(
        &mut self,
        node: &XNode,
        run: &Arc<RunStyle>,
        link: Option<&str>,
        out: &mut Vec<Inline>,
    ) -> Result<(), EngineError> {
        // Text children are runs
        for child in &node.children {
            let c = match child {
                Child::Element(c) => c,
                // Spans change the style, links add an address
                Child::Text(t) if t.is_empty() => continue,
                Child::Text(t) => {
                    out.push(text_inline(t.clone(), run, link));
                    continue;
                }
            };
            match c.name.as_str() {
                // Tabs, breaks and space runs
                "span" => {
                    let run = self.resolve(c.attr("style-name")).run(run);
                    self.font(&run.font);
                    self.inlines(c, &run, link, out)?;
                }
                "a" => self.inlines(c, &link_run(run), c.attr("href").or(link), out)?,
                "tab" => out.push(Inline::Tab { style: run.clone() }),
                // Notes and annotations are not body text
                "line-break" => out.push(Inline::Br { kind: BreakKind::Line, style: run.clone() }),
                // <text:s text:c="3"/> is a run of spaces
                "s" => {
                    let count = c.attr("c").map_or(1.0, js::to_number).clamp(0.0, MAX_SPACES);
                    let spaces = " ".repeat(if count.is_nan() { 0 } else { count as usize });
                    out.push(text_inline(spaces, run, None));
                }
                "frame" => out.extend(self.frame(c)?),
                "note" | "annotation" => {}
                _ => self.inlines(c, run, link, out)?,
            }
        }
        Ok(())
    }

    fn skipped(&mut self) -> Option<Inline> {
        self.pictures = self.pictures.saturating_add(1);
        None
    }

    /// A picture inside `draw:frame`, from the package; external addresses are never fetched.
    fn frame(&mut self, frame: &XNode) -> Result<Option<Inline>, EngineError> {
        // Only embedded pictures with a size are shown
        let href = attr(kid(Some(frame), "image"), "href").unwrap_or_default();
        let length = |name: &str| frame.attr(name).and_then(|v| odf_length(v, 11.0)).filter(|v| *v != 0.0);
        let scheme =
            href.split_once(':').is_some_and(|(s, _)| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic()));
        let size = length("width").zip(length("height")).filter(|_| !href.is_empty() && !scheme);
        let Some((w, h)) = size else { return Ok(self.skipped()) };
        let Some(mime) = mime_for_part(href) else { return Ok(self.skipped()) };
        // The type comes from the name
        let Some(bytes) = self.pkg.bytes(href.strip_prefix("./").unwrap_or(href))? else { return Ok(self.skipped()) };
        let picture = Picture {
            w,
            h,
            mime: mime.to_owned(),
            bytes,
            // The bytes come from the package
            link: None,
            float: None,
            crop: None,
            flip_h: false,
            flip_v: false,
        };
        Ok(Some(Inline::Image(picture)))
    }

    /// A paragraph or heading; the style cascade gives run defaults and paragraph properties.
    fn paragraph(&mut self, node: &XNode, item: Option<Item>) -> Result<Block, EngineError> {
        // The style cascade gives the run and paragraph defaults
        let style = self.resolve(node.attr("style-name"));
        let run = style.run(&self.base);
        self.font(&run.font);
        let mut out = Vec::new();
        self.inlines(node, &run, None, &mut out)?;
        // A list item hangs its label
        if out.is_empty() {
            out.push(text_inline(String::new(), &run, None));
        }
        let mut props = style.props();
        // A heading carries its outline level
        if node.name == "h" {
            let level = node.attr("outline-level").map_or(1.0, js::to_number);
            if level != 0.0 && !level.is_nan() {
                // An empty paragraph keeps its style
                (props.heading, props.keep_next) = (Some(level.clamp(0.0, 9.0) as u32), true);
            }
        }
        if let Some(item) = item {
            props.left = 36.0 + f64::from(item.depth) * 18.0;
            props.first_line = -18.0;
            props.label = item.label.or(props.label);
        }
        Ok(para(out, props))
    }

    /// Paragraphs and headings, lists, tables and section wrappers.
    fn blocks(&mut self, node: &XNode, depth: u32, out: &mut Vec<Block>) -> Result<(), EngineError> {
        // Each element that makes blocks
        for c in node.elements() {
            match c.name.as_str() {
                "p" | "h" => out.push(self.paragraph(c, None)?),
                // Anything else is passed over
                "list" => self.list(c, depth, out)?,
                "table" => out.push(self.table(c, depth)?),
                "section" => self.blocks(c, depth, out)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Lists: hanging indents per level; a style named `…num…` counts, others show bullets.
    fn list(&mut self, node: &XNode, depth: u32, out: &mut Vec<Block>) -> Result<(), EngineError> {
        // Numbering goes by the style name
        let numbered = node.attr("style-name").is_some_and(|s| s.to_ascii_lowercase().contains("num"));
        for (k, item) in kids(Some(node), Some("list-item")).into_iter().enumerate() {
            let mut first = true;
            for c in item.elements() {
                // Nested lists go one level deeper
                if c.name == "list" {
                    self.list(c, depth.saturating_add(1), out)?;
                    continue;
                }
                if c.name != "p" && c.name != "h" {
                    continue;
                }
                // The label goes on the item's first paragraph only
                let label = first.then(|| {
                    if numbered {
                        format!("{}.", k.saturating_add(1))
                    } else {
                        if depth % 2 == 1 { "◦" } else { "•" }.to_owned()
                    }
                });
                out.push(self.paragraph(c, Some(Item { depth, label }))?);
                first = false;
            }
        }
        Ok(())
    }

    /// A table; covered cells belong to a span and are not cells of their own.
    fn table(&mut self, node: &XNode, depth: u32) -> Result<Block, EngineError> {
        // Rows directly under the table and in its groups
        let mut rows = kids(Some(node), Some("table-row"));
        for group in ["table-header-rows", "table-rows"] {
            for holder in kids(Some(node), Some(group)) {
                rows.extend(kids(Some(holder), Some("table-row")));
            }
        }
        // Span of a cell, at least one
        let span = |cell: &XNode| {
            let span = cell.attr("number-columns-spanned").map_or(1.0, js::to_number);
            if span.is_nan() { 1 } else { span.clamp(1.0, MAX_SPAN) as usize }
        };
        // The column count is the widest row, spans included
        let cells: Vec<_> = rows.iter().map(|r| kids(Some(r), Some("table-cell"))).collect();
        let width = |row: &Vec<&XNode>| row.iter().map(|c| span(c)).fold(0_usize, usize::saturating_add);
        let columns = cells.iter().map(width).max().unwrap_or(0).clamp(1, MAX_COLUMNS);
        // Cells hold blocks of their own
        let mut out = Vec::with_capacity(cells.len());
        for row in &cells {
            let mut read = Vec::with_capacity(row.len());
            for cell in row {
                let mut blocks = Vec::new();
                // Columns share the text width
                if depth < MAX_TABLE_DEPTH {
                    self.blocks(cell, depth.saturating_add(1), &mut blocks)?;
                }
                read.push(TableCell { span: span(cell), blocks, borders: true, ..TableCell::default() });
            }
            out.push(TableRow { cells: read, ..TableRow::default() });
        }
        let grid = vec![468.0 / columns as f64; columns];
        Ok(Block::Table(Table { grid, rows: out, borders: true, ..Table::default() }))
    }
}

/// Page size and margins from the first page layout.
fn page_of(styles: Option<&XNode>) -> SectionProps {
    // The first page layout of the styles
    let layouts = kids(kid(styles, "automatic-styles"), Some("page-layout"));
    let layout = kid(layouts.first().copied(), "page-layout-properties");
    let length = |name: &str, or: f64| attr(layout, name).and_then(|v| odf_length(v, 11.0)).unwrap_or(or);
    SectionProps {
        w: length("page-width", 612.0),
        // Letter with one-inch margins when absent
        h: length("page-height", 792.0),
        top: length("margin-top", 72.0),
        bottom: length("margin-bottom", 72.0),
        left: length("margin-left", 72.0),
        right: length("margin-right", 72.0),
        ..SectionProps::default()
    }
}

/// Reads an `.odt` package.
///
/// # Errors
/// `CorruptDocument` without its content, and the package's own errors.
pub fn read_odt(pkg: &mut OpcPackage) -> Result<WordModel, EngineError> {
    // Content is required, styles are optional
    let missing = || EngineError::CorruptDocument { reason: "missing content.xml".into() };
    let content = pkg.xml("content.xml")?.ok_or_else(missing)?;
    let body = kid(kid(Some(&content), "body"), "text").ok_or_else(missing)?;
    let styles_xml = pkg.xml("styles.xml")?;
    let mut styles = HashMap::new();
    let styles_xml = styles_xml.as_deref();
    // Common and automatic styles by name
    let roots =
        [kid(styles_xml, "styles"), kid(styles_xml, "automatic-styles"), kid(Some(&content), "automatic-styles")];
    for root in roots {
        for style in kids(root, Some("style")) {
            if let Some(name) = style.attr("name").filter(|n| !n.is_empty()) {
                styles.insert(name.to_owned(), OdfStyle::read(style));
            }
        }
    }
    let base = RunStyle { font: "Liberation Serif".to_owned(), size: 12.0, ..RunStyle::default() };
    let mut reader = Reader { pkg, styles, base, fonts: Vec::new(), named: HashSet::new(), pictures: 0 };
    let mut blocks = Vec::new();
    // The body as blocks
    reader.blocks(body, 0, &mut blocks)?;
    let (fonts, pictures) = (reader.fonts, reader.pictures);
    let meta_xml = pkg.xml("meta.xml")?;
    let meta = kid(meta_xml.as_deref(), "meta");
    let named = |name: &str| Some(text_of(kid(meta, name))).filter(|t| !t.is_empty());
    Ok(WordModel {
        // Title and author from the metadata
        blocks,
        final_section: page_of(styles_xml),
        title: named("title"),
        author: named("initial-creator").or_else(|| named("creator")),
        warnings: (pictures > 0).then_some((WarningCode::ImageSkipped, pictures)).into_iter().collect(),
        fonts,
        source_format: "odt".to_owned(),
        ..WordModel::default()
    })
}
