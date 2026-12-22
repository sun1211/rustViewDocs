//! The font registry, Office-font substitution and text measurement (`$SRC` `fonts/font-db.ts`). One per engine; a
//! document with embedded fonts gets a child of it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use vd_contracts::{FontFile, FontStyle};

use super::truetype::Font;
use crate::scene::FontSpec;

/// Office family (lower case) to the open family with the same metrics.
#[rustfmt::skip]
pub const SUBSTITUTES: &[(&str, &str)] = &[
    ("calibri", "Carlito"), ("calibri light", "Carlito"), ("aptos", "Carlito"), ("segoe ui", "Carlito"), ("tahoma", "Carlito"),
    ("verdana", "Carlito"), ("candara", "Carlito"), ("corbel", "Carlito"),
    ("cambria", "Caladea"), ("georgia", "Caladea"), ("garamond", "Caladea"), ("palatino", "Caladea"),
    ("palatino linotype", "Caladea"), ("constantia", "Caladea"), ("book antiqua", "Caladea"),
    ("arial", "Liberation Sans"), ("helvetica", "Liberation Sans"), ("arial narrow", "Liberation Sans"),
    ("century gothic", "Liberation Sans"), ("franklin gothic", "Liberation Sans"), ("trebuchet ms", "Liberation Sans"),
    ("gill sans mt", "Liberation Sans"),
    ("times new roman", "Liberation Serif"), ("times", "Liberation Serif"),
    ("courier new", "Liberation Mono"), ("courier", "Liberation Mono"), ("consolas", "Liberation Mono"),
    ("lucida console", "Liberation Mono"),
];

/// Stand-ins for symbols that no registered face draws: the closest character the text faces carry.
#[rustfmt::skip]
const LOOKALIKE: &[(u32, u32)] = &[
    (0x2610, 0x25a1), (0x2611, 0x25a0), (0x2612, 0x25a0), (0x2713, 0x221a), (0x2714, 0x221a), (0x2717, 0xd7), (0x2718, 0xd7),
    (0x27a2, 0x25ba), (0x27a4, 0x25ba), (0x21e8, 0x25ba), (0x2794, 0x25ba), (0x2756, 0x2666), (0x25c6, 0x2666), (0x25c7, 0x25ca),
    (0x2605, 0x2a), (0x2606, 0x2a), (0x2751, 0x25a1), (0x2752, 0x25a1), (0x21d2, 0x2192), (0x21d4, 0x2194), (0x2205, 0xd8),
];

/// Families tried first, in this order, for a character a face lacks.
const FALLBACK_ORDER: [&str; 7] = [
    "liberation sans",
    "liberation serif",
    "liberation mono",
    "carlito",
    "caladea",
    "noto sans symbols 2",
    "noto sans math",
];

/// A face and the styles that have to be synthesised because the family lacks them.
#[derive(Clone, Debug)]
pub struct Face {
    pub font: Arc<Font>,
    pub synthetic_bold: bool,
    pub synthetic_italic: bool,
}

/// A glyph borrowed from another face.
#[derive(Clone, Debug)]
pub struct Fallback {
    pub font: Arc<Font>,
    pub glyph: u16,
}

/// Ascent, descent and line gap in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertical {
    pub ascent: f64,
    pub descent: f64,
    pub line_gap: f64,
}

/// Bit 0 bold, bit 1 italic.
fn style(bold: bool, italic: bool) -> u8 {
    u8::from(bold) | (u8::from(italic) << 1)
}

/// The faces of one family, in the order their styles were first registered.
#[derive(Default)]
struct Family(Vec<(u8, Arc<Font>)>);

impl Family {
    fn get(&self, style: u8) -> Option<&Arc<Font>> {
        self.0.iter().find(|(s, _)| *s == style).map(|(_, font)| font)
    }

    fn set(&mut self, style: u8, font: Arc<Font>) {
        // A style added again replaces the face but keeps its place
        match self.0.iter_mut().find(|(s, _)| *s == style) {
            Some(held) => held.1 = font,
            None => self.0.push((style, font)),
        }
    }

    /// The face of the style, or the closest one with what has to be synthesised.
    fn face(&self, bold: bool, italic: bool) -> Option<Face> {
        if let Some(font) = self.get(style(bold, italic)) {
            return Some(Face { font: font.clone(), synthetic_bold: false, synthetic_italic: false });
        }
        // Same slant first, then the same weight, then the regular face, then any
        // Without the exact style a neighbour is used and the rest drawn by the painter
        let base = self
            .get(style(false, italic))
            .or_else(|| self.get(style(bold, false)))
            .or_else(|| self.get(0))
            .or_else(|| self.0.first().map(|(_, font)| font))?;
        Some(Face { synthetic_bold: bold && !base.bold, synthetic_italic: italic && !base.italic, font: base.clone() })
    }
}

type Faces = [Option<Option<Face>>; 4];

/// Registered fonts by family and style.
#[derive(Default)]
pub struct FontDb {
    parent: Option<Arc<FontDb>>,
    /// Families by lower-case name, in registration order.
    families: Vec<(String, Family)>,
    ids: HashSet<String>,
    /// Answers by the family as the caller wrote it, then by style: layout asks for the same few millions of times.
    resolved: Mutex<HashMap<String, Faces>>,
    fallbacks: Mutex<BTreeMap<(u32, u8), Option<Fallback>>>,
}

impl FontDb {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A database for one document: its embedded fonts first, then everything here. Returns this one when there is
    /// nothing to add; embedded fonts never leak into other documents.
    #[must_use]
    pub fn with_document_fonts(self: &Arc<Self>, fonts: &[FontFile]) -> Arc<Self> {
        let mut child = Self { parent: Some(self.clone()), ..Self::default() };
        if child.add(fonts) > 0 { Arc::new(child) } else { self.clone() }
    }

    fn family(&self, name: &str) -> Option<&Family> {
        self.families.iter().find(|(n, _)| n == name).map(|(_, family)| family)
    }

    /// Adds fonts, skipping those already added (by id) and those that do not parse. Returns how many were added.
    pub fn add(&mut self, fonts: &[FontFile]) -> usize {
        let mut added = 0usize;
        for file in fonts {
            if self.ids.contains(&file.id) {
                continue;
            }
            // CFF-only or damaged fonts are ignored: text falls back to another family
            let Ok(font) = Font::parse(file.bytes.clone(), false) else { continue };
            let name = file.family.to_lowercase();
            let bold = matches!(file.style, FontStyle::Bold | FontStyle::BoldItalic);
            let italic = matches!(file.style, FontStyle::Italic | FontStyle::BoldItalic);
            let at = self.families.iter().position(|(n, _)| *n == name).unwrap_or_else(|| {
                self.families.push((name, Family::default()));
                self.families.len().saturating_sub(1)
            });
            if let Some((_, family)) = self.families.get_mut(at) {
                family.set(style(bold, italic), Arc::new(font));
            }
            // An id is taken only once its font has been accepted
            self.ids.insert(file.id.clone());
            added = added.saturating_add(1);
        }
        // New fonts can change earlier answers
        self.resolved.get_mut().unwrap_or_else(PoisonError::into_inner).clear();
        self.fallbacks.get_mut().unwrap_or_else(PoisonError::into_inner).clear();
        added
    }

    /// Whether the family itself, not a substitute, is registered.
    #[must_use]
    pub fn has(&self, family: &str) -> bool {
        let name = family.to_lowercase();
        self.family(&name).is_some() || self.parent.as_ref().is_some_and(|p| p.has(family))
    }

    /// The face for a request: the family, its metric substitute, a generic of its class, then any font.
    #[must_use]
    pub fn resolve(&self, family: &str, bold: bool, italic: bool) -> Option<Face> {
        let slot = usize::from(style(bold, italic));
        let mut resolved = self.resolved.lock().unwrap_or_else(PoisonError::into_inner);
        // A hit needs no lower-casing
        if let Some(face) = resolved.get(family).and_then(|faces| faces.get(slot)).and_then(Clone::clone) {
            return face;
        }
        // Misses are remembered too
        let face = self.search(family, bold, italic);
        if let Some(to) = resolved.entry(family.to_owned()).or_default().get_mut(slot) {
            *to = Some(face.clone());
        }
        face
    }

    fn search(&self, family: &str, bold: bool, italic: bool) -> Option<Face> {
        let name = family.to_lowercase();
        // A document database answers only for its own families
        if let Some(parent) = &self.parent {
            let own = self.family(&name).and_then(|f| f.face(bold, italic));
            return own.or_else(|| parent.resolve(family, bold, italic));
        }
        // The generic follows words in the family name
        let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
        let serif = has(&["serif", "times", "roman", "georgia", "garamond", "cambria", "book"]) && !has(&["sans"]);
        let generic = match () {
            () if has(&["mono", "courier", "consol"]) => "liberation mono",
            () if serif => "liberation serif",
            () => "carlito",
        };
        let substitute = SUBSTITUTES.iter().find(|(from, _)| *from == name).map(|(_, to)| to.to_lowercase());
        // In order of preference; then whatever is registered
        let wanted = [Some(name.as_str()), substitute.as_deref(), Some(generic), Some("liberation sans")];
        let any = self.families.iter().map(|(n, _)| n.as_str());
        wanted
            .into_iter()
            .flatten()
            .chain(any)
            .filter(|n| !n.is_empty())
            .find_map(|n| self.family(n)?.face(bold, italic))
    }

    /// A glyph for a character the `primary` face lacks: the same character from another face, else a lookalike.
    #[must_use]
    pub fn glyph_fallback(&self, cp: u32, primary: &Arc<Font>, bold: bool, italic: bool) -> Option<Fallback> {
        // Controls and spaces never borrow: their missing glyph is never drawn
        if cp <= 0x20 {
            return None;
        }
        let key = (cp, style(bold, italic));
        let mut fallbacks = self.fallbacks.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = fallbacks.get(&key) {
            return known.clone();
        }
        // The character itself from another face, then a lookalike from the requested face or any
        let found = self.find_glyph(cp, bold, italic).or_else(|| {
            let alike = LOOKALIKE.iter().find(|(from, _)| *from == cp)?.1;
            match primary.glyph_id(alike) {
                0 => self.find_glyph(alike, bold, italic),
                glyph => Some(Fallback { font: primary.clone(), glyph }),
            }
        });
        // Misses are remembered too
        fallbacks.insert(key, found.clone());
        found
    }

    /// The first face, preferred families first, that has the character in the closest style.
    fn find_glyph(&self, cp: u32, bold: bool, italic: bool) -> Option<Fallback> {
        // Preferred families, then the others in registration order
        let preferred = FALLBACK_ORDER.iter().filter_map(|&n| self.family(n));
        let others = self.families.iter().filter(|(n, _)| !FALLBACK_ORDER.contains(&n.as_str())).map(|(_, f)| f);
        let found = preferred.chain(others).find_map(|family| {
            let font =
                family.get(style(bold, italic)).or_else(|| family.get(0)).or_else(|| Some(&family.0.first()?.1))?;
            match font.glyph_id(cp) {
                0 => None,
                glyph => Some(Fallback { font: font.clone(), glyph }),
            }
        });
        // A document database ends with its parent's faces
        found.or_else(|| self.parent.as_ref()?.find_glyph(cp, bold, italic))
    }

    /// The requested families that are not registered themselves, sorted as `$SRC` sorts them.
    #[must_use]
    pub fn missing<'a>(&self, requested: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = requested
            .into_iter()
            .filter(|f| !f.is_empty() && !f.starts_with('+') && !self.has(f))
            .map(str::to_owned)
            .collect();
        // UTF-16 order, which is how JavaScript compares strings
        out.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        // A family asked for twice is reported once
        out.dedup();
        out
    }

    /// Calls `edge` with the running width after each character of `text`, and returns the total width.
    fn walk(&self, text: &str, font: &FontSpec, mut edge: impl FnMut(char, f64)) -> f64 {
        let Some(face) = self.resolve(&font.family, font.bold, font.italic) else {
            // No font registered at all: typical widths
            let mut ems = 0.0;
            for c in text.chars() {
                ems += heuristic_advance(c);
                edge(c, ems * font.size);
            }
            return ems * font.size;
        };
        let tt = &face.font;
        let scale = font.size / f64::from(tt.units_per_em);
        // Widths in font units are whole numbers, so their sum is exact
        let (mut units, mut borrowed, mut count, mut total) = (0.0, 0.0, 0.0, 0.0);
        let mut previous = None;
        for c in text.chars() {
            let cp = u32::from(c);
            let glyph = tt.glyph_id(cp);
            count += 1.0;
            // A character the face lacks is measured in the face that will draw it, with no kerning across faces
            let fallback = (glyph == 0).then(|| self.glyph_fallback(cp, tt, font.bold, font.italic)).flatten();
            if let Some(other) = fallback {
                let advance = f64::from(other.font.advance(other.glyph));
                borrowed += advance * (font.size / f64::from(other.font.units_per_em));
                previous = None;
            } else {
                if let Some(previous) = previous.filter(|_| tt.has_kerning()) {
                    units += f64::from(tt.kerning(previous, glyph));
                }
                units += f64::from(tt.advance(glyph));
                previous = Some(glyph);
            }
            // Synthetic bold widens each glyph by about 2 % of the size
            let bold = if face.synthetic_bold { count * font.size * 0.02 } else { 0.0 };
            total = units * scale + borrowed + bold;
            edge(c, total);
        }
        total
    }

    /// The advance width of `text` in points.
    #[must_use]
    pub fn measure(&self, text: &str, font: &FontSpec) -> f64 {
        self.walk(text, font, |_, _| {})
    }

    /// The boundaries of the UTF-16 units of `text` from x = 0; a surrogate pair has its boundary twice.
    #[must_use]
    pub fn edges(&self, text: &str, font: &FontSpec) -> Vec<f64> {
        let mut out = vec![0.0];
        // Offsets leave the engine in UTF-16 units
        self.walk(text, font, |c, x| out.extend(std::iter::repeat_n(x, c.len_utf16())));
        out
    }

    /// Ascent, descent and line gap for a font size.
    #[must_use]
    pub fn vertical(&self, font: &FontSpec) -> Vertical {
        match self.resolve(&font.family, font.bold, font.italic) {
            // Without fonts: the proportions of an Office sans
            None => Vertical { ascent: font.size * 0.9, descent: font.size * 0.25, line_gap: font.size * 0.07 },
            // Font units scaled to points; the descender is negative in the file
            Some(face) => {
                let k = font.size / f64::from(face.font.units_per_em);
                Vertical {
                    ascent: f64::from(face.font.ascender) * k,
                    descent: -f64::from(face.font.descender) * k,
                    line_gap: f64::from(face.font.line_gap.max(0)) * k,
                }
            }
        }
    }
}

/// The advance of a character in em for a generic proportional font.
#[must_use]
pub fn heuristic_advance(c: char) -> f64 {
    match c {
        // East Asian characters are full width
        _ if u32::from(c) >= 0x2e80 => 1.0,
        // Spaces and narrow punctuation, then wide letters and capitals
        ' ' => 0.28,
        _ if "il.,;:'|!".contains(c) => 0.25,
        _ if "fjtrI()[]-".contains(c) => 0.33,
        _ if "mwMW@%".contains(c) => 0.82,
        'A'..='Z' => 0.62,
        _ => 0.5,
    }
}
