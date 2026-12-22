//! PPTX package → deck model (`$SRC` `slides/deck.ts`): slide list, layouts and masters, notes, sections, hidden
//! slides, comments, custom shows, transitions and the animation timeline as click groups.

use std::collections::HashMap;

use vd_contracts::{EngineError, FontFile, FontStyle, SlideComment, TransitionInfo, WarningCode};
use vd_engine_base::color::EMU_PER_PT;
use vd_engine_base::fonts::embedded::{MAX_EMBEDDED_FONT_BYTES, embedded_sfnt};
use vd_engine_base::js;
use vd_engine_base::package::opc::OpcPackage;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path, text_of};

use crate::drawing::{all_desc, find_desc, ph_of};

/// Comments per part, authors per part, effects per time offset, embedded font entries and motion path characters.
const MAX_COMMENTS: usize = 1000;
const MAX_AUTHORS: usize = 1000;
const MAX_EFFECTS: usize = 64;
const MAX_EMBEDDED_FONTS: usize = 64;
const MAX_PATH_CHARS: usize = 1_000_000;
/// Slides of one deck, effects of one slide: far past any real presentation.
const MAX_SLIDES: usize = 10_000;
const MAX_SLIDE_EFFECTS: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EffectClass {
    #[default]
    Entrance,
    Exit,
    Emphasis,
    Path,
}

/// One animation effect on a shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effect {
    pub shape: u32,
    pub class: EffectClass,
    pub preset: f64,
    pub subtype: f64,
    pub dur_ms: f64,
    pub delay_ms: f64,
    /// The `animEffect` filter naming the shape of shape-style effects.
    pub filter: Option<String>,
    /// Spin degrees, grow or shrink scale, or transparency.
    pub amount: Option<f64>,
    /// Target of a colour emphasis (`p:animClr/p:to`), resolved against the slide's theme.
    pub color_to: Option<XNode>,
    /// Motion path of a path effect.
    pub path: Option<String>,
}

/// Effects started by one click; the first group starts when the slide appears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClickGroup {
    pub effects: Vec<Effect>,
    pub duration_ms: f64,
    pub auto: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SlideDef {
    pub part: String,
    pub layout: Option<String>,
    pub master: Option<String>,
    pub hidden: bool,
    pub notes: Option<String>,
    pub title: Option<String>,
    pub section: Option<String>,
    pub transition: Option<TransitionInfo>,
    pub groups: Vec<ClickGroup>,
    pub comments: Vec<SlideComment>,
}

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub name: String,
    pub slides: Vec<usize>,
}

/// The whole presentation, apart from the package it is drawn from.
#[derive(Clone, Debug, Default)]
pub struct Deck {
    /// Width and height in points.
    pub size: [f64; 2],
    pub slides: Vec<SlideDef>,
    /// The slides' parts in order, for links that jump.
    pub parts: Vec<String>,
    pub warnings: Vec<(WarningCode, u32)>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub sections: Vec<Section>,
    pub custom_shows: Vec<(String, Vec<usize>)>,
    /// Fonts embedded in the presentation, loaded for this deck only.
    pub embedded_fonts: Vec<FontFile>,
}

pub(super) fn add_warning(warnings: &mut Vec<(WarningCode, u32)>, code: WarningCode, count: u32) {
    // One entry per code
    match warnings.iter_mut().find(|(c, _)| *c == code) {
        Some((_, n)) => *n = n.saturating_add(count),
        None => warnings.push((code, count)),
    }
}

/// Text of a shape's text body, a line per paragraph.
#[must_use]
pub fn shape_text(shape: &XNode) -> String {
    let paragraphs = kids(kid(Some(shape), "txBody"), Some("p"));
    paragraphs.into_iter().map(|p| text_of(Some(p))).collect::<Vec<_>>().join("\n")
}

/// The first child element, unless it only carries sound or extensions.
fn transition_kind(t: &XNode) -> Option<&XNode> {
    kids(Some(t), None).into_iter().find(|k| !matches!(k.name.as_str(), "sndAc" | "extLst"))
}

/// Type from the first child, duration from `spd` or `dur`, advance rules from `advClick` and `advTm`.
fn read_transition(t: &XNode) -> TransitionInfo {
    // The element the transition settings hang on
    let node = Some(t);
    let speed = attr(node, "spd");
    // Newer transitions carry a duration in ms; older ones a speed class
    let duration = num_attr(node, "dur").unwrap_or(match speed {
        Some("slow") => 1000.0,
        Some("med") => 750.0,
        _ => 500.0,
    });
    let after = num_attr(node, "advTm");
    let kind = transition_kind(t);
    // Preset transitions name their kind in `prst`; others are the element name
    let name = match kind {
        Some(k) if k.name == "prstTrans" => k.attr("prst").unwrap_or("fade").to_owned(),
        Some(k) => k.name.clone(),
        None => "cut".to_owned(),
    };
    // Variant: orientation, direction, spokes and the on/off flags
    let on = |name: &str| matches!(attr(kind, name), Some("1" | "true"));
    let flags = [
        ("thruBlk", "throughBlack"),
        ("isContent", "content"),
        ("isInverted", "inverted"),
        ("invX", "invX"),
        ("hasBounce", "bounce"),
    ];
    let words = ["orient", "dir", "spokes"].into_iter().filter_map(|n| attr(kind, n));
    let option: Vec<&str> =
        words.filter(|w| !w.is_empty()).chain(flags.into_iter().filter(|(a, _)| on(a)).map(|(_, w)| w)).collect();
    TransitionInfo {
        kind: name,
        duration_ms: duration.min(10_000.0),
        advance_on_click: attr(node, "advClick") != Some("0"),
        option: (!option.is_empty()).then(|| option.join("-")),
        advance_after_ms: after.map(|a| a.min(3_600_000.0)),
    }
}

/// Spin degrees, grow or shrink scale, or transparency of an emphasis.
fn effect_amount(effect: &XNode) -> Option<f64> {
    let under = |name: &str| find_desc(Some(effect), |x| x.name == name);
    // Spin is stored in 60000ths of a degree
    if let Some(turn) = num_attr(under("animRot"), "by") {
        return Some(turn / 60_000.0);
    }
    // Grow and shrink: the x scale in thousandths of a percent
    let by = kid(under("animScale"), "by");
    if let Some(sx) = num_attr(by, "x").filter(|&s| s > 0.0) {
        return Some(sx / 100_000.0);
    }
    // Transparency: a set of style.opacity; the amount is what it takes away
    let set = find_desc(Some(effect), |x| {
        x.name == "set" && text_of(find_desc(Some(x), |y| y.name == "attrName")).trim() == "style.opacity"
    })?;
    let value = js::to_number(attr(find_desc(Some(set), |x| x.name == "strVal"), "val")?);
    value.is_finite().then(|| 1.0 - value.clamp(0.0, 1.0))
}

/// The start delay of a time node, 0 when it has none or is indefinite.
fn start_delay(time: Option<&XNode>) -> f64 {
    let condition = kid(kid(time, "stCondLst"), "cond");
    let delay = attr(condition, "delay").map_or(0.0, js::to_number);
    if delay.is_nan() { 0.0 } else { delay }
}

/// One effect of a preset time node; `None` when it targets no shape.
fn read_effect(node: &XNode, offset: f64) -> Option<Effect> {
    // Looks up the first descendant of the effect by name
    let under = |name: &str| find_desc(Some(node), |x| x.name == name);
    let target = js::to_number(attr(under("spTgt"), "spid")?);
    // Shape ids are whole numbers; anything else names no shape
    if !(target >= 0.0 && target < f64::from(u32::MAX - 2)) || target.fract() != 0.0 {
        return None;
    }
    // Duration: the longest behaviour inside the effect; indefinite ones are ignored
    let numbered = |x: &XNode| {
        x.name == "cTn" && x.attr("dur").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
    };
    let longest = all_desc(Some(node), numbered, MAX_EFFECTS)
        .into_iter()
        .filter_map(|x| x.attr("dur"))
        .map(js::to_number)
        .fold(1.0, f64::max);
    let class = match node.attr("presetClass") {
        Some("exit") => EffectClass::Exit,
        Some("emph") => EffectClass::Emphasis,
        Some("path") => EffectClass::Path,
        _ => EffectClass::Entrance,
    };
    let filter = attr(under("animEffect"), "filter").filter(|f| !f.is_empty()).map(str::to_owned);
    let motion = attr(under("animMotion"), "path").filter(|p| !p.is_empty());
    // The delay adds to the offset of its group
    Some(Effect {
        shape: js::to_u32(target),
        class,
        preset: num_attr(Some(node), "presetID").unwrap_or(1.0),
        subtype: num_attr(Some(node), "presetSubtype").unwrap_or(0.0),
        dur_ms: longest.min(60_000.0),
        delay_ms: (offset + start_delay(Some(node))).min(60_000.0),
        filter,
        amount: effect_amount(node),
        color_to: kid(under("animClr"), "to").cloned(),
        path: motion.map(|p| p.chars().take(MAX_PATH_CHARS).collect()),
    })
}

/// Click groups from the main sequence of `p:timing`: each of its top `par`s is one group.
fn read_timing(slide: &XNode) -> Vec<ClickGroup> {
    // The first group exists even without a main sequence
    let main = find_desc(kid(Some(slide), "timing"), |x| x.name == "cTn" && x.attr("nodeType") == Some("mainSeq"));
    let mut groups = vec![ClickGroup { auto: true, ..ClickGroup::default() }];
    let Some(main) = main else { return groups };
    let mut total = 0usize;
    for par in kids(kid(Some(main), "childTnLst"), Some("par")) {
        let top = kid(Some(par), "cTn");
        // A group waits for a click when its start delay is indefinite
        let on_click = attr(kid(kid(top, "stCondLst"), "cond"), "delay") == Some("indefinite");
        let mut effects = Vec::new();
        for middle in kids(kid(top, "childTnLst"), Some("par")) {
            // Each middle par is a time offset inside the group
            let time = kid(Some(middle), "cTn");
            let offset = start_delay(time);
            let preset = |x: &XNode| x.name == "cTn" && x.attr("presetClass").is_some();
            for node in all_desc(time, preset, MAX_EFFECTS) {
                if total >= MAX_SLIDE_EFFECTS {
                    break;
                }
                if let Some(effect) = read_effect(node, offset) {
                    total = total.saturating_add(1);
                    effects.push(effect);
                }
            }
        }
        let duration = effects.iter().fold(0.0, |a: f64, e| a.max(e.delay_ms + e.dur_ms));
        // Effects that start without a click belong to the group before them, after what it already plays
        match groups.last_mut() {
            Some(group) if !on_click => {
                let after = group.duration_ms;
                group.effects.extend(effects.into_iter().map(|e| Effect { delay_ms: e.delay_ms + after, ..e }));
                group.duration_ms += duration;
            }
            _ => groups.push(ClickGroup { effects, duration_ms: duration, auto: false }),
        }
    }
    groups
}

/// Comments of a slide (legacy and modern comment parts share local names).
fn read_comments(
    pkg: &mut OpcPackage,
    slide: &str,
    authors: &HashMap<String, String>,
) -> Result<Vec<SlideComment>, EngineError> {
    // Comments of every comments part this slide links to
    let mut out = Vec::new();
    for rel in pkg.rels(slide)?.into_iter().filter(|r| r.kind == "comments" && !r.external) {
        let part = pkg.xml(&rel.target)?;
        for comment in all_desc(part.as_deref(), |x| x.name == "cm", MAX_COMMENTS) {
            // The author is looked up by id
            let author = authors.get(comment.attr("authorId").unwrap_or_default()).filter(|a| !a.is_empty()).cloned();
            let body = kid(Some(comment), "text").or_else(|| kid(Some(comment), "txBody"));
            let text = text_of(body).trim().to_owned();
            if !text.is_empty() && out.len() < MAX_COMMENTS {
                out.push(SlideComment { author, text });
            }
        }
    }
    Ok(out)
}

/// Comment authors of the presentation, legacy and modern.
fn read_authors(pkg: &mut OpcPackage, root: &str) -> Result<HashMap<String, String>, EngineError> {
    // Both spellings of the part and the element
    let mut authors = HashMap::new();
    let wanted = |kind: &str| kind == "commentAuthors" || kind == "authors";
    for rel in pkg.rels(root)?.into_iter().filter(|r| wanted(&r.kind) && !r.external) {
        let part = pkg.xml(&rel.target)?;
        // The id names the author in a comment
        for a in all_desc(part.as_deref(), |x| x.name == "cmAuthor" || x.name == "author", MAX_AUTHORS) {
            let name = |n: &str| a.attr(n).unwrap_or_default().to_owned();
            authors.insert(name("id"), name("name"));
        }
    }
    Ok(authors)
}

fn is_title(shape: &XNode) -> bool {
    matches!(ph_of(shape).and_then(|p| p.kind), Some("title" | "ctrTitle"))
}

/// Runs of white space become one space, ends trimmed.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split(vd_doc_rules::find::is_js_space).filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// One slide's metadata.
fn read_slide(
    pkg: &mut OpcPackage,
    part: &str,
    slide: &XNode,
    authors: &HashMap<String, String>,
) -> Result<SlideDef, EngineError> {
    // The slide's relationships name every other part
    let rels = pkg.rels(part)?;
    let target = |kind: &str| rels.iter().find(|r| r.kind == kind).map(|r| r.target.clone());
    // Slide → layout → master supply inherited geometry and styles
    let layout = target("slideLayout");
    let master = match &layout {
        Some(l) => pkg.rels(l)?.into_iter().find(|r| r.kind == "slideMaster").map(|r| r.target),
        None => None,
    };
    // Speaker notes: the body placeholder of the notes slide
    let mut notes = String::new();
    if let Some(part) = target("notesSlide") {
        let root = pkg.xml(&part)?;
        let body = |x: &XNode| x.name == "sp" && ph_of(x).and_then(|p| p.kind) == Some("body");
        if let Some(found) = find_desc(root.as_deref(), body) {
            shape_text(found).trim().clone_into(&mut notes);
        }
    }
    let tree = path(Some(slide), &["cSld", "spTree"]);
    let title_shape = kids(tree, Some("sp")).into_iter().find(|s| is_title(s));
    let texts = all_desc(tree, |x| x.name == "sp", 2000).into_iter().map(shape_text);
    // The title placeholder, else the first text, on one line
    let title = one_line(
        &title_shape.map_or_else(|| texts.into_iter().find(|t| !t.is_empty()).unwrap_or_default(), shape_text),
    );
    let transition = find_desc(Some(slide), |x| x.name == "transition").map(read_transition);
    // Notes without text are none
    Ok(SlideDef {
        part: part.to_owned(),
        layout,
        master,
        hidden: slide.attr("show") == Some("0"),
        notes: (!notes.is_empty()).then_some(notes),
        title: (!title.is_empty()).then_some(title),
        section: None,
        transition,
        groups: read_timing(slide),
        comments: read_comments(pkg, part, authors)?,
    })
}

/// Embedded fonts: plain or uncompressed EOT parts per style; compressed ones are reported.
fn read_fonts(pkg: &mut OpcPackage, root: &str, pres: &XNode, deck: &mut Deck) -> Result<(), EngineError> {
    // The four faces a family may embed
    let styles = [
        ("regular", FontStyle::Regular),
        ("bold", FontStyle::Bold),
        ("italic", FontStyle::Italic),
        ("boldItalic", FontStyle::BoldItalic),
    ];
    // One entry per embedded family
    let list = kids(kid(Some(pres), "embeddedFontLst"), Some("embeddedFont"));
    for entry in list.into_iter().take(MAX_EMBEDDED_FONTS) {
        let family = attr(kid(Some(entry), "font"), "typeface").map_or("", str::trim);
        if family.is_empty() {
            // No relationship id or an external one: never fetched
            continue;
        }
        for (slot, style) in styles {
            let node = kid(Some(entry), slot);
            let id = attr(node, "r:id").or_else(|| attr(node, "id")).unwrap_or_default();
            // External parts are refused here too
            let Some(rel) = pkg.rel_by_id(root, id)?.filter(|r| !r.external) else { continue };
            let Some(data) = pkg.bytes(&rel.target)? else { continue };
            let sfnt = (data.len() <= MAX_EMBEDDED_FONT_BYTES).then(|| embedded_sfnt(&data)).flatten();
            match sfnt {
                Some(bytes) => deck.embedded_fonts.push(FontFile {
                    id: format!("embedded:{}", rel.target),
                    family: family.to_owned(),
                    style,
                    bytes: bytes.into(),
                }),
                None => add_warning(&mut deck.warnings, WarningCode::FontNotLoaded, 1),
            }
        }
    }
    Ok(())
}

/// Sections by slide id, and custom shows by relationship id.
fn read_lists(pres: &XNode, ids: &[String], rids: &[String], deck: &mut Deck) {
    // Sections name slides by id
    let list = find_desc(Some(pres), |x| x.name == "sectionLst");
    for section in kids(list, Some("section")) {
        let entries = kids(kid(Some(section), "sldIdLst"), Some("sldId"));
        let position = |s: &XNode| ids.iter().position(|id| id == s.attr("id").unwrap_or_default());
        let slides: Vec<usize> = entries.into_iter().filter_map(position).collect();
        // The section is also noted on each slide
        let name = section.attr("name").unwrap_or("Section").to_owned();
        for &i in &slides {
            if let Some(slide) = deck.slides.get_mut(i) {
                slide.section = Some(name.clone());
            }
        }
        deck.sections.push(Section { name, slides });
    }
    for show in kids(kid(Some(pres), "custShowLst"), Some("custShow")) {
        let name = show
            .attr("name")
            .map_or_else(|| format!("Show {}", deck.custom_shows.len().saturating_add(1)), str::to_owned);
        // Custom shows name slides by relationship
        let position = |s: &XNode| {
            let rid = s.attr("r:id").or_else(|| s.attr("id")).unwrap_or_default();
            rids.iter().position(|r| r == rid)
        };
        let slides = kids(kid(Some(show), "sldLst"), Some("sld")).into_iter().filter_map(position).collect();
        // A repeated name replaces the earlier list
        match deck.custom_shows.iter_mut().find(|(n, _)| *n == name) {
            Some(held) => held.1 = slides,
            None => deck.custom_shows.push((name, slides)),
        }
    }
}

/// Reads the deck model from a `.pptx` package.
///
/// # Errors
/// A presentation part that is missing, corrupt or states an impossible size, or a part over a limit.
pub fn read_pptx(pkg: &mut OpcPackage) -> Result<Deck, EngineError> {
    // Every structural failure is a corrupt document
    let corrupt = |reason: &str| EngineError::CorruptDocument { reason: reason.into() };
    // The presentation part; a bad relationship falls back to the usual path
    let declared = pkg.rels_of_type("", "officeDocument")?.into_iter().next().map(|r| r.target);
    let root = declared.filter(|d| pkg.has(d)).unwrap_or_else(|| "ppt/presentation.xml".to_owned());
    let pres = pkg.xml(&root)?.ok_or_else(|| corrupt("missing ppt/presentation.xml"))?;
    // Slide size in EMU; impossible sizes are refused
    let size_node = kid(Some(&pres), "sldSz");
    let size = [
        num_attr(size_node, "cx").unwrap_or(9_144_000.0) / EMU_PER_PT,
        num_attr(size_node, "cy").unwrap_or(6_858_000.0) / EMU_PER_PT,
    ];
    if size.iter().any(|s| !(10.0..=14_400.0).contains(s)) {
        return Err(corrupt("invalid slide size"));
    }
    let mut deck = Deck { size, ..Deck::default() };
    let rels = pkg.rels(&root)?;
    let by_id: HashMap<&str, usize> = rels.iter().enumerate().rev().map(|(i, r)| (r.id.as_str(), i)).collect();
    let authors = read_authors(pkg, &root)?;
    // Slides in the order of the id list
    let (mut ids, mut rids) = (Vec::new(), Vec::new());
    let listed = kids(kid(Some(&pres), "sldIdLst"), Some("sldId"));
    for entry in listed.into_iter().take(MAX_SLIDES) {
        let rel = by_id.get(entry.attr("r:id").unwrap_or_default()).and_then(|&i| rels.get(i));
        // A dangling slide reference is skipped with a warning
        let Some(rel) = rel.filter(|r| !r.external && pkg.has(&r.target)) else {
            add_warning(&mut deck.warnings, WarningCode::PartMissing, 1);
            continue;
        };
        let Some(slide) = pkg.xml(&rel.target)? else { continue };
        ids.push(entry.attr("id").unwrap_or_default().to_owned());
        rids.push(rel.id.clone());
        let def = read_slide(pkg, &rel.target, &slide, &authors)?;
        deck.parts.push(rel.target.clone());
        deck.slides.push(def);
    }
    read_lists(&pres, &ids, &rids, &mut deck);
    let core = pkg.xml("docProps/core.xml")?;
    let meta = |name: &str| Some(text_of(kid(core.as_deref(), name))).filter(|t| !t.is_empty());
    (deck.title, deck.author) = (meta("title"), meta("creator"));
    read_fonts(pkg, &root, &pres, &mut deck)?;
    Ok(deck)
}
