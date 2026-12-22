//! The `.docx` reader (`$SRC` `word/docx.ts`): document, styles, numbering, notes, comments, headers/footers and
//! relationships into the Word model, with its drawings: shapes, VML, charts, SmartArt, equations and metafiles.

mod blocks;
mod inline;
mod math;
mod math_layout;
#[cfg(test)]
mod math_tests;
mod section;
mod shapes;
mod styles;
mod table;
mod vml;
mod vml_path;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use vd_contracts::{EngineError, FontFile, FontStyle, OpenLimits, WarningCode};
use vd_engine_base::color::{hex6, twip_to_pt};
use vd_engine_base::fonts::embedded::{MAX_EMBEDDED_FONT_BYTES, deobfuscate_font, font_key};
use vd_engine_base::image::MetaPicture;
use vd_engine_base::package::opc::{OpcPackage, Relationship};
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, on_off, text_of};

use super::hyphenate::HyphenSettings;
use super::model::{Block, Blocks, Comment, LiveField, Para, RunStyle, SectionProps, Watermark, WordModel};
use crate::drawing::Theme;
use shapes::{Chains, Source};
use styles::{NumLevel, StyleDef};

/// Largest picture accepted (bytes).
const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
/// Most header and footer parts parsed for one document: past this, sections keep the ones they inherit.
const MAX_SECTION_PARTS: u32 = 2048;
/// Most embedded font faces.
const MAX_EMBEDDED_FACES: usize = 64;

/// One complex field being read: its instruction, whether its result has started, and what that result is.
struct OpenField {
    instr: String,
    result: bool,
    live: Option<LiveField>,
    style: Arc<RunStyle>,
    link: Option<Arc<str>>,
}

/// A numbering instance: its abstract definition and the levels whose start it overrides.
struct Num {
    abstract_id: String,
    overrides: HashMap<u32, f64>,
}

/// A drop-cap paragraph waiting for the paragraph it introduces.
struct PendingCap {
    para: Para,
    margin: bool,
    lines: f64,
    h_space: f64,
}

/// The relationships of one part by id.
type Rels = Arc<HashMap<String, Relationship>>;

/// Mutable reader state for one document. `'a` is the life of the styles and numbering parts.
struct Reader<'a, 'p> {
    pkg: &'p mut OpcPackage,
    /// The part being read; header, footer and note parts change it.
    part: String,
    /// The main document part.
    main: String,
    styles: HashMap<&'a str, StyleDef<'a>>,
    default_para: Option<&'a str>,
    doc_rpr: Option<&'a XNode>,
    doc_ppr: Option<&'a XNode>,
    nums: HashMap<&'a str, Num>,
    abstracts: HashMap<&'a str, BTreeMap<u32, NumLevel<'a>>>,
    counters: HashMap<String, Vec<Option<i64>>>,
    /// Font families in first-use order.
    fonts: Vec<String>,
    font_set: HashSet<String>,
    /// Warning codes in first-use order.
    warnings: Vec<(WarningCode, u32)>,
    fn_refs: HashMap<String, u32>,
    en_refs: HashMap<String, u32>,
    /// Open complex fields, innermost last (a TOC holds HYPERLINK fields that hold PAGEREF fields).
    fields: Vec<OpenField>,
    /// Comment ranges currently open.
    open_comments: Vec<u32>,
    comment_ids: HashMap<String, u32>,
    body_page_count: bool,
    theme: Option<Arc<Theme>>,
    /// Paragraph and run properties a table style gives the cell being read, lowest priority after the defaults.
    cell_ppr: Vec<&'a XNode>,
    cell_rpr: Vec<&'a XNode>,
    pending_cap: Option<PendingCap>,
    /// Header and footer parts parsed so far, and how many are being parsed inside each other.
    section_parts: u32,
    section_depth: u32,
    rels: HashMap<String, Rels>,
    /// One allocation per picture part, however often it is shown.
    pictures: HashMap<String, Arc<[u8]>>,
    /// Metafile and SmartArt parts, each parsed once.
    metafiles: HashMap<String, Option<Arc<MetaPicture>>>,
    diagrams: HashMap<String, Option<Arc<XNode>>>,
    /// The package as drawings read it after the document has been read.
    source: Arc<Source>,
    chains: Chains,
    /// How many text boxes the one being read is inside.
    shape_depth: u32,
    watermark: Option<Watermark>,
}

impl<'a> Reader<'a, '_> {
    /// Counts a warning code.
    fn warn(&mut self, code: WarningCode) {
        // One entry per code, counting repeats
        match self.warnings.iter_mut().find(|(c, _)| *c == code) {
            Some((_, n)) => *n = n.saturating_add(1),
            None => self.warnings.push((code, 1)),
        }
    }

    /// Records a font the document asks for.
    fn use_font(&mut self, name: &str) {
        // Each family once
        if !self.font_set.contains(name) {
            self.font_set.insert(name.to_owned());
            self.fonts.push(name.to_owned());
        }
    }

    /// The relationship of the current part with this id, from a table read once per part.
    fn rel(&mut self, id: Option<&str>) -> Result<Option<Relationship>, EngineError> {
        // A missing or empty id names nothing
        let Some(id) = id.filter(|id| !id.is_empty()) else { return Ok(None) };
        if !self.rels.contains_key(&self.part) {
            // Read once: a document with thousands of links would otherwise rescan the table for each
            let mut table = HashMap::new();
            for rel in self.pkg.rels(&self.part)? {
                // The first of two equal ids wins
                table.entry(rel.id.clone()).or_insert(rel);
            }
            self.rels.insert(self.part.clone(), Arc::new(table));
        }
        Ok(self.rels.get(&self.part).and_then(|t| t.get(id)).cloned())
    }

    /// The part a relationship of the current part points at; external targets are never read.
    fn related_xml(&mut self, id: Option<&str>) -> Result<Option<(String, Arc<XNode>)>, EngineError> {
        let Some(rel) = self.rel(id)?.filter(|r| !r.external) else { return Ok(None) };
        Ok(self.pkg.xml(&rel.target)?.map(|x| (rel.target, x)))
    }

    /// The document theme (colours and the major/minor fonts), read once.
    fn theme(&mut self) -> Result<Arc<Theme>, EngineError> {
        // Parsed on first use
        if let Some(theme) = &self.theme {
            return Ok(theme.clone());
        }
        // Without a theme part the Office defaults apply
        let rel = self.pkg.rels_of_type(&self.main, "theme")?.into_iter().next();
        let xml = match rel {
            Some(rel) => self.pkg.xml(&rel.target)?,
            None => None,
        };
        let theme = Arc::new(Theme::parse(xml.as_deref(), None));
        self.theme = Some(theme.clone());
        Ok(theme)
    }

    /// Notes part (footnotes or endnotes): bodies keyed by display number, each prefixed with its number.
    fn read_notes(
        &mut self,
        part: Option<String>,
        tag: &str,
        foot: bool,
    ) -> Result<BTreeMap<u32, Blocks>, EngineError> {
        let mut out = BTreeMap::new();
        let Some(part) = part else { return Ok(out) };
        let Some(xml) = self.pkg.xml(&part)? else { return Ok(out) };
        // Its own field stack, so a field left open in a note cannot swallow the body's text
        let saved = self.enter_part(part);
        for note in kids(Some(&xml), Some(tag)) {
            let refs = if foot { &self.fn_refs } else { &self.en_refs };
            // Separator notes are never referenced and are skipped
            let Some(&num) = refs.get(attr(Some(note), "id").unwrap_or("")) else { continue };
            let mut blocks = Vec::new();
            self.parse_blocks(note, &mut blocks, 0)?;
            blocks::prefix_note_number(&mut blocks, num);
            out.insert(num, Blocks::from(blocks));
        }
        self.leave_part(saved);
        Ok(out)
    }

    /// Switches to another part: relationships resolve against it, and no field or drop cap of the body leaks into it.
    fn enter_part(&mut self, part: String) -> SavedPart<'a> {
        // Each piece of body state is set aside
        SavedPart {
            part: std::mem::replace(&mut self.part, part),
            // An open field of the body must not swallow this part
            fields: std::mem::take(&mut self.fields),
            cap: self.pending_cap.take(),
            cell_ppr: std::mem::take(&mut self.cell_ppr),
            cell_rpr: std::mem::take(&mut self.cell_rpr),
        }
    }

    /// Back to the part `enter_part` left.
    fn leave_part(&mut self, saved: SavedPart<'a>) {
        // In the same order
        self.part = saved.part;
        self.fields = saved.fields;
        self.pending_cap = saved.cap;
        self.cell_ppr = saved.cell_ppr;
        self.cell_rpr = saved.cell_rpr;
    }
}

/// What reading another part sets aside.
struct SavedPart<'a> {
    part: String,
    fields: Vec<OpenField>,
    cap: Option<PendingCap>,
    cell_ppr: Vec<&'a XNode>,
    cell_rpr: Vec<&'a XNode>,
}

/// Fonts embedded through the font table (`w:font/w:embed*`), each de-obfuscated with its `w:fontKey`. At most 64 faces
/// and the package's part limit in total.
fn read_embedded_fonts(pkg: &mut OpcPackage, root: &str, limits: &OpenLimits) -> Result<Vec<FontFile>, EngineError> {
    // The font table part hangs off the main document; its own relationships name the font parts
    let Some(table_part) = pkg.rels_of_type(root, "fontTable")?.into_iter().next().map(|r| r.target) else {
        return Ok(Vec::new());
    };
    let Some(table) = pkg.xml(&table_part)? else { return Ok(Vec::new()) };
    // The four embed slots and the style each one holds
    let slots = [
        ("embedRegular", FontStyle::Regular, "regular"),
        ("embedBold", FontStyle::Bold, "bold"),
        ("embedItalic", FontStyle::Italic, "italic"),
        ("embedBoldItalic", FontStyle::BoldItalic, "bold-italic"),
    ];
    let mut out: Vec<FontFile> = Vec::new();
    let mut budget = limits.max_part_bytes;
    // One face per font and slot
    for font in kids(Some(&table), Some("font")) {
        let Some(family) = attr(Some(font), "name").filter(|f| !f.is_empty()) else { continue };
        for (slot, style, label) in slots {
            let Some(embed) = kid(Some(font), slot) else { continue };
            let id = attr(Some(embed), "r:id").or_else(|| attr(Some(embed), "id")).unwrap_or("");
            let rel = pkg.rel_by_id(&table_part, id)?.filter(|r| !r.external);
            let Some(rel) = rel.filter(|_| out.len() < MAX_EMBEDDED_FACES) else { continue };
            let Some(bytes) = pkg.bytes(&rel.target)? else { continue };
            // One face has a limit, and so have all of them together
            if bytes.len() > MAX_EMBEDDED_FONT_BYTES || bytes.len() as u64 > budget {
                continue;
            }
            // A missing key means the part is stored plain; a malformed key makes the face unusable
            let text = attr(Some(embed), "fontKey").filter(|k| !k.is_empty());
            let key = text.and_then(font_key);
            if text.is_some() && key.is_none() {
                continue;
            }
            budget = budget.saturating_sub(bytes.len() as u64);
            let plain = key.map_or_else(|| bytes.clone(), |key| deobfuscate_font(&bytes, &key).into());
            let id = format!("embedded:{}:{label}", rel.target);
            out.push(FontFile { id, family: family.to_owned(), style, bytes: plain });
        }
    }
    Ok(out)
}

/// The settings the layout needs: different odd and even pages, and automatic hyphenation.
fn read_settings(settings: Option<&XNode>) -> (bool, Option<HyphenSettings>) {
    let even_and_odd = on_off(kid(settings, "evenAndOddHeaders")) == Some(true);
    // Zone in twips (Word's default 0.25"), capitals, consecutive-hyphen limit (0 = no limit)
    let value = |name: &str| num_attr(kid(settings, name), "val");
    // Present only when hyphenation is on
    let hyphenation = (on_off(kid(settings, "autoHyphenation")) == Some(true)).then(|| HyphenSettings {
        auto: true,
        zone: twip_to_pt(value("hyphenationZone").unwrap_or(360.0)).clamp(0.0, 1584.0),
        caps: on_off(kid(settings, "doNotHyphenateCaps")) != Some(true),
        limit: value("consecutiveHyphenLimit").unwrap_or(0.0).clamp(0.0, 100.0) as u32,
    });
    (even_and_odd, hyphenation)
}

/// Reads a `.docx` (or `.docm`, `.dotx`, `.dotm`) package into the Word model.
///
/// # Errors
/// `CorruptDocument` without a main document or for damaged XML, `Limit` past a package limit.
pub fn read_docx(mut pkg: OpcPackage, limits: &OpenLimits) -> Result<WordModel, EngineError> {
    let source = Arc::new(Source::default());
    let model = read_model(&mut pkg, limits, source.clone())?;
    // Only a document with drawings that read parts later keeps the package
    if Arc::strong_count(&source) > 1 {
        source.keep(pkg);
    }
    Ok(model)
}

/// The model of the package; drawings that need parts later hold `source`.
fn read_model(pkg: &mut OpcPackage, limits: &OpenLimits, source: Arc<Source>) -> Result<WordModel, EngineError> {
    // 1. Main part from the package relationships (a bad target falls back to the conventional path)
    let declared = pkg.rels_of_type("", "officeDocument")?.into_iter().next().map(|r| r.target);
    let root = declared.filter(|t| pkg.has(t)).unwrap_or_else(|| "word/document.xml".to_owned());
    let missing = || EngineError::CorruptDocument { reason: "missing word/document.xml".into() };
    let doc = pkg.xml(&root)?.ok_or_else(missing)?;
    let body = kid(Some(&doc), "body").ok_or_else(missing)?;
    // The first related part of a type, else the conventional path
    let related = |pkg: &mut OpcPackage, kind: &str| -> Result<Option<String>, EngineError> {
        Ok(pkg.rels_of_type(&root, kind)?.into_iter().next().map(|r| r.target))
    };
    let part = |pkg: &mut OpcPackage, kind: &str| -> Result<Option<Arc<XNode>>, EngineError> {
        let target = related(pkg, kind)?.unwrap_or_else(|| format!("word/{kind}.xml"));
        pkg.xml(&target)
    };
    // 2. Styles, numbering and comment ids before any paragraph
    let styles = part(pkg, "styles")?;
    let numbering = part(pkg, "numbering")?;
    let comments_part = part(pkg, "comments")?;
    let mut reader = Reader::new(pkg, root.clone());
    reader.source = source;
    reader.load_styles(styles.as_deref());
    reader.load_numbering(numbering.as_deref());
    let mut comments = BTreeMap::new();
    for (id, comment) in (1u32..).zip(kids(comments_part.as_deref(), Some("comment"))) {
        reader.comment_ids.insert(attr(Some(comment), "id").unwrap_or("").to_owned(), id);
        let author = attr(Some(comment), "author").filter(|a| !a.is_empty()).map(str::to_owned);
        let lines: Vec<String> = kids(Some(comment), Some("p")).iter().map(|p| text_of(Some(p))).collect();
        comments.insert(id, Comment { author, text: lines.join("\n") });
    }
    // 3. Body blocks and the last section
    let mut blocks = Vec::new();
    reader.parse_blocks(body, &mut blocks, 0)?;
    let mut final_section = reader.parse_sect_pr(kid(Some(body), "sectPr"))?;
    // 4. Sections without their own header or footer inherit the previous section's
    inherit_headers(&mut blocks, &mut final_section);
    // 5. Notes: the conventional path counts only when the part is there
    let notes = |reader: &mut Reader<'_, '_>, kind: &str, foot: bool| {
        let fallback = format!("word/{kind}s.xml");
        let target = related(reader.pkg, &format!("{kind}s"))?;
        let target = target.or_else(|| reader.pkg.has(&fallback).then_some(fallback));
        reader.read_notes(target, kind, foot)
    };
    // Footnotes and endnotes read their own parts
    let footnotes = notes(&mut reader, "footnote", true)?;
    let endnotes = notes(&mut reader, "endnote", false)?;
    // Metadata, fonts, settings and the page colour ("auto" = none)
    let core = reader.pkg.xml("docProps/core.xml")?;
    let meta = |name: &str| Some(text_of(kid(core.as_deref(), name))).filter(|t| !t.is_empty());
    let embedded_fonts = read_embedded_fonts(reader.pkg, &root, limits)?;
    let settings = part(reader.pkg, "settings")?;
    let (even_and_odd, hyphenation) = read_settings(settings.as_deref());
    let background = attr(kid(Some(&doc), "background"), "color").and_then(|c| hex6(Some(c)));
    Ok(WordModel {
        blocks,
        final_section,
        footnotes,
        endnotes,
        comments,
        title: meta("title"),
        author: meta("creator"),
        warnings: reader.warnings,
        fonts: reader.fonts,
        source_format: "docx".to_owned(),
        encrypted: false,
        watermark: reader.watermark,
        even_and_odd,
        body_page_count: reader.body_page_count,
        hyphenation,
        background,
        embedded_fonts,
    })
}

/// The section ends of the body, in order, each taking the header and footer variants it lacks from the one before.
fn inherit_headers(blocks: &mut [Block], last: &mut SectionProps) {
    // Only paragraphs end sections
    let ends = blocks.iter_mut().filter_map(|b| match b {
        Block::Para(p) => p.section_end.as_deref_mut(),
        Block::Table(_) => None,
    });
    let mut previous: Option<SectionProps> = None;
    // Each section sees what the one before ended up with
    for section in ends.chain(std::iter::once(last)) {
        if let Some(prev) = &previous {
            // Each variant inherits on its own
            let take = |own: &mut Option<Blocks>, from: &Option<Blocks>| {
                if own.is_none() {
                    own.clone_from(from);
                }
            };
            take(&mut section.header, &prev.header);
            take(&mut section.footer, &prev.footer);
            take(&mut section.first_header, &prev.first_header);
            take(&mut section.first_footer, &prev.first_footer);
            take(&mut section.even_header, &prev.even_header);
            take(&mut section.even_footer, &prev.even_footer);
        }
        previous = Some(section.clone());
    }
}
