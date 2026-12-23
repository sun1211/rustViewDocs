//! PDF colour spaces (ISO 32000-2 §8.6) converted to sRGB bytes: Device*, CalGray and CalRGB (treated as the device
//! space), Lab, ICCBased (by component count: no profile engine), Indexed, Separation, DeviceN and Pattern. CMYK is
//! a blend over the corners of the CMYK cube anchored on process-ink colours, not an ICC profile.
// Ported: $SRC packages/engine-ts/src/pdf/colorspace.ts
// Engine: hayro-interpret color.rs (ColorSpace, MAX_COLOR_SPACE_DEPTH 32)

use std::sync::{Arc, OnceLock};

use vd_contracts::EngineError;
use vd_engine_base::js;

use crate::display::Rgb;
use crate::document::PdfDocument;
use crate::functions::{PdfFunction, parse_function};
use crate::objects::{PdfDict, PdfObj, entry};

/// Nesting limit for colour spaces that contain colour spaces.
const MAX_DEPTH: u32 = 8;

/// A colour space: component count, initial colour and conversion to sRGB.
#[derive(Debug)]
pub struct ColorSpace {
    /// Number of colour components (0 for a bare Pattern space).
    pub n: usize,
    /// Initial colour (ISO 32000-2 Table 74).
    pub initial: Vec<f64>,
    pub kind: SpaceKind,
}

/// The family with what its conversion needs.
#[derive(Debug)]
pub enum SpaceKind {
    Gray,
    Rgb,
    Cmyk,
    /// Uncoloured patterns are painted over the underlying space.
    Pattern(Option<Arc<ColorSpace>>),
    Lab {
        white: Vec<f64>,
        a: [f64; 2],
        b: [f64; 2],
    },
    Indexed(Vec<Rgb>),
    Tint(Box<Tint>),
}

/// Separation or DeviceN: tints through a function into an alternate space.
#[derive(Debug)]
pub struct Tint {
    alt: Arc<ColorSpace>,
    function: Option<PdfFunction>,
    all_none: bool,
    /// One-component spaces keep their 256 tints once computed.
    cache: Option<Vec<OnceLock<Rgb>>>,
}

/// A value in 0..1; anything that is not a number is 0.
fn clamp01(x: f64) -> f64 {
    // Both ends first; NaN fails each test and falls through to 0
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    // A finite value inside the range is kept
    } else if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// A 0..1 component as a byte.
fn byte(x: f64) -> u8 {
    js::to_u8(js::round(clamp01(x) * 255.0))
}

/// Component `i`, 0 when the colour has fewer.
fn at(c: &[f64], i: usize) -> f64 {
    c.get(i).copied().unwrap_or(0.0)
}

/// Corner colours of the CMYK cube at K = 0, indexed by c + 2m + 4y.
const CMY_CORNERS: [[f64; 3]; 8] = [
    [255.0, 255.0, 255.0],
    [0.0, 174.0, 239.0],
    [236.0, 0.0, 140.0],
    [46.0, 49.0, 146.0],
    [255.0, 242.0, 0.0],
    [0.0, 166.0, 81.0],
    [237.0, 28.0, 36.0],
    [54.0, 52.0, 53.0],
];
/// Black ink at 100 %: the darkest a K channel gets.
const K_BLACK: [f64; 3] = [35.0, 31.0, 32.0];

/// CMYK to sRGB: trilinear blend of the CMY corners, darkened towards process black by K.
#[must_use]
pub fn cmyk_to_rgb(c: f64, m: f64, y: f64, k: f64) -> Rgb {
    let (cc, mm, yy, kk) = (clamp01(c), clamp01(m), clamp01(y), clamp01(k));
    let mut out = [0.0; 3];
    // Weight of each of the eight CMY corners is the product of per-axis weights
    for (i, corner) in CMY_CORNERS.iter().enumerate() {
        let part = |bit: usize, v: f64| if i & bit != 0 { v } else { 1.0 - v };
        let w = part(1, cc) * part(2, mm) * part(4, yy);
        if w == 0.0 {
            continue;
        }
        for (o, v) in out.iter_mut().zip(corner) {
            *o += w * v;
        }
    }
    // K scales each channel towards the black ink colour
    // Black ink is not pure black, so K never reaches 0
    let dark = |o: f64, black: f64| js::to_u8(js::round(o * (1.0 - kk * (1.0 - black / 255.0))));
    let [r, g, b] = out;
    let [kr, kg, kb] = K_BLACK;
    [dark(r, kr), dark(g, kg), dark(b, kb)]
}

impl ColorSpace {
    fn new(initial: Vec<f64>, kind: SpaceKind) -> Arc<Self> {
        Arc::new(Self { n: initial.len(), initial, kind })
    }

    /// Gray: one component.
    #[must_use]
    pub fn gray() -> Arc<Self> {
        Self::new(vec![0.0], SpaceKind::Gray)
    }

    /// RGB: three components.
    #[must_use]
    pub fn rgb() -> Arc<Self> {
        Self::new(vec![0.0; 3], SpaceKind::Rgb)
    }

    /// CMYK: four components; the initial colour is black.
    #[must_use]
    pub fn cmyk() -> Arc<Self> {
        Self::new(vec![0.0, 0.0, 0.0, 1.0], SpaceKind::Cmyk)
    }

    /// Whether this is a pattern space.
    #[must_use]
    pub fn is_pattern(&self) -> bool {
        matches!(self.kind, SpaceKind::Pattern(_))
    }

    /// The underlying space of a pattern space.
    #[must_use]
    pub fn under(&self) -> Option<&Arc<ColorSpace>> {
        // Only a pattern space has one
        match &self.kind {
            SpaceKind::Pattern(under) => under.as_ref(),
            _ => None,
        }
    }

    /// sRGB for components in the space's natural ranges (Lab: L 0..100 and a, b ranges; Indexed: the index).
    #[must_use]
    pub fn to_rgb(&self, c: &[f64]) -> Rgb {
        match &self.kind {
            // Missing components read as 0
            SpaceKind::Gray => [byte(at(c, 0)); 3],
            SpaceKind::Rgb => [byte(at(c, 0)), byte(at(c, 1)), byte(at(c, 2))],
            SpaceKind::Cmyk => cmyk_to_rgb(at(c, 0), at(c, 1), at(c, 2), at(c, 3)),
            SpaceKind::Pattern(under) => under.as_ref().map_or([0; 3], |u| u.to_rgb(c)),
            SpaceKind::Lab { white, a, b } => lab_to_rgb(white, *a, *b, c),
            // The index is clamped into the palette
            SpaceKind::Indexed(palette) => {
                let top = palette.len().saturating_sub(1) as f64;
                let i = js::round(at(c, 0)).min(top).max(0.0);
                palette.get(i as usize).copied().unwrap_or([0; 3])
            }
            SpaceKind::Tint(tint) => tint.to_rgb(c),
        }
    }

    /// The default /Decode ranges for an image with `bpc` bits per sample, one (min, max) per component.
    #[must_use]
    pub fn decode_default(&self, bpc: u32) -> Vec<(f64, f64)> {
        // Lab and Indexed samples are not fractions of 1
        match &self.kind {
            SpaceKind::Pattern(_) => Vec::new(),
            SpaceKind::Lab { a, b, .. } => vec![(0.0, 100.0), (a[0], a[1]), (b[0], b[1])],
            SpaceKind::Indexed(_) => vec![(0.0, js::pow(2.0, f64::from(bpc)) - 1.0)],
            _ => vec![(0.0, 1.0); self.n],
        }
    }
}

/// Lab through XYZ (D50 adapted) to sRGB.
fn lab_to_rgb(white: &[f64], a_range: [f64; 2], b_range: [f64; 2], c: &[f64]) -> Rgb {
    let lightness = at(c, 0).clamp(0.0, 100.0);
    let a = at(c, 1).min(a_range[1]).max(a_range[0]);
    let b = at(c, 2).min(b_range[1]).max(b_range[0]);
    // Inverse of the Lab companding function
    let g = |t: f64| if t >= 6.0 / 29.0 { t * t * t } else { (108.0 / 841.0) * (t - 4.0 / 29.0) };
    let gamma = |v: f64| if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * js::pow(v, 1.0 / 2.4) - 0.055 };
    // Lab to XYZ relative to the white point
    let m = (lightness + 16.0) / 116.0;
    let wp = |i: usize| white.get(i).copied().unwrap_or(1.0);
    let x = wp(0) * g(m + a / 500.0);
    let y = wp(1) * g(m);
    let z = wp(2) * g(m - b / 200.0);
    // XYZ (D50) to linear sRGB (Bradford-adapted matrix), then the sRGB transfer curve
    let lr = 3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z;
    let lg = -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454 * z;
    let lb = 0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z;
    [byte(gamma(clamp01(lr))), byte(gamma(clamp01(lg))), byte(gamma(clamp01(lb)))]
}

impl Tint {
    fn convert(&self, c: &[f64]) -> Rgb {
        // Without a usable tint function a Separation reads as a gray ramp (full tint = black)
        match &self.function {
            Some(f) => self.alt.to_rgb(&f.eval(c)),
            None => [u8::MAX.saturating_sub(byte(at(c, 0))); 3],
        }
    }

    fn to_rgb(&self, c: &[f64]) -> Rgb {
        // "None" colorants mark nothing: white
        if self.all_none {
            return [255; 3];
        }
        // The function can be a program: each of the 256 tints is computed once
        let Some(cache) = &self.cache else { return self.convert(c) };
        let key = js::round(clamp01(at(c, 0)) * 255.0);
        match cache.get(key as usize) {
            Some(slot) => *slot.get_or_init(|| self.convert(&[key / 255.0])),
            None => self.convert(c),
        }
    }
}

/// Lab with its white point and ranges.
fn lab_space(doc: &PdfDocument, d: &PdfDict) -> Result<Arc<ColorSpace>, EngineError> {
    let numbers = |key: &str, other: f64| -> Result<Option<Vec<f64>>, EngineError> {
        Ok(doc.array(d, key)?.map(|a| a.iter().take(8).map(|x| x.number().unwrap_or(other)).collect()))
    };
    // Missing entries fall back to D50 and the default a and b ranges
    let white = numbers("WhitePoint", 1.0)?.unwrap_or_else(|| vec![0.9642, 1.0, 0.8249]);
    let r = numbers("Range", 0.0)?.unwrap_or_else(|| vec![-100.0, 100.0, -100.0, 100.0]);
    let get = |i: usize, other: f64| r.get(i).copied().unwrap_or(other);
    let a = [get(0, -100.0), get(1, 100.0)];
    let b = [get(2, -100.0), get(3, 100.0)];
    // Black, with a and b as near zero as their ranges allow
    let initial = vec![0.0, a[1].min(0.0).max(a[0]), b[1].min(0.0).max(b[0])];
    Ok(ColorSpace::new(initial, SpaceKind::Lab { white, a, b }))
}

/// Indexed: a palette of at most 256 colours in a base space.
fn indexed_space(
    doc: &PdfDocument,
    a: &[PdfObj],
    depth: u32,
    resources: Option<&PdfDict>,
) -> Result<Option<Arc<ColorSpace>>, EngineError> {
    let item = |i: usize| a.get(i).unwrap_or(&PdfObj::Null);
    let base = space(doc, item(1), resources, depth.saturating_add(1))?;
    // hival is the largest index; the palette has hival + 1 entries (at most 256)
    let hival = doc.resolve(item(2))?.number().unwrap_or(0.0).trunc();
    let Some(base) = base.filter(|b| b.n >= 1 && (0.0..=255.0).contains(&hival)) else { return Ok(None) };
    // The palette is a string or a stream of base-space components, one byte each
    let table = match doc.resolve(item(3))? {
        PdfObj::String(bytes) => bytes.to_vec(),
        PdfObj::Stream(s) => doc.bytes_up_to(&s, 1 << 20)?,
        _ => Vec::new(),
    };
    let decode = base.decode_default(8);
    // Each entry's bytes are scaled into the base space's natural ranges
    let palette = (0..=hival as usize)
        .map(|i| {
            let comps: Vec<f64> = (0..base.n)
                .map(|j| {
                    let v = f64::from(table.get(i.saturating_mul(base.n).saturating_add(j)).copied().unwrap_or(0));
                    let (lo, hi) = decode.get(j).copied().unwrap_or((0.0, 1.0));
                    lo + (v / 255.0) * (hi - lo)
                })
                .collect();
            base.to_rgb(&comps)
        })
        .collect();
    Ok(Some(ColorSpace::new(vec![0.0], SpaceKind::Indexed(palette))))
}

/// Separation and DeviceN.
fn tint_space(
    doc: &PdfDocument,
    separation: bool,
    a: &[PdfObj],
    depth: u32,
    resources: Option<&PdfDict>,
) -> Result<Option<Arc<ColorSpace>>, EngineError> {
    let item = |i: usize| a.get(i).unwrap_or(&PdfObj::Null);
    let first = doc.resolve(item(1))?;
    // A DeviceN lists its colorants; anything that is no list counts as one
    let names: Option<Vec<PdfObj>> = match (separation, &first) {
        (true, _) => Some(vec![first.clone()]),
        (false, PdfObj::Array(list)) => Some(list.to_vec()),
        (false, PdfObj::Null) => Some(Vec::new()),
        _ => None,
    };
    // Anything but 1 to 32 colorants is no usable space
    let n = names.as_ref().map_or(1, Vec::len);
    let alt = space(doc, item(2), resources, depth.saturating_add(1))?;
    let function = parse_function(doc, item(3))?;
    let Some(alt) = alt.filter(|_| (1..=32).contains(&n)) else { return Ok(None) };
    // A space of only /None colorants paints nothing
    let all_none = names.is_some_and(|list| list.iter().all(|x| x.as_name() == Some("None")));
    let cache = (n == 1).then(|| (0..256).map(|_| OnceLock::new()).collect());
    let tint = Tint { alt, function, all_none, cache };
    Ok(Some(ColorSpace::new(vec![1.0; n], SpaceKind::Tint(Box::new(tint)))))
}

/// The device space a family name stands for.
fn device_space(name: &str) -> Option<Arc<ColorSpace>> {
    // The calibrated spaces are read as their device spaces
    match name {
        "DeviceGray" | "G" | "CalGray" => Some(ColorSpace::gray()),
        "DeviceRGB" | "RGB" | "CalRGB" => Some(ColorSpace::rgb()),
        "DeviceCMYK" | "CMYK" => Some(ColorSpace::cmyk()),
        _ => None,
    }
}

/// The colour space named by `/Name` or an array, custom names looked up in the resources' /ColorSpace dictionary.
///
/// # Errors
/// A typed error from loading the objects it is made of.
pub fn parse_color_space(
    doc: &PdfDocument,
    obj: &PdfObj,
    resources: Option<&PdfDict>,
) -> Result<Option<Arc<ColorSpace>>, EngineError> {
    space(doc, obj, resources, 0)
}

fn space(
    doc: &PdfDocument,
    obj: &PdfObj,
    resources: Option<&PdfDict>,
    depth: u32,
) -> Result<Option<Arc<ColorSpace>>, EngineError> {
    // Nesting (and a name that maps to itself) ends here
    if depth > MAX_DEPTH {
        return Ok(None);
    }
    let o = doc.resolve(obj)?;
    if let Some(name) = o.as_name() {
        if let Some(device) = device_space(name) {
            return Ok(Some(device));
        }
        if name == "Pattern" {
            return Ok(Some(ColorSpace::new(Vec::new(), SpaceKind::Pattern(None))));
        }
        // A resource name
        let Some(spaces) = resources.map(|r| doc.dict(entry(r, "ColorSpace"))).transpose()?.flatten() else {
            return Ok(None);
        };
        return match spaces.get(name) {
            Some(found) => space(doc, found, resources, depth.saturating_add(1)),
            None => Ok(None),
        };
    }
    // Anything that is neither a name nor a non-empty array is no colour space
    let Some(items) = o.as_array().filter(|a| !a.is_empty()) else { return Ok(None) };
    let item = |i: usize| items.get(i).unwrap_or(&PdfObj::Null);
    // The first element names the family; the rest are its parameters
    let head = doc.resolve(item(0))?;
    let Some(head) = head.as_name() else { return Ok(None) };
    match head {
        "Lab" => doc.dict(item(1))?.map(|d| lab_space(doc, &d)).transpose(),
        // No profile engine: the component count picks the device space
        "ICCBased" => {
            let n = match doc.resolve(item(1))? {
                PdfObj::Stream(s) => doc.num(&s.dict, "N")?,
                _ => None,
            };
            Ok(match n {
                Some(1.0) => Some(ColorSpace::gray()),
                Some(3.0) => Some(ColorSpace::rgb()),
                Some(4.0) => Some(ColorSpace::cmyk()),
                _ => None,
            })
        }
        "Indexed" | "I" => indexed_space(doc, items, depth, resources),
        "Separation" => tint_space(doc, true, items, depth, resources),
        "DeviceN" => tint_space(doc, false, items, depth, resources),
        "Pattern" => {
            let under = match items.get(1) {
                Some(o) => space(doc, o, resources, depth.saturating_add(1))?,
                None => None,
            };
            let initial = under.as_ref().map_or_else(Vec::new, |u| u.initial.clone());
            Ok(Some(ColorSpace::new(initial, SpaceKind::Pattern(under))))
        }
        // Here a Cal space keeps its family; the abbreviations of the other names are the same
        other => Ok(device_space(other)),
    }
}
