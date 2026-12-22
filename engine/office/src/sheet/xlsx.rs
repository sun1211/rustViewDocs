//! `.xlsx` and `.xlsm` (`$SRC` `sheet/xlsx.ts`): workbook, shared strings, styles, sheets, comments and links.
//! Rows and shared strings are read while their part is parsed; a sheet is parsed when it is first used.

use std::collections::HashMap;

use vd_contracts::{
    BorderEdge, Borders, CellAlign, CfLook, EngineError, Freeze, SheetComment, SheetLink, SheetSummary, SheetTable,
    SheetVisibility, SparklineKind, StyleRecord, WarningCode,
};
use vd_doc_rules::a1::{MAX_COLS, MAX_ROWS, parse_a1, parse_range_ref};
use vd_doc_rules::find::is_js_space;
use vd_engine_base::color::{apply_tint, hex6};
use vd_engine_base::js;
use vd_engine_base::package::opc::{OpcPackage, Relationship, mime_for_part};
use vd_engine_base::package::xml::{XNode, XmlLimits, attr, kid, kids, num_attr, on_off, parse_xml, path, text_of};

use super::cf::{CfKind, CfRule, DEFAULT_BAR, DEFAULT_ICONS, Threshold};
use super::formula::ast::{Node, parse_formula, print_node, shift_node};
use super::formula::dates::{days_from_civil, parse_iso};
use super::model::{
    Anchor, AnchorPoint, Cell, Drawn, DrawnKind, Level, MAX_MERGES, MAX_SHEETS, Raw, Rng, Sheet, SheetModel,
    SheetSource, Spark, Workbook, base_font,
};
use super::numfmt::builtin_format;
use super::shapes::{MAX_SHAPES_PER_SHEET, picture_needs_drawing, picture_relation, read_shapes, theme_from_colors};

/// The legacy 64-colour palette of indexed colours.
pub const INDEXED: [&str; 64] = [
    "000000", "FFFFFF", "FF0000", "00FF00", "0000FF", "FFFF00", "FF00FF", "00FFFF", "000000", "FFFFFF", "FF0000",
    "00FF00", "0000FF", "FFFF00", "FF00FF", "00FFFF", "800000", "008000", "000080", "808000", "800080", "008080",
    "C0C0C0", "808080", "9999FF", "993366", "FFFFCC", "CCFFFF", "660066", "FF8080", "0066CC", "CCCCFF", "000080",
    "FF00FF", "FFFF00", "00FFFF", "800080", "800000", "008080", "0000FF", "00CCFF", "CCFFFF", "CCFFCC", "FFFF99",
    "99CCFF", "FF99CC", "CC99FF", "FFCC99", "3366FF", "33CCCC", "99CC00", "FFCC00", "FF9900", "FF6600", "666699",
    "969696", "003366", "339966", "003300", "333300", "993300", "993366", "333399", "333333",
];
/// Office's theme colours in scheme order: dk1, lt1, dk2, lt2, accent1–6, hlink, folHlink.
const DEFAULT_THEME: [&str; 12] = [
    "FFFFFF", "000000", "E7E6E6", "44546A", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47", "0563C1",
    "954F72",
];
const PX_PER_CHAR: f64 = 7.0;
/// Columns materialised for one `col` range: a range to the end of the sheet would make thousands of entries.
const MAX_COLUMN_RUN: i64 = 2048;
/// Text that expanding shared formulas may add to one sheet: a small file cannot be made to fill memory.
const MAX_SHARED_TEXT: usize = 64 * 1024 * 1024;
/// The colour of sparklines that name none.
const DEFAULT_SPARK: &str = "#376092";
/// Sparklines kept per sheet: each may show 512 values, so a small file cannot be made to fill memory.
const MAX_SPARKLINES: usize = 10_000;
/// A picture of this size or more is not shown.
const MAX_PICTURE_BYTES: usize = 32 * 1024 * 1024;
/// How much of a sheet part is read to find its tab colour.
const TAB_COLOR_HEAD: usize = 8192;
/// Sheets with no grid to show.
const GRIDLESS: [&str; 3] = ["chartsheet", "dialogsheet", "macrosheet"];

fn corrupt(reason: &str) -> EngineError {
    EngineError::CorruptDocument { reason: reason.into() }
}

fn lower_hex(value: &str) -> String {
    format!("#{}", value.to_ascii_lowercase())
}

/// The theme's colours; missing slots get Office's.
#[must_use]
pub fn theme_colors(theme: Option<&XNode>) -> Vec<String> {
    let Some(scheme) = path(theme, &["themeElements", "clrScheme"]) else {
        return DEFAULT_THEME.iter().map(|c| lower_hex(c)).collect();
    };
    let slots = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink",
        "folHlink",
    ];
    let color = |(i, slot): (usize, &&str)| {
        // Each slot holds a hex colour or a system colour with its last value
        let element = kid(Some(scheme), slot).and_then(|c| c.elements().next());
        // A system colour names itself in `val`, so its last value is not looked at, as v1.0
        let value = element.and_then(|e| hex6(e.attr("val").or_else(|| e.attr("lastClr"))));
        // The stand-in for dk1 is black and for lt1 white
        let fallback = match i {
            0 => 1,
            1 => 0,
            other => other,
        };
        value.unwrap_or_else(|| lower_hex(DEFAULT_THEME.get(fallback).copied().unwrap_or("000000")))
    };
    // Slots are read in scheme order
    slots.iter().enumerate().map(color).collect()
}

/// A whole number that indexes a list.
fn index(value: Option<f64>) -> Option<usize> {
    value.filter(|v| v.fract() == 0.0 && *v >= 0.0 && *v <= f64::from(u32::MAX)).map(|v| v as usize)
}

/// A colour element: explicit ARGB, theme index with tint, or palette index.
fn color_of(node: Option<&XNode>, theme: &[String]) -> Option<String> {
    let node = node?;
    if let Some(rgb) = node.attr("rgb").filter(|v| !v.is_empty()) {
        // Eight digits start with the alpha
        let rgb = if js::utf16_len(rgb) == 8 { js::slice(rgb, 2, None) } else { rgb.to_owned() };
        return hex6(Some(&rgb));
    }
    if let Some(slot) = num_attr(Some(node), "theme") {
        // Excel's order swaps the first two pairs of the scheme: 0 is lt1, 1 is dk1
        let order = [1, 0, 3, 2, 4, 5, 6, 7, 8, 9, 10, 11];
        let at = index(Some(slot)).and_then(|i| order.get(i)).copied().unwrap_or(0);
        let base = theme.get(at).map_or("#000000", String::as_str);
        return Some(apply_tint(base, num_attr(Some(node), "tint").unwrap_or(0.0)));
    }
    let palette = num_attr(Some(node), "indexed")?;
    // 64 and 65 are the system foreground and background
    if palette == 64.0 {
        return Some("#000000".to_owned());
    }
    if palette == 65.0 {
        return Some("#ffffff".to_owned());
    }
    hex6(index(Some(palette)).and_then(|i| INDEXED.get(i)).copied())
}

/// `<x val="0"/>` is off; the element without a value is on.
fn flag(node: Option<&XNode>) -> bool {
    vd_engine_base::package::xml::on_off(node).unwrap_or(false)
}

/// The cell formats of `styles.xml`.
#[must_use]
pub fn parse_styles(sheet: Option<&XNode>, theme: &[String]) -> Vec<StyleRecord> {
    let list = |group: &str, item: &str| kids(kid(sheet, group), Some(item));
    // Custom number formats; the built-in ids come from the table
    let mut formats = HashMap::new();
    for node in list("numFmts", "numFmt") {
        if let Some(id) = index(num_attr(Some(node), "numFmtId")) {
            formats.insert(id, node.attr("formatCode").unwrap_or("General").to_owned());
        }
    }
    // Fonts, fills and borders are shared tables that cell formats point into
    let fonts: Vec<_> = list("fonts", "font")
        .iter()
        .map(|f| {
            let child = |name| kid(Some(f), name);
            let mut font = base_font();
            if let Some(name) = child("name").and_then(|n| n.attr("val")) {
                font.name = name.to_owned();
            }
            font.size = num_attr(child("sz"), "val").unwrap_or(11.0);
            (font.bold, font.italic, font.strike) = (flag(child("b")), flag(child("i")), flag(child("strike")));
            if let Some(u) = child("u") {
                font.underline = u.attr("val").unwrap_or("single").to_owned();
            }
            font.color = color_of(child("color"), theme).unwrap_or_else(|| "#000000".to_owned());
            font
        })
        .collect();
    // Only pattern fills other than "none" are drawn
    let fills: Vec<Option<String>> = list("fills", "fill")
        .iter()
        .map(|f| {
            let pattern = kid(Some(f), "patternFill")?;
            pattern.attr("patternType").filter(|t| !t.is_empty() && *t != "none")?;
            Some(color_of(kid(Some(pattern), "fgColor"), theme).unwrap_or_else(|| "#d9d9d9".to_owned()))
        })
        .collect();
    // A border edge exists only with a style; its colour defaults to black
    let borders: Vec<Borders> = list("borders", "border")
        .iter()
        .map(|b| {
            let edge = |side| {
                let edge = kid(Some(b), side)?;
                let style = edge.attr("style").filter(|s| !s.is_empty())?.to_owned();
                let color = color_of(kid(Some(edge), "color"), theme).unwrap_or_else(|| "#000000".to_owned());
                Some(BorderEdge { style, color })
            };
            Borders { left: edge("left"), right: edge("right"), top: edge("top"), bottom: edge("bottom") }
        })
        .collect();
    // A file without cell formats still has the default one
    let empty = XNode::default();
    // Each cell format combines the shared tables
    let mut formats_of = list("cellXfs", "xf");
    if formats_of.is_empty() {
        formats_of.push(&empty);
    }
    formats_of
        .iter()
        .map(|xf| {
            let at = |name| index(num_attr(Some(xf), name).or(Some(0.0)));
            let align = kid(Some(xf), "alignment");
            // Alignment with Excel's defaults
            let text = |name, fallback: &str| align.and_then(|a| a.attr(name)).unwrap_or(fallback).to_owned();
            let on = |name| align.and_then(|a| a.attr(name)) == Some("1");
            let id = at("numFmtId").unwrap_or(0);
            // An index past a table gives the default entry
            let builtin = || u32::try_from(id).ok().and_then(builtin_format).map(str::to_owned);
            StyleRecord {
                font: at("fontId").and_then(|i| fonts.get(i)).cloned().unwrap_or_else(base_font),
                fill: at("fillId").and_then(|i| fills.get(i)).cloned().flatten(),
                borders: at("borderId").and_then(|i| borders.get(i)).cloned().unwrap_or_default(),
                align: CellAlign {
                    h: text("horizontal", "general"),
                    v: text("vertical", "bottom"),
                    wrap: on("wrapText"),
                    shrink: on("shrinkToFit"),
                    indent: num_attr(align, "indent").unwrap_or(0.0),
                    rotation: num_attr(align, "textRotation").unwrap_or(0.0),
                },
                // A custom format wins over the built-in one
                num_fmt: formats.get(&id).cloned().or_else(builtin).unwrap_or_else(|| "General".to_owned()),
            }
        })
        .collect()
}

/// One shared string: its plain text, or its rich runs joined. Phonetic runs are annotations and are not shown.
fn string_item(item: &XNode) -> String {
    // Plain text wins over runs
    match kid(Some(item), "t") {
        Some(text) => text_of(Some(text)),
        None => kids(Some(item), Some("r")).iter().map(|r| text_of(kid(Some(r), "t"))).collect(),
    }
}

/// The shared strings, each turned into text as soon as it is parsed.
fn shared_strings(pkg: &mut OpcPackage, part: &str) -> Result<Vec<String>, EngineError> {
    // The items are the children of the root
    let mut out = Vec::new();
    // Returning nothing drops the element from the tree
    pkg.xml_streamed(part, &mut |node, depth, _| {
        if depth == 1 && node.name == "si" {
            out.push(string_item(&node));
            return None;
        }
        Some(node)
    })?;
    Ok(out)
}

fn px_of_chars(width: f64) -> f64 {
    js::round(width * PX_PER_CHAR)
}

fn px_of_points(points: f64) -> f64 {
    points * 96.0 / 72.0
}

/// A range written as "A1:C20" or one cell.
fn range_of(text: &str) -> Option<Rng> {
    let r = parse_range_ref(text)?;
    Some(Rng { r0: r.first_row, c0: r.first_col, r1: r.last_row, c1: r.last_col })
}

/// The first cell of a reference.
fn anchor_of(text: Option<&str>) -> Option<(u32, u32)> {
    parse_a1(text?.split(':').next()?)
}

/// What reading the rows of one sheet keeps between them.
struct Rows<'a> {
    model: SheetModel,
    strings: &'a [String],
    date1904: bool,
    /// Shared formulas: the master's tree and position per index.
    shared: HashMap<String, (Node, i64, i64)>,
    expanded: usize,
    cursor: i64,
}

impl Rows<'_> {
    /// One `row` element: its height and visibility, and its cells.
    fn read(&mut self, row: &XNode) {
        // Row numbers count from 1 in the file; a row without one follows the last
        let r = num_attr(Some(row), "r").map_or(self.cursor.saturating_add(1), |n| (n - 1.0).floor() as i64);
        self.cursor = r;
        let Some(r) = u32::try_from(r).ok().filter(|r| *r < MAX_ROWS) else { return };
        // Only explicit heights are stored
        if let Some(height) = num_attr(Some(row), "ht").filter(|_| row.attr("customHeight") != Some("0")) {
            self.model.row_heights.insert(r, px_of_points(height));
        }
        if row.attr("hidden") == Some("1") {
            self.model.hidden_rows.insert(r);
        }
        // Grouping applies to a row without cells too
        if let Some(level) = level_of(row) {
            self.model.row_levels.insert(r, level);
        }
        let mut cursor: Option<u32> = None;
        for cell in kids(Some(row), Some("c")) {
            // A cell without an address follows the one before it
            let col = cell
                .attr("r")
                .and_then(parse_a1)
                .map_or_else(|| cursor.map_or(0, |c| c.saturating_add(1)), |(_, col)| col);
            cursor = Some(col);
            if col >= MAX_COLS {
                continue;
            }
            let raw = self.value(cell);
            let style = index(num_attr(Some(cell), "s")).and_then(|s| u32::try_from(s).ok()).unwrap_or(0);
            let formula = self.formula(cell, i64::from(r), i64::from(col));
            self.model.set(r, col, Cell { raw, style, formula, display: None, spilled: false });
        }
    }

    /// The value by cell type: s shared string, str formula text, inlineStr, b, e, d ISO date, n number.
    fn value(&self, cell: &XNode) -> Raw {
        // A cell without a type is a number
        let kind = cell.attr("t").unwrap_or("n");
        let v = kid(Some(cell), "v").map(|v| text_of(Some(v)));
        if kind == "inlineStr" {
            return Raw::Text(text_of(kid(Some(cell), "is")));
        }
        // No value element: an empty cell, perhaps styled
        let Some(v) = v else { return Raw::Blank };
        match kind {
            // A bad index shows nothing
            "s" => {
                let at = index(Some(js::to_number(&v)));
                Raw::Text(at.and_then(|i| self.strings.get(i)).cloned().unwrap_or_default())
            }
            "str" => Raw::Text(v),
            "b" => Raw::Bool(v == "1"),
            "e" => Raw::Error(v),
            // A date becomes its serial number, so that it formats like other dates
            "d" => parse_iso(&v).map_or(Raw::Text(v), |ms| {
                let epoch = if self.date1904 { days_from_civil(1904, 1, 1) } else { days_from_civil(1899, 12, 30) };
                Raw::Number((ms as f64 - epoch as f64 * 86_400_000.0) / 86_400_000.0)
            }),
            _ if v.is_empty() => Raw::Blank,
            _ => {
                let number = js::to_number(&v);
                if number.is_finite() { Raw::Number(number) } else { Raw::Text(v) }
            }
        }
    }

    /// The formula text. The master of a shared formula holds the text; the others get a moved copy.
    fn formula(&mut self, cell: &XNode, r: i64, c: i64) -> Option<String> {
        // Most cells have none
        let f = kid(Some(cell), "f")?;
        let text = Some(text_of(Some(f))).filter(|t| !t.is_empty());
        if f.attr("t") != Some("shared") {
            return text;
        }
        let group = f.attr("si").unwrap_or("");
        if let Some(text) = text {
            // A master that cannot be parsed keeps its own text only
            if let Ok(tree) = parse_formula(&text) {
                self.shared.insert(group.to_owned(), (tree, r, c));
            }
            return Some(text);
        }
        // Past the budget the cells keep their values only
        if self.expanded >= MAX_SHARED_TEXT {
            return None;
        }
        let (tree, mr, mc) = self.shared.get(group)?;
        let moved = print_node(&shift_node(tree, r.saturating_sub(*mr), c.saturating_sub(*mc)));
        self.expanded = self.expanded.saturating_add(moved.len());
        Some(moved)
    }
}

/// Parses a worksheet part. Each row of the first `sheetData` is read and dropped as soon as it closes, so a huge
/// sheet never exists as a tree; the rest is kept and read afterwards.
fn read_sheet(pkg: &mut OpcPackage, part: &str, shared: &Shared) -> Result<SheetModel, EngineError> {
    let (model, strings) = (SheetModel::default(), shared.strings.as_slice());
    let mut rows = Rows { model, strings, date1904: shared.date1904, shared: HashMap::new(), expanded: 0, cursor: -1 };
    // Later `sheetData` elements are not rows of this sheet
    let mut finished = false;
    // Chart and dialog sheets have another root and no grid
    let tree = pkg.xml_streamed(part, &mut |node, depth, parent| {
        if depth == 1 && node.name == "sheetData" {
            finished = true;
        } else if depth == 2 && node.name == "row" && parent == "sheetData" && !finished {
            rows.read(&node);
            return None;
        }
        Some(node)
    })?;
    let tree = tree.filter(|t| t.name == "worksheet").ok_or_else(|| corrupt("not a worksheet"))?;
    // What surrounds the rows is read from the small tree
    let mut model = rows.model;
    read_settings(&tree, &mut model);
    model.cf = read_rules(&tree, &shared.looks, &shared.theme);
    model.auto_filter = kid(Some(&tree), "autoFilter").and_then(|f| range_of(f.attr("ref")?));
    model.sparks = read_sparklines(&tree, &shared.theme);
    read_relations(pkg, part, &tree, &mut model)?;
    read_objects(pkg, part, &shared.theme, &mut model)?;
    model.cover_merges();
    Ok(model)
}

/// Default sizes, view settings, column widths and merges.
fn read_settings(tree: &XNode, model: &mut SheetModel) {
    // Defaults: 15 pt rows
    let format = kid(Some(tree), "sheetFormatPr");
    model.default_row_h = px_of_points(num_attr(format, "defaultRowHeight").unwrap_or(15.0));
    // Excel rounds the base width plus 5 px of padding up to a multiple of 8 px: 8 characters are 64 px
    model.default_col_w = num_attr(format, "defaultColWidth").map_or_else(
        || ((num_attr(format, "baseColWidth").unwrap_or(8.0) * PX_PER_CHAR + 5.0) / 8.0).ceil() * 8.0,
        px_of_chars,
    );
    if let Some(view) = path(Some(tree), &["sheetViews", "sheetView"]) {
        model.show_gridlines = view.attr("showGridLines") != Some("0");
        model.show_headings = view.attr("showRowColHeaders") != Some("0");
        model.rtl = view.attr("rightToLeft") == Some("1");
        model.zoom = num_attr(Some(view), "zoomScale").unwrap_or(100.0) / 100.0;
        // Only frozen panes matter to a viewer
        if let Some(pane) = kid(Some(view), "pane").filter(|p| p.attr("state") == Some("frozen")) {
            let split = |name, max: u32| num_attr(Some(pane), name).unwrap_or(0.0).clamp(0.0, f64::from(max)) as u32;
            let (rows, cols) = (split("ySplit", MAX_ROWS), split("xSplit", MAX_COLS));
            if rows > 0 || cols > 0 {
                model.freeze = Some(Freeze { rows, cols });
            }
        }
    }
    // A column definition covers a range with one width
    for col in kids(kid(Some(tree), "cols"), Some("col")) {
        let bound = |name| (num_attr(Some(col), name).unwrap_or(1.0) - 1.0).floor() as i64;
        let (min, max) = (bound("min"), bound("max").min(i64::from(MAX_COLS).saturating_sub(1)));
        let (width, level) = (num_attr(Some(col), "width"), level_of(col));
        for c in min..=max.min(min.saturating_add(MAX_COLUMN_RUN - 1)) {
            let Ok(c) = u32::try_from(c) else { continue };
            if let Some(w) = width {
                model.col_widths.insert(c, px_of_chars(w));
            }
            if col.attr("hidden") == Some("1") {
                model.hidden_cols.insert(c);
            }
            if let Some(level) = level {
                model.col_levels.insert(c, level);
            }
        }
        // A range to the end of the sheet sets the default for the columns not materialised
        if let Some(w) = width.filter(|_| max.saturating_sub(min) >= MAX_COLUMN_RUN && min <= 0) {
            model.default_col_w = px_of_chars(w);
        }
    }
    // Single cells are not merges; the count is capped
    for merge in kids(kid(Some(tree), "mergeCells"), Some("mergeCell")) {
        let range = range_of(merge.attr("ref").unwrap_or(""));
        if let Some(range) = range.filter(|r| r.r1 > r.r0 || r.c1 > r.c0) {
            model.merges.push(range);
        }
        if model.merges.len() > MAX_MERGES {
            break;
        }
    }
}

fn relation_id(node: &XNode) -> Option<&str> {
    node.attr("r:id").or_else(|| node.attr("id"))
}

/// Hyperlinks and comments, which need the sheet's relationships.
fn read_relations(pkg: &mut OpcPackage, part: &str, tree: &XNode, model: &mut SheetModel) -> Result<(), EngineError> {
    let rels = pkg.rels(part)?;
    for link in kids(kid(Some(tree), "hyperlinks"), Some("hyperlink")) {
        let Some((row, col)) = anchor_of(link.attr("ref")) else { continue };
        let tooltip = link.attr("tooltip").filter(|t| !t.is_empty()).map(str::to_owned);
        let rel = relation_id(link).and_then(|id| rels.iter().find(|r| r.id == id));
        // An external link names its target in the relationship, an internal one in `location`
        let (target, internal) = match (rel.filter(|r| r.external), link.attr("location").filter(|l| !l.is_empty())) {
            (Some(rel), _) => (rel.target.clone(), false),
            (None, Some(location)) => (location.to_owned(), true),
            (None, None) => continue,
        };
        // Targets are only shown, never followed here
        model.links.push(SheetLink { row, col, target, internal, tooltip });
    }
    let Some(comments) = rels.iter().find(|r| r.kind == "comments") else { return Ok(()) };
    let Some(root) = pkg.xml(&comments.target)? else { return Ok(()) };
    let authors: Vec<String> =
        kids(kid(Some(&root), "authors"), Some("author")).iter().map(|a| text_of(Some(a))).collect();
    // A comment without a valid cell is left out
    for comment in kids(kid(Some(&root), "commentList"), Some("comment")) {
        let Some((row, col)) = comment.attr("ref").and_then(parse_a1) else { continue };
        let author = index(num_attr(Some(comment), "authorId")).and_then(|i| authors.get(i));
        let author = author.filter(|a| !a.is_empty()).cloned();
        model.comments.push(SheetComment { row, col, author, text: text_of(kid(Some(comment), "text")) });
    }
    Ok(())
}

/// The outline level of a row or column; `None` when it is in no group.
fn level_of(node: &XNode) -> Option<Level> {
    let level = num_attr(Some(node), "outlineLevel").unwrap_or(0.0);
    let collapsed = node.attr("collapsed") == Some("1");
    (level > 0.0 || collapsed).then_some(Level { level: level.max(0.0) as u32, collapsed })
}

/// The differential formats that conditional formats apply.
fn parse_looks(sheet: Option<&XNode>, theme: &[String]) -> Vec<CfLook> {
    // A pattern's background is what a solid fill shows; some writers state only the foreground
    let look = |dxf: &&XNode| {
        let (fill, font) = (path(Some(dxf), &["fill", "patternFill"]), kid(Some(dxf), "font"));
        CfLook {
            fill: color_of(kid(fill, "bgColor"), theme).or_else(|| color_of(kid(fill, "fgColor"), theme)),
            font_color: color_of(kid(font, "color"), theme),
            bold: on_off(kid(font, "b")),
            italic: on_off(kid(font, "i")),
            ..CfLook::default()
        }
    };
    // Rules refer to them by position
    kids(kid(sheet, "dxfs"), Some("dxf")).iter().map(look).collect()
}

/// Defined names in small letters; one of a single sheet is stored as `sheet!name`.
fn read_names(wb: &XNode, sheets: &[Sheet]) -> HashMap<String, String> {
    let mut names = HashMap::new();
    for node in kids(kid(Some(wb), "definedNames"), Some("definedName")) {
        let Some(name) = node.attr("name").filter(|n| !n.is_empty()) else { continue };
        // The scope is an index into the list of sheets
        let scope = index(num_attr(Some(node), "localSheetId")).and_then(|i| sheets.get(i));
        let key = scope.map_or_else(|| name.to_owned(), |s| format!("{}!{name}", s.summary.name));
        // A later one of the same name wins
        names.insert(key.to_lowercase(), text_of(Some(node)));
    }
    names
}

/// The conditional formats of a sheet, by priority.
fn read_rules(tree: &XNode, looks: &[CfLook], theme: &[String]) -> Vec<CfRule> {
    let mut rules = Vec::new();
    // Each block applies its rules to a list of ranges
    for block in kids(Some(tree), Some("conditionalFormatting")) {
        let listed = block.attr("sqref").unwrap_or("").split(is_js_space).filter(|r| !r.is_empty());
        let ranges: Vec<Rng> = listed.filter_map(range_of).collect();
        for node in kids(Some(block), Some("cfRule")) {
            let look = index(num_attr(Some(node), "dxfId")).and_then(|i| looks.get(i)).cloned();
            rules.push(CfRule { ranges: ranges.clone(), look, ..read_rule(node, theme) });
        }
    }
    // Rules of one priority keep their order
    rules.sort_by(|a, b| a.priority.total_cmp(&b.priority));
    rules
}

/// One rule, without its ranges and look.
fn read_rule(node: &XNode, theme: &[String]) -> CfRule {
    let kind = node.attr("type").unwrap_or("");
    let text = |name| node.attr(name).unwrap_or("").to_owned();
    // The element of a scale, bar or icon set is named like the type
    let part = kid(Some(node), kind);
    let threshold = |t: &&XNode| Threshold {
        kind: t.attr("type").unwrap_or("min").to_owned(),
        value: t.attr("val").map(str::to_owned),
        gte: t.attr("gte") != Some("0"),
    };
    let color = |c: &XNode| color_of(Some(c), theme);
    // What most rules have in common
    let mut rule = CfRule {
        priority: num_attr(Some(node), "priority").unwrap_or(1_000_000.0),
        formulas: kids(Some(node), Some("formula")).iter().map(|f| text_of(Some(f))).collect(),
        operator: text("operator"),
        text: text("text"),
        thresholds: kids(part, Some("cfvo")).iter().map(threshold).collect(),
        ..CfRule::default()
    };
    rule.kind = match kind {
        "cellIs" => CfKind::CellIs,
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
            // The type says how the text is compared
            kind.clone_into(&mut rule.operator);
            CfKind::Text
        }
        // The drawing kinds, with their colours and settings
        "colorScale" => {
            let colors = kids(part, Some("color")).into_iter();
            rule.colors = colors.map(|c| color(c).unwrap_or_else(|| "#ffffff".to_owned())).collect();
            CfKind::ColorScale
        }
        "dataBar" => {
            rule.bar_color = kid(part, "color").and_then(color).unwrap_or_else(|| DEFAULT_BAR.to_owned());
            rule.hide_value = attr(part, "showValue") == Some("0");
            CfKind::DataBar
        }
        "iconSet" => {
            attr(part, "iconSet").unwrap_or(DEFAULT_ICONS).clone_into(&mut rule.icon_set);
            rule.reverse = attr(part, "reverse") == Some("1");
            rule.hide_value = attr(part, "showValue") == Some("0");
            CfKind::IconSet
        }
        // Ranks: by number unless the share is asked for
        "top10" => {
            rule.rank = num_attr(Some(node), "rank").unwrap_or(10.0);
            rule.bottom = node.attr("bottom") == Some("1");
            rule.percent = node.attr("percent") == Some("1");
            CfKind::Top10
        }
        // Above unless switched off
        "aboveAverage" => {
            rule.below = node.attr("aboveAverage") == Some("0");
            CfKind::AboveAverage
        }
        // The rest carry no settings
        "duplicateValues" => CfKind::Duplicates,
        "uniqueValues" => CfKind::Uniques,
        "containsBlanks" => CfKind::Blanks,
        "notContainsBlanks" => CfKind::NotBlanks,
        "containsErrors" => CfKind::Errors,
        "notContainsErrors" => CfKind::NoErrors,
        "expression" => CfKind::Expression,
        _ => CfKind::Unsupported,
    };
    rule
}

/// The sparklines, which live in an extension of the sheet.
fn read_sparklines(tree: &XNode, theme: &[String]) -> Vec<Spark> {
    let mut out = Vec::new();
    // Walked with a stack, last child first, as in v1.0
    let mut stack: Vec<&XNode> = kid(Some(tree), "extLst").into_iter().collect();
    while let Some(node) = stack.pop() {
        if node.name != "sparklineGroup" {
            stack.extend(node.elements());
            continue;
        }
        // A group shares its kind and colour
        let kind = match node.attr("type") {
            Some("column") => SparklineKind::Column,
            Some("stacked") => SparklineKind::Winloss,
            _ => SparklineKind::Line,
        };
        let color = color_of(kid(Some(node), "colorSeries"), theme).unwrap_or_else(|| DEFAULT_SPARK.to_owned());
        for item in kids(kid(Some(node), "sparklines"), Some("sparkline")) {
            let source = text_of(kid(Some(item), "f"));
            // The range may name its sheet, in quotes
            let (sheet, range) = source.rsplit_once('!').map_or((None, source.as_str()), |(s, r)| (Some(s), r));
            let sheet = sheet.map(|s| {
                let open = s.strip_prefix('\'').unwrap_or(s);
                open.strip_suffix('\'').unwrap_or(open).replace("''", "'")
            });
            // It is drawn in the first cell of its range
            let at = anchor_of(Some(&text_of(kid(Some(item), "sqref"))));
            if let Some(((row, col), range)) = at.zip(range_of(range)).filter(|_| out.len() < MAX_SPARKLINES) {
                out.push(Spark { kind, color: color.clone(), row, col, sheet, range });
            }
        }
    }
    out
}

/// Drawings and tables, which are parts of their own.
fn read_objects(pkg: &mut OpcPackage, part: &str, theme: &[String], model: &mut SheetModel) -> Result<(), EngineError> {
    // A relationship to outside the package is never followed
    let rels = pkg.rels(part)?;
    if let Some(rel) = rels.iter().find(|r| r.kind == "drawing").filter(|r| !r.external) {
        model.drawings = read_drawing(pkg, &rel.target, theme)?;
    }
    // Tables are shown, not applied
    for rel in rels.iter().filter(|r| r.kind == "table" && !r.external) {
        let Some(table) = pkg.xml(&rel.target)? else { continue };
        // A table without a readable range is left out
        let Some(range) = table.attr("ref").and_then(parse_range_ref) else { continue };
        let style = attr(kid(Some(&table), "tableStyleInfo"), "name").filter(|s| !s.is_empty());
        model.tables.push(SheetTable {
            name: table.attr("displayName").or_else(|| table.attr("name")).unwrap_or("Table").to_owned(),
            range,
            header_row: table.attr("headerRowCount") != Some("0"),
            style: style.map(str::to_owned),
        });
    }
    Ok(())
}

fn anchor_point(node: &XNode) -> AnchorPoint {
    // What is no number places the object nowhere
    let number = |name| js::to_number(&text_of(kid(Some(node), name)));
    AnchorPoint { col: number("col"), row: number("row"), col_off: number("colOff"), row_off: number("rowOff") }
}

/// The objects of a drawing part. Nothing outside the package is read.
fn read_drawing(pkg: &mut OpcPackage, part: &str, colors: &[String]) -> Result<Vec<Drawn>, EngineError> {
    let Some(root) = pkg.xml(part)? else { return Ok(Vec::new()) };
    let rels = pkg.rels(part)?;
    let theme = theme_from_colors(colors);
    // All shapes of the part share one budget
    let mut budget = MAX_SHAPES_PER_SHEET;
    let mut out = Vec::new();
    let internal = |id: &str| rels.iter().find(|r| r.id == id).filter(|r| !r.external);
    // A damaged picture part ends the reading of the sheet, as in v1.0
    let mut damage = None;
    // An anchor may stand inside a choice between two forms: the first is taken, or the fallback without one
    let anchors = root.elements().flat_map(|node| match node.name.as_str() {
        "AlternateContent" => kids(kid(Some(node), "Choice").or_else(|| kid(Some(node), "Fallback")), None),
        _ => vec![node],
    });
    let kinds = ["twoCellAnchor", "oneCellAnchor", "absoluteAnchor"];
    for node in anchors.filter(|a| kinds.contains(&a.name.as_str())) {
        let pair = |name, x, y| {
            let part = kid(Some(node), name)?;
            Some([num_attr(Some(part), x).unwrap_or(0.0), num_attr(Some(part), y).unwrap_or(0.0)])
        };
        // Which of these an anchor has depends on its kind
        let anchor = Anchor {
            from: kid(Some(node), "from").map(anchor_point),
            to: kid(Some(node), "to").map(anchor_point),
            pos: pair("pos", "x", "y"),
            ext: pair("ext", "cx", "cy"),
        };
        let mut load = |id: &str| {
            let rel = internal(id)?;
            let mime = mime_for_part(&rel.target)?;
            let bytes = pkg.bytes(&rel.target).unwrap_or_else(|e| {
                damage = Some(e);
                None
            })?;
            (bytes.len() < MAX_PICTURE_BYTES).then_some((mime, bytes))
        };
        // A plain picture stays as it is; a turned or cropped one is drawn like a shape
        let picture = kid(Some(node), "pic").filter(|p| !picture_needs_drawing(p));
        // A chart is a part of its own
        let chart = path(Some(node), &["graphicFrame", "graphic", "graphicData", "chart"]);
        let kind = if let Some(picture) = picture {
            picture_relation(picture).and_then(load).map(|(mime, bytes)| DrawnKind::Image { mime, bytes })
        } else if let Some(chart) = chart {
            let rel = relation_id(chart).and_then(internal);
            rel.map(|r| pkg.xml(&r.target)).transpose()?.flatten().map(DrawnKind::Chart)
        } else {
            let shapes = read_shapes(node, &theme, &mut budget, &mut load);
            (!shapes.is_empty()).then_some(DrawnKind::Shapes(shapes))
        };
        out.extend(kind.map(|kind| Drawn { anchor, kind }));
    }
    damage.map_or(Ok(out), Err)
}

/// The first `sheetPr` element with content, or empty, in the head of a sheet part.
fn sheet_properties(head: &str) -> Option<&str> {
    let mut from = 0_usize;
    loop {
        let at = from.saturating_add(head.get(from..)?.find('<')?);
        let tag = head.get(at..)?;
        from = at.saturating_add(1);
        // The name may carry a prefix
        let name_end = tag.find(|c: char| c.is_whitespace() || c == '>' || c == '/' && !tag.starts_with("</"))?;
        let name = tag.get(1..name_end)?;
        if name.rsplit(':').next() != Some("sheetPr") || name.starts_with('/') {
            continue;
        }
        // An empty element ends with "/>"
        let close = tag.find('>')?;
        if tag.get(..close)?.ends_with('/') {
            return tag.get(..close.saturating_add(1));
        }
        // Otherwise it runs to its end tag
        let end = format!("</{name}>");
        let found = tag.find(&end)?;
        return tag.get(..found.saturating_add(end.len()));
    }
}

/// The tab colour, taken from the start of the part without parsing the sheet.
fn tab_color(pkg: &mut OpcPackage, part: &str, theme: &[String]) -> Option<String> {
    // A part that cannot be decoded has no colour; opening it reports the damage
    let head = pkg.text_head(part, TAB_COLOR_HEAD).ok()??;
    let fragment = format!("<w>{}</w>", sheet_properties(&head)?);
    let tree = parse_xml(&fragment, XmlLimits::default()).ok()?;
    color_of(path(Some(&tree), &["sheetPr", "tabColor"]), theme)
}

/// What the sheets still to be read need.
struct Source {
    pkg: OpcPackage,
    parts: Vec<String>,
    shared: Shared,
}

/// What all sheets of a workbook share.
struct Shared {
    strings: Vec<String>,
    date1904: bool,
    theme: Vec<String>,
    /// The formats that rules apply, by index.
    looks: Vec<CfLook>,
}

impl SheetSource for Source {
    fn load(&mut self, sheet: usize) -> Result<SheetModel, EngineError> {
        let part = self.parts.get(sheet).ok_or_else(|| corrupt("no such sheet"))?;
        read_sheet(&mut self.pkg, part, &self.shared)
    }
}

/// Reads an `.xlsx` package. The first sheet is parsed now, the others when first used.
///
/// # Errors
/// A damaged or missing workbook part, styles or shared strings; a workbook without sheets.
pub fn read_xlsx(mut pkg: OpcPackage) -> Result<Workbook, EngineError> {
    const WORKBOOK: &str = "xl/workbook.xml";
    let wb = pkg.xml(WORKBOOK)?.ok_or_else(|| corrupt("missing xl/workbook.xml"))?;
    let rels = pkg.rels(WORKBOOK)?;
    let target = |kind: &str| rels.iter().find(|r: &&Relationship| r.kind == kind).map(|r| r.target.clone());
    // Themed colours need the theme before the styles
    let theme_part = target("theme").unwrap_or_else(|| "xl/theme/theme1.xml".to_owned());
    let theme = theme_colors(pkg.xml(&theme_part)?.as_deref());
    // Shared strings are needed by every sheet
    let strings = match target("sharedStrings") {
        Some(part) => shared_strings(&mut pkg, &part)?,
        None => Vec::new(),
    };
    let styles_tree = match target("styles") {
        Some(part) => pkg.xml(&part)?,
        None => None,
    };
    let styles = parse_styles(styles_tree.as_deref(), &theme);
    let looks = parse_looks(styles_tree.as_deref(), &theme);
    // The date system is a workbook setting
    let date1904 = kid(Some(&wb), "workbookPr").and_then(|p| p.attr("date1904")) == Some("1");
    let (mut sheets, mut parts, mut skipped) = (Vec::new(), Vec::new(), 0_u32);
    // Sheets are listed now and parsed later
    for node in kids(kid(Some(&wb), "sheets"), Some("sheet")) {
        let rel = relation_id(node).and_then(|id| rels.iter().find(|r| r.id == id));
        // A sheet without a grid or without its part is left out, with a warning
        let rel = rel.filter(|r| !r.external && !GRIDLESS.contains(&r.kind.as_str()) && pkg.has(&r.target));
        let Some(rel) = rel.filter(|_| sheets.len() < MAX_SHEETS) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        let name = node.attr("name").map_or_else(|| format!("Sheet{}", sheets.len().saturating_add(1)), str::to_owned);
        let visibility = match node.attr("state") {
            Some("hidden") => SheetVisibility::Hidden,
            Some("veryHidden") => SheetVisibility::VeryHidden,
            _ => SheetVisibility::Visible,
        };
        let tab_color = tab_color(&mut pkg, &rel.target, &theme);
        sheets.push(Sheet::later(SheetSummary { name, visibility, tab_color }));
        parts.push(rel.target.clone());
    }
    // Nothing to show is damage
    if sheets.is_empty() {
        return Err(corrupt("workbook has no readable sheets"));
    }
    let mut book = Workbook::new("xlsx", sheets, styles);
    book.date1904 = date1904;
    book.names = read_names(&wb, &book.sheets);
    // Title and author come from the document properties
    let core = pkg.xml("docProps/core.xml")?;
    let property = |name| Some(text_of(kid(core.as_deref(), name))).filter(|t| !t.is_empty());
    (book.title, book.author) = (property("title"), property("creator"));
    for _ in 0..skipped {
        book.warn(WarningCode::SheetSkipped);
    }
    book.set_source(Box::new(Source { pkg, parts, shared: Shared { strings, date1904, theme, looks } }));
    // The first sheet is shown at once: parse it while the file is still opening
    let _ = book.model(0);
    Ok(book)
}
