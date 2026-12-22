//! The JSON form of `generate-layout.ts` as a Word model.

use std::sync::Arc;

use serde_json::Value;
use vd_contracts::{LinkRegion, LinkTarget, PaperTheme, RectPt, TextRun, WordMode, WordView};
use vd_engine_base::scene::{Crop, FontSpec, ItemKind, Paint, RectItem, SceneItem, TextItem};
use vd_engine_office::word::hyphenate::HyphenSettings;
use vd_engine_office::word::layout::{TextBody, VAnchor};
use vd_engine_office::word::model::*;

#[path = "../../../base/tests/common/scenes.rs"]
pub mod scenes;

fn f(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"))
}

fn of(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn b(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn small(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap()).unwrap()
}

/// Picks the variant named by a string.
fn named<T: Copy>(v: &Value, key: &str, all: &[(&str, T)]) -> Option<T> {
    let name = v.get(key)?.as_str()?;
    Some(all.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{key} {name}")).1)
}

/// The bytes of a test picture are its name.
pub fn picture(item: &Value) -> Arc<[u8]> {
    Arc::from(item["bytes"].as_str().unwrap().as_bytes())
}

// The paper theme does not change layout
pub fn view(v: &Value) -> WordView {
    // The three Word views
    let mode = named(v, "mode", &[("print", WordMode::Print), ("web", WordMode::Web), ("read", WordMode::Read)]);
    WordView {
        mode: mode.unwrap(),
        markup: b(v, "markup"),
        field_codes: b(v, "fieldCodes"),
        paper: PaperTheme::Light,
        // Only the web view has a width of its own
        web_width_pt: of(v, "webWidthPt"),
    }
}

// Field for field, absent meaning unset
fn style(v: &Value) -> RunStyle {
    use vd_engine_base::scene::UnderlineStyle as U;
    RunStyle {
        font: s(v, "font").unwrap(),
        size: f(v, "size"),
        bold: b(v, "bold"),
        italic: b(v, "italic"),
        underline: b(v, "underline"),
        strike: b(v, "strike"),
        caps: b(v, "caps"),
        color: s(v, "color"),
        highlight: s(v, "highlight"),
        // Named variants
        vert: named(v, "vert", &[("sup", VertAlign::Sup), ("sub", VertAlign::Sub)]),
        revision: named(v, "revision", &[("ins", Revision::Ins), ("del", Revision::Del)]),
        comment: v.get("comment").map(small),
        // The underline looks the generator uses
        underline_style: named(v, "underlineStyle", &[("double", U::Double), ("wavy", U::Wavy), ("words", U::Words)]),
        underline_color: s(v, "underlineColor"),
        // Hyphenation language and glyph geometry
        lang: s(v, "lang"),
        small_caps: b(v, "smallCaps"),
        spacing: of(v, "spacing"),
        scale: of(v, "scale"),
        raise: of(v, "raise"),
    }
}

fn line(v: &Value, key: &str) -> Option<BorderLine> {
    let v = v.get(key)?;
    let styles = [("double", BorderStyle::Double), ("dashed", BorderStyle::Dashed), ("dotted", BorderStyle::Dotted)];
    Some(BorderLine { color: s(v, "color").unwrap(), width: f(v, "width"), style: named(v, "style", &styles) })
}

fn align_h(v: &Value, key: &str) -> Option<AlignH> {
    named(v, key, &[("left", AlignH::Left), ("center", AlignH::Center), ("right", AlignH::Right)])
}

fn float(v: &Value) -> Option<FloatPos> {
    // Only floating objects carry a position
    let v = v.get("float")?;
    // The anchors by name
    let rel_h = [
        ("page", RelH::Page),
        ("margin", RelH::Margin),
        ("column", RelH::Column),
        ("paragraph", RelH::Paragraph),
        ("character", RelH::Character),
    ];
    let rel_v = [("page", RelV::Page), ("margin", RelV::Margin), ("paragraph", RelV::Paragraph), ("line", RelV::Line)];
    // Vertical alignments
    let align_v = [("top", AlignV::Top), ("center", AlignV::Center), ("bottom", AlignV::Bottom)];
    // Offsets, alignment and wrapping
    Some(FloatPos {
        rel_h: named(v, "relH", &rel_h).unwrap(),
        rel_v: named(v, "relV", &rel_v).unwrap(),
        x: f(v, "x"),
        y: f(v, "y"),
        align_h: align_h(v, "alignH"),
        align_v: named(v, "alignV", &align_v),
        behind: b(v, "behind"),
        wrap: v.get("wrap").map(|w| Wrap {
            left: f(w, "left"),
            right: f(w, "right"),
            top: f(w, "top"),
            bottom: f(w, "bottom"),
        }),
    })
}

/// The drawing of a test vector object, as the generator's.
fn drawing(w: f64, h: f64, label: String) -> VectorDraw {
    // A box and a label
    Arc::new(move |_, at| {
        let rect = RectItem { x: 0.0, y: 0.0, w, h, fill: Some(Paint::Color("#abcdef".into())), ..RectItem::default() };
        // The label shows which page it was drawn on
        let page = at.and_then(|a| a.page_text.clone()).unwrap_or_default();
        let text = TextItem {
            x: 2.0,
            y: h - 2.0,
            text: format!("{label}{page}"),
            font: FontSpec { family: "Calibri".into(), size: 9.0, bold: false, italic: false },
            color: "#000000".into(),
            width: 20.0,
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
        // One run and one link, so their transforms are compared
        let url = LinkTarget::Url { url: "https://example.org/v".into() };
        // The same geometry as the generator's
        VectorResult {
            items: vec![SceneItem::from(ItemKind::Rect(rect)), ItemKind::Text(text).into()],
            runs: vec![TextRun {
                rect: RectPt { x: 2.0, y: 0.0, w: 20.0, h },
                text: "ab".into(),
                edges_pt: vec![2.0, 12.0, 22.0],
                turn: None,
            }],
            links: vec![LinkRegion { rect: RectPt { x: 0.0, y: 0.0, w, h }, target: url }],
        }
    })
}

fn inline(v: &Value, styles: &[Arc<RunStyle>]) -> Inline {
    // Styles are shared by index, as the readers share them
    let style = || styles[v["style"].as_u64().unwrap() as usize].clone();
    let link = s(v, "link").map(Arc::from);
    let live = [("page", LiveField::Page), ("pages", LiveField::Pages)];
    // One arm per inline kind
    match v["t"].as_str().unwrap() {
        // Text keeps its link
        "text" => Inline::Text { text: s(v, "text").unwrap(), style: style(), link },
        "tab" => Inline::Tab { style: style() },
        "br" => {
            let kinds = [("line", BreakKind::Line), ("page", BreakKind::Page), ("column", BreakKind::Column)];
            Inline::Br { kind: named(v, "kind", &kinds).unwrap(), style: style() }
        }
        // Picture bytes are the picture's name
        "image" => Inline::Image(Picture {
            w: f(v, "w"),
            h: f(v, "h"),
            mime: "image/png".into(),
            bytes: Arc::from(s(v, "pic").unwrap().as_bytes()),
            link,
            float: float(v),
            crop: v.get("crop").map(|c| Crop { l: f(c, "l"), t: f(c, "t"), r: f(c, "r"), b: f(c, "b") }),
            flip_h: b(v, "flipH"),
            flip_v: b(v, "flipV"),
        }),
        // A fitted object is measured by its fit
        "vector" => {
            let fit =
                v.get("fit").map(|x| Fitted { w: f(x, "w"), h: f(x, "h"), dx: f(x, "dx"), descent: f(x, "descent") });
            let (w, h) = (f(v, "w"), f(v, "h"));
            let (dw, dh) = fit.map_or((w, h), |x| (x.w, x.h));
            Inline::Vector(VectorObject {
                w,
                h,
                draw: drawing(dw, dh, s(v, "label").unwrap()),
                link,
                float: float(v),
                fit: fit.map(|x| -> Fit { Arc::new(move |_| x) }),
                display: align_h(v, "display"),
            })
        }
        // Fields and note references
        "field-begin" => {
            Inline::FieldBegin { instr: s(v, "instr").unwrap(), live: named(v, "live", &live), style: style() }
        }
        "field-end" => Inline::FieldEnd,
        "noteref" => {
            let kinds = [("foot", NoteKind::Foot), ("end", NoteKind::End)];
            Inline::NoteRef { num: small(&v["num"]), kind: named(v, "kind", &kinds).unwrap(), style: style() }
        }
        // A horizontal rule
        "rule" => Inline::Rule {
            pct: f(v, "pct"),
            h: f(v, "h"),
            color: s(v, "color").unwrap(),
            align: align_h(v, "align").unwrap(),
        },
        other => panic!("inline {other}"),
    }
}

// Indents and spacing
fn props(v: &Value, styles: &[Arc<RunStyle>]) -> ParaProps {
    // Names of the enumerations
    let aligns =
        [("left", Align::Left), ("center", Align::Center), ("right", Align::Right), ("justify", Align::Justify)];
    // Tab stop alignments and leaders
    let tab_aligns = [
        ("left", TabAlign::Left),
        ("center", TabAlign::Center),
        ("right", TabAlign::Right),
        ("decimal", TabAlign::Decimal),
    ];
    let leaders = [
        ("none", Leader::None),
        ("dot", Leader::Dot),
        ("hyphen", Leader::Hyphen),
        ("underscore", Leader::Underscore),
        ("middleDot", Leader::MiddleDot),
    ];
    // What follows a list label
    let suffixes = [("tab", LabelSuffix::Tab), ("space", LabelSuffix::Space), ("nothing", LabelSuffix::Nothing)];
    ParaProps {
        align: named(v, "align", &aligns).unwrap(),
        left: f(v, "left"),
        right: f(v, "right"),
        first_line: f(v, "firstLine"),
        before: f(v, "before"),
        after: f(v, "after"),
        line_mul: f(v, "lineMul"),
        line_exact: of(v, "lineExact"),
        line_at_least: of(v, "lineAtLeast"),
        // Flow control
        keep_next: b(v, "keepNext"),
        keep_lines: b(v, "keepLines"),
        page_break_before: b(v, "pageBreakBefore"),
        widow_control: b(v, "widowControl"),
        // Decoration and labels
        shade: s(v, "shade"),
        heading: v.get("heading").map(small),
        label: s(v, "label"),
        // Tab stops in order
        tabs: list(v, "tabs")
            .iter()
            .map(|t| TabStop {
                pos: f(t, "pos"),
                align: named(t, "align", &tab_aligns).unwrap(),
                leader: named(t, "leader", &leaders).unwrap(),
            })
            .collect(),
        borders: v.get("borders").map(|x| ParaBorders {
            top: line(x, "top"),
            bottom: line(x, "bottom"),
            left: line(x, "left"),
            right: line(x, "right"),
            between: None,
        }),
        border_group: v.get("borderGroup").map(|g| BorderGroup { first: b(g, "first"), last: b(g, "last") }),
        // Direction, hyphenation and numbering
        label_style: v.get("labelStyle").map(|i| styles[i.as_u64().unwrap() as usize].clone()),
        label_suffix: named(v, "labelSuffix", &suffixes),
        suppress_line_numbers: b(v, "suppressLineNumbers"),
        snap_to_grid: v.get("snapToGrid") != Some(&Value::Bool(false)),
        no_hyphens: b(v, "noHyphens"),
        bidi: b(v, "bidi"),
        ..ParaProps::default()
    }
}

fn block(v: &Value, styles: &[Arc<RunStyle>]) -> Block {
    // A paragraph
    if v["t"] == "p" {
        return Block::Para(Para {
            props: props(&v["props"], styles),
            inlines: list(v, "inlines").iter().map(|i| inline(i, styles)).collect(),
            // Bookmarks and the section break it may carry
            bookmarks: list(v, "bookmarks").iter().map(|x| x.as_str().unwrap().to_owned()).collect(),
            section_end: v.get("sectionEnd").map(|x| Box::new(section(x, styles))),
        });
    }
    // Else a table: cells
    let cell = |c: &Value| TableCell {
        span: c["span"].as_u64().unwrap() as usize,
        vmerge: named(c, "vmerge", &[("restart", VMerge::Restart), ("cont", VMerge::Cont)]),
        shade: s(c, "shade"),
        blocks: list(c, "blocks").iter().map(|x| block(x, styles)).collect(),
        borders: b(c, "borders"),
        edges: c.get("edges").map(|e| CellEdges {
            top: line(e, "top"),
            bottom: line(e, "bottom"),
            left: line(e, "left"),
            right: line(e, "right"),
        }),
        margins: c.get("margins").map(|m| CellMargins { l: f(m, "l"), t: f(m, "t"), r: f(m, "r"), b: f(m, "b") }),
        v_align: named(c, "vAlign", &[("center", CellVAlign::Center), ("bottom", CellVAlign::Bottom)]),
    };
    // Rows
    let row = |r: &Value| TableRow {
        cells: list(r, "cells").iter().map(cell).collect(),
        header: b(r, "header"),
        cant_split: b(r, "cantSplit"),
        height: of(r, "height"),
        exact: b(r, "exact"),
    };
    // The table itself
    Block::Table(Table {
        grid: list(v, "grid").iter().map(|g| g.as_f64().unwrap()).collect(),
        rows: list(v, "rows").iter().map(row).collect(),
        borders: b(v, "borders"),
        indent: f(v, "indent"),
        align: named(v, "align", &[("center", TableAlign::Center), ("right", TableAlign::Right)]),
        float: None,
    })
}

fn blocks(v: &[Value], styles: &[Arc<RunStyle>]) -> Blocks {
    v.iter().map(|x| block(x, styles)).collect::<Vec<_>>().into()
}

// Page geometry
fn section(v: &Value, styles: &[Arc<RunStyle>]) -> SectionProps {
    // Headers and footers are block lists
    let part = |key: &str| v.get(key).map(|x| blocks(x.as_array().unwrap(), styles));
    let edge = |x: &Value, key: &str| {
        x.get(key).map(|e| PageBorderEdge { line: line(e, "line").unwrap(), space: f(e, "space") })
    };
    // Line number restarts
    let restarts = [("page", Restart::Page), ("section", Restart::Section), ("continuous", Restart::Continuous)];
    SectionProps {
        w: f(v, "w"),
        h: f(v, "h"),
        top: f(v, "top"),
        bottom: f(v, "bottom"),
        left: f(v, "left"),
        right: f(v, "right"),
        continuous: b(v, "continuous"),
        columns: Columns { count: small(&v["columns"]["count"]), space: f(&v["columns"], "space") },
        // The six variants
        header: part("header"),
        footer: part("footer"),
        first_header: part("firstHeader"),
        first_footer: part("firstFooter"),
        even_header: part("evenHeader"),
        even_footer: part("evenFooter"),
        title_pg: b(v, "titlePg"),
        header_dist: of(v, "headerDist"),
        footer_dist: of(v, "footerDist"),
        line_pitch: of(v, "linePitch"),
        page_start: v.get("pageStart").and_then(Value::as_i64),
        page_format: s(v, "pageFormat"),
        // Page decorations
        page_borders: v.get("pageBorders").map(|x| PageBorders {
            from_page: x["offsetFrom"] == "page",
            top: edge(x, "top"),
            bottom: edge(x, "bottom"),
            left: edge(x, "left"),
            right: edge(x, "right"),
        }),
        // Margin line numbers
        line_numbers: v.get("lineNumbers").map(|x| LineNumbering {
            start: x["start"].as_i64().unwrap(),
            count_by: x["countBy"].as_i64().unwrap(),
            distance: f(x, "distance"),
            restart: named(x, "restart", &restarts).unwrap(),
        }),
    }
}

// The document
pub fn model(v: &Value) -> WordModel {
    // One object per style index
    let styles: Vec<Arc<RunStyle>> = list(v, "styles").iter().map(|x| Arc::new(style(x))).collect();
    // Notes by number
    let notes =
        |key: &str| list(v, key).iter().map(|n| (small(&n[0]), blocks(n[1].as_array().unwrap(), &styles))).collect();
    WordModel {
        blocks: list(v, "blocks").iter().map(|x| block(x, &styles)).collect(),
        final_section: section(&v["finalSection"], &styles),
        footnotes: notes("footnotes"),
        endnotes: notes("endnotes"),
        comments: list(v, "comments")
            .iter()
            .map(|c| (small(&c[0]), Comment { author: s(&c[1], "author"), text: s(&c[1], "text").unwrap() }))
            .collect(),
        fonts: vec!["Calibri".into(), "Nothing Sans".into()],
        source_format: "docx".into(),
        // Document-wide settings
        watermark: v.get("watermark").map(|w| Watermark {
            text: s(w, "text").unwrap(),
            font: s(w, "font").unwrap(),
            color: s(w, "color").unwrap(),
            diagonal: b(w, "diagonal"),
            opacity: f(w, "opacity"),
            size: w.get("size").map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())),
        }),
        even_and_odd: b(v, "evenAndOdd"),
        body_page_count: b(v, "bodyPageCount"),
        // Hyphenation settings and the page colour
        hyphenation: v.get("hyphenation").map(|h| HyphenSettings {
            auto: b(h, "auto"),
            zone: f(h, "zone"),
            caps: b(h, "caps"),
            limit: small(&h["limit"]),
        }),
        background: s(v, "background"),
        ..WordModel::default()
    }
}

// How the shape places its text
pub fn body(v: &Value) -> TextBody {
    // Insets as left, top, right, bottom
    let inset = &v["inset"];
    TextBody {
        inset: [f(inset, "l"), f(inset, "t"), f(inset, "r"), f(inset, "b")],
        anchor: named(v, "anchor", &[("t", VAnchor::Top), ("ctr", VAnchor::Center), ("b", VAnchor::Bottom)]).unwrap(),
        wrap: b(v, "wrap"),
        color: s(v, "color"),
        clip: b(v, "clip"),
        // Autofit as stored: scale and line reduction
        shrink: v.get("shrink").map(|x| (f(x, "fontScale"), f(x, "lineReduction"))),
    }
}

pub fn draw_at(v: &Value) -> Option<DrawAt> {
    // No page is known for some boxes
    (!v.is_null()).then(|| DrawAt {
        // The page the box is drawn on
        page: small(&v["page"]),
        pages: small(&v["pages"]),
        view: view(&v["view"]),
        page_text: s(v, "pageText"),
        hyph: None,
    })
}
