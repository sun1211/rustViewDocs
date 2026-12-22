//! Styles, numbering and the two property appliers (`w:rPr`, `w:pPr`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::EngineError;
use vd_engine_base::color::{hex6, twip_to_pt};
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, on_off, path};
use vd_engine_base::scene::UnderlineStyle;

use super::{Chains, Num, Reader};
use crate::word::model::{
    Align, BorderLine, BorderStyle, LabelSuffix, Leader, ParaBorders, ParaProps, RunStyle, TabAlign, TabStop, VertAlign,
};
use crate::word::numfmt::format_num;
use crate::word::symbol_fonts::{is_symbol_font, map_symbol_text, symbol_char};

/// Longest `basedOn` chain followed: Word allows about a dozen, and every paragraph walks its chain.
const MAX_STYLE_CHAIN: usize = 64;
/// Deepest numbering level read.
const MAX_LEVEL: u32 = 63;
/// Longest level text: it is repeated on every paragraph of the list.
const MAX_LEVEL_TEXT: usize = 256;
/// Most tab stops of one paragraph.
const MAX_TABS: usize = 256;

/// One style: its name, parent and `w:style` element.
#[derive(Clone, Copy)]
pub(super) struct StyleDef<'a> {
    pub name: &'a str,
    pub based_on: Option<&'a str>,
    pub node: &'a XNode,
}

impl<'a> StyleDef<'a> {
    pub fn ppr(&self) -> Option<&'a XNode> {
        kid(Some(self.node), "pPr")
    }

    pub fn rpr(&self) -> Option<&'a XNode> {
        kid(Some(self.node), "rPr")
    }
}

/// One numbering level: format, label text, start, indents, the label's run properties and what follows the label.
#[derive(Clone, Copy)]
pub(super) struct NumLevel<'a> {
    pub fmt: &'a str,
    pub text: &'a str,
    pub start: f64,
    pub left: Option<f64>,
    pub hanging: Option<f64>,
    pub rpr: Option<&'a XNode>,
    pub suffix: Option<LabelSuffix>,
}

/// A numbering level number from an attribute: a whole number in range, else `None`.
fn level_of(value: f64) -> Option<u32> {
    (value >= 0.0 && value <= f64::from(MAX_LEVEL) && value.fract() == 0.0).then_some(value as u32)
}

/// A highlight colour name (`w:highlight`).
fn highlight(name: &str) -> Option<&'static str> {
    // Word's sixteen highlight colours
    Some(match name {
        // Bright colours
        "yellow" => "#ffff00",
        "green" => "#00ff00",
        "cyan" => "#00ffff",
        "magenta" => "#ff00ff",
        "blue" => "#0000ff",
        "red" => "#ff0000",
        // Dark colours
        "darkBlue" => "#000080",
        "darkCyan" => "#008080",
        "darkGreen" => "#008000",
        "darkMagenta" => "#800080",
        "darkRed" => "#800000",
        "darkYellow" => "#808000",
        "darkGray" => "#808080",
        "lightGray" => "#c0c0c0",
        "black" => "#000000",
        "white" => "#ffffff",
        _ => return None,
    })
}

/// One border line from a `w:pBdr` / `w:tcBorders` edge; "nil" and "none" mean no line.
pub(super) fn border_line(edge: Option<&XNode>) -> Option<BorderLine> {
    let value = attr(edge, "val").filter(|v| !matches!(*v, "" | "nil" | "none"))?;
    // Double, dashed and dotted families keep their look, the rest draw single
    let lower = value.to_ascii_lowercase();
    let style = if ["double", "triple", "thinthick", "thickthin"].iter().any(|p| lower.starts_with(p)) {
        Some(BorderStyle::Double)
    } else if lower.contains("dash") {
        Some(BorderStyle::Dashed)
    } else if lower.contains("dot") {
        Some(BorderStyle::Dotted)
    } else {
        None
    };
    // `sz` is in eighths of a point
    let color = hex6(attr(edge, "color")).unwrap_or_else(|| "#000000".to_owned());
    let width = (num_attr(edge, "sz").unwrap_or(4.0) / 8.0).clamp(0.25, 12.0);
    Some(BorderLine { color, width, style })
}

/// Applies the underline element: Word's many kinds fold into the looks that differ.
fn apply_underline(s: &mut RunStyle, u: &XNode) {
    let v = attr(Some(u), "val").unwrap_or("single");
    s.underline = v != "none";
    // No look of its own means a single line
    s.underline_style = match v {
        "words" => Some(UnderlineStyle::Words),
        "double" | "wavyDouble" => Some(UnderlineStyle::Double),
        "thick" => Some(UnderlineStyle::Thick),
        _ if ["dotted", "dotDash", "dotDotDash"].iter().any(|p| v.starts_with(p)) => Some(UnderlineStyle::Dotted),
        _ if v.starts_with("dash") => Some(UnderlineStyle::Dashed),
        _ if v.starts_with("wav") => Some(UnderlineStyle::Wavy),
        _ => None,
    };
    // A colour other than "auto" is kept
    s.underline_color = hex6(attr(Some(u), "color"));
}

/// The run properties that do not need the reader: everything but the font.
fn apply_look(s: &mut RunStyle, rpr: &XNode) {
    let el = |name: &str| kid(Some(rpr), name);
    let val = |name: &str| attr(el(name), "val");
    // Size is in half-points
    if let Some(sz) = num_attr(el("sz"), "val").filter(|sz| *sz > 0.0 && *sz < 4000.0) {
        s.size = sz / 2.0;
    }
    // Toggle properties override only when present
    let toggle = |target: &mut bool, value: Option<bool>| {
        if let Some(value) = value {
            *target = value;
        }
    };
    toggle(&mut s.bold, on_off(el("b")));
    toggle(&mut s.italic, on_off(el("i")));
    toggle(&mut s.strike, on_off(el("strike")).or_else(|| on_off(el("dstrike"))));
    toggle(&mut s.caps, on_off(el("caps")));
    toggle(&mut s.small_caps, on_off(el("smallCaps")));
    // Language of the text (hyphenation patterns); bounded so a hostile value cannot grow
    if let Some(lang) = val("lang").filter(|l| !l.is_empty()) {
        s.lang = Some(lang.chars().take(16).collect());
    }
    // Character spacing (twips), horizontal scale (percent) and baseline shift (half-points), each bounded
    if let Some(sp) = num_attr(el("spacing"), "val") {
        s.spacing = (sp != 0.0).then(|| twip_to_pt(sp).clamp(-20.0, 100.0));
    }
    if let Some(w) = num_attr(el("w"), "val") {
        s.scale = (w > 0.0 && w != 100.0).then(|| (w / 100.0).clamp(0.01, 6.0));
    }
    if let Some(pos) = num_attr(el("position"), "val") {
        s.raise = (pos != 0.0).then(|| (pos / 2.0).clamp(-200.0, 200.0));
    }
    if let Some(u) = el("u") {
        apply_underline(s, u);
    }
    // "auto" colour means default ink; an unreadable one keeps what was there
    if let Some(color) = el("color") {
        match attr(Some(color), "val") {
            Some("auto") => s.color = None,
            value => s.color = hex6(value).or_else(|| s.color.take()),
        }
    }
    // Highlight, then shading over it
    if let Some(c) = val("highlight").and_then(highlight) {
        s.highlight = Some(c.to_owned());
    }
    if let Some(c) = hex6(attr(el("shd"), "fill")) {
        s.highlight = Some(c);
    }
    match val("vertAlign") {
        Some("superscript") => s.vert = Some(VertAlign::Sup),
        Some("subscript") => s.vert = Some(VertAlign::Sub),
        Some("baseline") => s.vert = None,
        _ => {}
    }
    // Hidden text takes no room
    if on_off(el("vanish")) == Some(true) {
        s.size = 0.0;
    }
}

/// Indents, spacing before and after, and line spacing.
fn apply_spacing(p: &mut ParaProps, ppr: &XNode) {
    // Indents in twips; hanging is stored as a negative first-line indent
    if let Some(ind) = kid(Some(ppr), "ind") {
        let n = |name: &str| num_attr(Some(ind), name);
        // Left and right, or their start and end names
        if let Some(l) = n("left").or_else(|| n("start")) {
            p.left = twip_to_pt(l);
        }
        if let Some(r) = n("right").or_else(|| n("end")) {
            p.right = twip_to_pt(r);
        }
        if let Some(hanging) = n("hanging") {
            p.first_line = -twip_to_pt(hanging);
        } else if let Some(first) = n("firstLine") {
            p.first_line = twip_to_pt(first);
        }
    }
    let Some(sp) = kid(Some(ppr), "spacing") else { return };
    // Before and after in twips; line in 240ths (auto) or twips (exact, atLeast)
    if let Some(b) = num_attr(Some(sp), "before") {
        p.before = twip_to_pt(b);
    }
    if let Some(a) = num_attr(Some(sp), "after") {
        p.after = twip_to_pt(a);
    }
    // Automatic spacing (HTML-style paragraphs) is 14 pt and wins over the stated value; it is trimmed later
    let flag = |name: &str| attr(Some(sp), name).map(|v| matches!(v, "1" | "true" | "on"));
    if let Some(auto) = flag("beforeAutospacing") {
        p.before = if auto { 14.0 } else { p.before };
        p.before_auto = auto;
    }
    if let Some(auto) = flag("afterAutospacing") {
        p.after = if auto { 14.0 } else { p.after };
        p.after_auto = auto;
    }
    if let Some(line) = num_attr(Some(sp), "line").filter(|l| *l > 0.0) {
        // Only one line rule is in force
        (p.line_exact, p.line_at_least) = (None, None);
        match attr(Some(sp), "lineRule") {
            Some("exact") => p.line_exact = Some(twip_to_pt(line)),
            Some("atLeast") => p.line_at_least = Some(twip_to_pt(line)),
            _ => p.line_mul = line / 240.0,
        }
    }
}

/// Tab stops: positions in twips with alignment and leader; "clear" removes an inherited stop.
fn apply_tabs(p: &mut ParaProps, tabs: &XNode) {
    // Keyed by position in twips, so a later stop replaces an inherited one
    let mut stops: Vec<(f64, TabStop)> = p.tabs.iter().map(|t| ((t.pos * 20.0 + 0.5).floor(), *t)).collect();
    for tab in kids(Some(tabs), Some("tab")) {
        let pos = num_attr(Some(tab), "pos").unwrap_or(0.0);
        let val = attr(Some(tab), "val").unwrap_or("left");
        let found = stops.iter().position(|(key, _)| *key == pos);
        if val == "clear" {
            if let Some(i) = found {
                stops.remove(i);
            }
            continue;
        }
        // Alignment and leader by name
        // The kind of stop
        let align = match val {
            "center" => TabAlign::Center,
            "right" | "end" => TabAlign::Right,
            "decimal" => TabAlign::Decimal,
            _ => TabAlign::Left,
        };
        let leader = match attr(Some(tab), "leader").unwrap_or("none") {
            "dot" => Leader::Dot,
            "hyphen" => Leader::Hyphen,
            "underscore" | "heavy" => Leader::Underscore,
            "middleDot" => Leader::MiddleDot,
            _ => Leader::None,
        };
        // The stop as this paragraph states it
        let stop = (pos, TabStop { pos: twip_to_pt(pos), align, leader });
        let room = stops.len() < MAX_TABS;
        match found.and_then(|i| stops.get_mut(i)) {
            Some(slot) => *slot = stop,
            // A hostile paragraph cannot grow the list without end
            None if room => stops.push(stop),
            None => {}
        }
    }
    stops.sort_by(|a, b| a.1.pos.total_cmp(&b.1.pos));
    p.tabs = stops.into_iter().map(|(_, t)| t).collect();
}

/// Applies paragraph properties (`w:pPr`) on top of `p`.
pub(super) fn apply_ppr(p: &mut ParaProps, ppr: Option<&XNode>) {
    // No paragraph properties: keep what the cascade gave
    let Some(ppr) = ppr else { return };
    let el = |name: &str| kid(Some(ppr), name);
    // Direction: an on/off property
    if let Some(bidi) = el("bidi") {
        p.bidi = attr(Some(bidi), "val").is_none_or(|v| matches!(v, "1" | "on" | "true"));
    }
    // start/end map to left/right, both/distribute to justify
    if let Some(jc) = attr(el("jc"), "val").filter(|v| !v.is_empty()) {
        p.align = match jc {
            "center" => Align::Center,
            "right" | "end" => Align::Right,
            "both" | "distribute" => Align::Justify,
            _ => Align::Left,
        };
    }
    apply_spacing(p, ppr);
    // Simple on/off flags
    // Properties stated only when present
    let toggle = |target: &mut bool, name: &str| {
        if let Some(value) = on_off(el(name)) {
            *target = value;
        }
    };
    toggle(&mut p.keep_next, "keepNext");
    toggle(&mut p.keep_lines, "keepLines");
    toggle(&mut p.page_break_before, "pageBreakBefore");
    toggle(&mut p.widow_control, "widowControl");
    toggle(&mut p.suppress_line_numbers, "suppressLineNumbers");
    toggle(&mut p.contextual, "contextualSpacing");
    toggle(&mut p.no_hyphens, "suppressAutoHyphens");
    toggle(&mut p.snap_to_grid, "snapToGrid");
    if let Some(shade) = hex6(attr(el("shd"), "fill")) {
        p.shade = Some(shade);
    }
    if let Some(tabs) = el("tabs") {
        apply_tabs(p, tabs);
    }
    // Paragraph borders replace the inherited set
    if let Some(bd) = el("pBdr") {
        let edge = |name: &str, other: &str| border_line(kid(Some(bd), name).or_else(|| kid(Some(bd), other)));
        p.borders = Some(ParaBorders {
            top: edge("top", "top"),
            bottom: edge("bottom", "bottom"),
            left: edge("left", "start"),
            right: edge("right", "end"),
            between: edge("between", "between"),
        });
    }
}

/// A list label and what its level says about indents and formatting.
pub(super) struct Label<'a> {
    pub text: String,
    pub level: NumLevel<'a>,
}

impl<'a> Reader<'a, '_> {
    pub(super) fn new<'p>(pkg: &'p mut vd_engine_base::package::opc::OpcPackage, root: String) -> Reader<'a, 'p> {
        // Everything starts empty
        Reader {
            // Nothing about drawings has been read yet
            pkg,
            // The body is read first, from the main part
            part: root.clone(),
            main: root,
            styles: HashMap::new(),
            default_para: None,
            doc_rpr: None,
            doc_ppr: None,
            nums: HashMap::new(),
            abstracts: HashMap::new(),
            counters: HashMap::new(),
            fonts: Vec::new(),
            font_set: HashSet::new(),
            warnings: Vec::new(),
            fn_refs: HashMap::new(),
            en_refs: HashMap::new(),
            // No field, comment or table is open
            fields: Vec::new(),
            open_comments: Vec::new(),
            comment_ids: HashMap::new(),
            body_page_count: false,
            theme: None,
            cell_ppr: Vec::new(),
            cell_rpr: Vec::new(),
            // Nothing waits and nothing is cached yet
            pending_cap: None,
            section_parts: 0,
            section_depth: 0,
            rels: HashMap::new(),
            pictures: HashMap::new(),
            metafiles: HashMap::new(),
            diagrams: HashMap::new(),
            source: Arc::default(),
            chains: Chains::default(),
            shape_depth: 0,
            watermark: None,
        }
    }

    /// Indexes styles; the default paragraph style applies to paragraphs without `pStyle`.
    pub(super) fn load_styles(&mut self, x: Option<&'a XNode>) {
        // Document-wide defaults sit at the bottom of the cascade
        self.doc_rpr = path(x, &["docDefaults", "rPrDefault", "rPr"]);
        self.doc_ppr = path(x, &["docDefaults", "pPrDefault", "pPr"]);
        for node in kids(x, Some("style")) {
            let Some(id) = attr(Some(node), "styleId").filter(|i| !i.is_empty()) else { continue };
            let name = attr(kid(Some(node), "name"), "val").unwrap_or(id);
            let based_on = attr(kid(Some(node), "basedOn"), "val").filter(|b| !b.is_empty());
            self.styles.insert(id, StyleDef { name, based_on, node });
            // Remember the default paragraph style
            let paragraph = attr(Some(node), "type").is_none_or(|t| t == "paragraph");
            if paragraph && attr(Some(node), "default") == Some("1") {
                self.default_para = Some(id);
            }
        }
    }

    /// The style chain, oldest ancestor first; a `basedOn` loop ends it.
    pub(super) fn chain(&self, id: Option<&str>) -> Vec<StyleDef<'a>> {
        let mut out: Vec<StyleDef<'a>> = Vec::new();
        let mut seen = HashSet::new();
        let mut next = id.filter(|i| !i.is_empty());
        // Walk basedOn links from the style up to the root
        while let Some(id) = next.filter(|id| out.len() < MAX_STYLE_CHAIN && seen.insert((*id).to_owned())) {
            let Some(style) = self.styles.get(id) else { break };
            out.push(*style);
            next = style.based_on;
        }
        // Oldest ancestor first, so later styles win
        out.reverse();
        out
    }

    /// Applies run properties (`w:rPr`) on top of `s`.
    pub(super) fn apply_rpr(&mut self, s: &mut RunStyle, rpr: Option<&XNode>) -> Result<(), EngineError> {
        let Some(rpr) = rpr else { return Ok(()) };
        // An explicit font name wins; theme fonts name the theme's heading (major) or body (minor) typeface
        if let Some(fonts) = kid(Some(rpr), "rFonts") {
            let a = |name: &str| attr(Some(fonts), name);
            match a("ascii").or_else(|| a("hAnsi")).or_else(|| a("eastAsia")).filter(|f| !f.is_empty()) {
                Some(f) => f.clone_into(&mut s.font),
                None => {
                    if let Some(theme) = a("asciiTheme").or_else(|| a("hAnsiTheme")).filter(|t| !t.is_empty()) {
                        let doc = self.theme()?;
                        let face = if theme.starts_with("major") { &doc.major } else { &doc.minor };
                        face.clone_into(&mut s.font);
                    }
                }
            }
            // Symbol fonts are mapped to Unicode, never drawn in a stand-in, so they are not reported as missing
            if !is_symbol_font(&s.font) {
                self.use_font(&s.font);
            }
        }
        // The rest needs no document state
        apply_look(s, rpr);
        Ok(())
    }

    /// Reads numbering definitions.
    pub(super) fn load_numbering(&mut self, x: Option<&'a XNode>) {
        // Abstract definitions: per level format, label text, start and indents
        for definition in kids(x, Some("abstractNum")) {
            let Some(id) = attr(Some(definition), "abstractNumId").filter(|i| !i.is_empty()) else { continue };
            let mut levels = BTreeMap::new();
            for l in kids(Some(definition), Some("lvl")) {
                let Some(ilvl) = level_of(num_attr(Some(l), "ilvl").unwrap_or(0.0)) else { continue };
                // Indents of the level, in twips
                let ind = path(Some(l), &["pPr", "ind"]);
                let points = |name: &str| num_attr(ind, name).map(twip_to_pt);
                let value = |name: &str| attr(kid(Some(l), name), "val");
                // Label text is bounded: every paragraph of the list repeats it
                let text = value("lvlText").unwrap_or("");
                let end = text.char_indices().nth(MAX_LEVEL_TEXT).map_or(text.len(), |(i, _)| i);
                let level = NumLevel {
                    fmt: value("numFmt").unwrap_or("decimal"),
                    text: text.get(..end).unwrap_or(""),
                    start: num_attr(kid(Some(l), "start"), "val").unwrap_or(1.0),
                    left: points("left").or_else(|| points("start")),
                    hanging: points("hanging"),
                    rpr: kid(Some(l), "rPr"),
                    suffix: match value("suff") {
                        Some("space") => Some(LabelSuffix::Space),
                        Some("nothing") => Some(LabelSuffix::Nothing),
                        _ => None,
                    },
                };
                levels.insert(ilvl, level);
            }
            self.abstracts.insert(id, levels);
        }
        // Concrete instances point at an abstract definition, with optional start overrides
        for n in kids(x, Some("num")) {
            let abstract_id = attr(kid(Some(n), "abstractNumId"), "val").filter(|a| !a.is_empty());
            let id = attr(Some(n), "numId").filter(|i| !i.is_empty());
            let (Some(id), Some(abstract_id)) = (id, abstract_id) else { continue };
            // Start values this instance replaces
            let overrides = kids(Some(n), Some("lvlOverride"))
                .into_iter()
                .filter_map(|o| {
                    let start = num_attr(kid(Some(o), "startOverride"), "val")?;
                    Some((level_of(num_attr(Some(o), "ilvl").unwrap_or(0.0))?, start))
                })
                .collect();
            self.nums.insert(id, Num { abstract_id: abstract_id.to_owned(), overrides });
        }
    }

    /// The number or bullet label of a list paragraph, advancing the counters.
    pub(super) fn number_label(&mut self, num_id: &str, ilvl: f64) -> Option<Label<'a>> {
        // numId 0 removes inherited numbering
        if num_id == "0" {
            return None;
        }
        let ilvl = level_of(ilvl)?;
        let num = self.nums.get(num_id)?;
        let levels = self.abstracts.get(num.abstract_id.as_str())?;
        let level = *levels.get(&ilvl)?;
        if level.fmt == "bullet" {
            return Some(Label { text: bullet(&level, ilvl), level });
        }
        // An override replaces the start of the level
        let start = num.overrides.get(&ilvl).copied().unwrap_or(level.start);
        let counters = self.counters.entry(num_id.to_owned()).or_default();
        let at = ilvl as usize;
        // Increment this level; deeper levels restart
        let previous = counters.get(at).copied().flatten().unwrap_or_else(|| (start as i64).saturating_sub(1));
        counters.resize(at.saturating_add(1), None);
        if let Some(slot) = counters.get_mut(at) {
            *slot = Some(previous.saturating_add(1));
        }
        let value = |li: Option<u32>| {
            let l = li.and_then(|li| levels.get(&li));
            let counted = li.and_then(|li| counters.get(li as usize).copied().flatten());
            format_num(counted.unwrap_or_else(|| l.map_or(1, |l| l.start as i64)), l.map_or("decimal", |l| l.fmt))
        };
        Some(Label { text: fill_levels(level.text, value), level })
    }
}

/// Replaces each `%N` of a level text by the number of level N-1.
fn fill_levels(text: &str, value: impl Fn(Option<u32>) -> String) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // Only a percent followed by a digit is a placeholder; %0 names no level
        match chars.peek().and_then(|d| d.to_digit(10)) {
            Some(d) if c == '%' => {
                chars.next();
                out.push_str(&value(d.checked_sub(1)));
            }
            // Everything else is kept as written
            _ => out.push(c),
        }
    }
    out
}

/// A bullet's character. Symbol and Wingdings bullets become the Unicode they show; other private-use bullets and
/// Courier New's "o" get the standard bullet of their level.
fn bullet(level: &NumLevel<'_>, ilvl: u32) -> String {
    let t = level.text;
    // The font of the level says what the character means
    let fonts = kid(level.rpr, "rFonts");
    let font = attr(fonts, "ascii").or_else(|| attr(fonts, "hAnsi")).unwrap_or("");
    if is_symbol_font(font) && t.chars().all(|c| symbol_char(font, u32::from(c)).is_some()) {
        return map_symbol_text(font, t);
    }
    // Unreadable private-use characters get a bullet by depth
    if t.is_empty() || t.chars().any(|c| ('\u{f000}'..='\u{f0ff}').contains(&c)) {
        return match ilvl % 3 {
            1 => "◦",
            2 => "▪",
            _ => "•",
        }
        .to_owned();
    }
    // Two common stand-ins of Courier New and Wingdings
    match t {
        "o" => "◦".to_owned(),
        "§" => "▪".to_owned(),
        other => other.to_owned(),
    }
}
