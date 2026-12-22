//! Theme colours and fonts, colour resolution, fills and lines for DrawingML (`$SRC` `slides/theme.ts`).

use std::collections::HashMap;

use vd_engine_base::color::{apply_lum, hex6, mix};
use vd_engine_base::js;
use vd_engine_base::package::xml::{XNode, attr, kid, kids, num_attr, path};
use vd_engine_base::scene::{Gradient, GradientStop};

/// EMU per point.
pub(crate) const EMU_PER_PT: f64 = 12_700.0;

const SCHEME: [(&str, &str); 12] = [
    ("dk1", "000000"),
    ("lt1", "ffffff"),
    ("dk2", "44546a"),
    ("lt2", "e7e6e6"),
    ("accent1", "4472c4"),
    ("accent2", "ed7d31"),
    ("accent3", "a5a5a5"),
    ("accent4", "ffc000"),
    ("accent5", "5b9bd5"),
    ("accent6", "70ad47"),
    ("hlink", "0563c1"),
    ("folHlink", "954f72"),
];

/// The preset colour names `$SRC` knows; others are black.
fn preset_color(name: &str) -> &'static str {
    // Only the names v1.0 lists
    match name {
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "gray" | "grey" => "#808080",
        "orange" => "#ffa500",
        "purple" => "#800080",
        // Black is also the fallback
        _ => "#000000",
    }
}

/// A document theme: scheme colours, the two fonts and the logical colour map.
#[derive(Clone, Debug)]
pub struct Theme {
    pub colors: HashMap<String, String>,
    pub major: String,
    pub minor: String,
    pub clr_map: HashMap<String, String>,
}

impl Theme {
    /// Reads a theme part and the master's colour map; missing entries get Office's defaults.
    #[must_use]
    pub fn parse(theme: Option<&XNode>, clr_map: Option<&XNode>) -> Self {
        let scheme = path(theme, &["themeElements", "clrScheme"]);
        let colors = SCHEME
            .iter()
            .map(|&(name, fallback)| {
                // Explicit hex, else the last value a system colour had
                let el = kids(kid(scheme, name), None).first().copied();
                let value = hex6(attr(el, "val").or_else(|| attr(el, "lastClr")));
                (name.to_owned(), value.unwrap_or_else(|| format!("#{fallback}")))
            })
            .collect();
        // Office fonts when the theme names none
        let fonts = path(theme, &["themeElements", "fontScheme"]);
        let font = |which: &str, fallback: &str| {
            attr(path(fonts, &[which, "latin"]), "typeface").filter(|f| !f.is_empty()).unwrap_or(fallback).to_owned()
        };
        // The master maps logical names (bg1, tx1) to scheme colours
        let mut map: HashMap<String, String> = [("bg1", "lt1"), ("tx1", "dk1"), ("bg2", "lt2"), ("tx2", "dk2")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        if let Some(node) = clr_map {
            map.extend(node.attrs.iter().cloned());
        }
        Self { colors, major: font("majorFont", "Calibri Light"), minor: font("minorFont", "Calibri"), clr_map: map }
    }

    /// The colour a scheme or logical name stands for.
    #[must_use]
    pub fn scheme_color(&self, name: &str) -> Option<&str> {
        let mapped = self.clr_map.get(name).map_or(name, String::as_str);
        self.colors.get(mapped).map(String::as_str)
    }
}

/// Alpha as the last two hex digits, written the way `toString(16).padStart(2, "0")` does.
fn alpha_hex(alpha: f64) -> String {
    // Rounded to a byte value
    let value = js::round(alpha * 255.0);
    let text = format!("{:x}", js::to_u32(value.abs()));
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{:0>2}", format!("{sign}{text}"))
}

/// The colour of an element holding a colour child (`srgbClr`, `schemeClr`, ...) with its modifiers.
#[must_use]
pub fn color_of(holder: Option<&XNode>, theme: &Theme, ph_color: Option<&str>) -> Option<String> {
    // The first colour-typed child is the colour
    let names = ["srgbClr", "schemeClr", "sysClr", "prstClr", "scrgbClr", "hslClr"];
    let c = kids(holder, None).into_iter().find(|k| names.contains(&k.name.as_str()))?;
    let value = c.attr("val");
    let mut base = match c.name.as_str() {
        "srgbClr" => hex6(value),
        "sysClr" => hex6(c.attr("lastClr"))
            .or_else(|| Some(if value == Some("window") { "#ffffff" } else { "#000000" }.to_owned())),
        "prstClr" => Some(preset_color(value.unwrap_or_default()).to_owned()),
        // "phClr" is the colour the context supplies, such as a style reference's
        "schemeClr" => match value.unwrap_or_default() {
            "phClr" => ph_color.map(str::to_owned),
            name => theme.scheme_color(name).map(str::to_owned),
        },
        _ => None,
    }
    .filter(|b| !b.is_empty())?;
    let mut alpha = None;
    // Transforms in document order
    for m in c.elements() {
        let v = num_attr(Some(m), "val").unwrap_or(100_000.0) / 100_000.0;
        match m.name.as_str() {
            "lumMod" => base = apply_lum(&base, v, 0.0),
            "lumOff" => base = apply_lum(&base, 1.0, v),
            "tint" => base = mix(&base, "#ffffff", 1.0 - v),
            "shade" => base = mix(&base, "#000000", 1.0 - v),
            "alpha" => alpha = Some(v),
            _ => {}
        }
    }
    // Alpha is appended as two more hex digits
    if let Some(alpha) = alpha.filter(|&a| a < 1.0) {
        base.push_str(&alpha_hex(alpha));
    }
    Some(base)
}

/// Source crop as fractions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FillCrop {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

impl FillCrop {
    /// `a:srcRect`, stored in thousandths of a percent of each edge.
    pub(crate) fn read(src_rect: &XNode) -> Self {
        let edge = |n: &str| num_attr(Some(src_rect), n).unwrap_or(0.0) / 100_000.0;
        Self { l: edge("l"), t: edge("t"), r: edge("r"), b: edge("b") }
    }
}

/// A shape fill that is stated; a shape without one inherits.
#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Solid(String),
    Gradient(Gradient),
    Picture { rid: String, crop: Option<FillCrop> },
    None,
}

/// A linear gradient: angle in 60000ths of a degree, stops in thousandths of a percent.
fn gradient_fill(node: &XNode, theme: &Theme, ph_color: Option<&str>) -> Option<Fill> {
    // Stops without a colour are dropped
    let stops: Vec<GradientStop> = kids(kid(Some(node), "gsLst"), Some("gs"))
        .into_iter()
        .filter_map(|g| {
            let color = color_of(Some(g), theme, ph_color)?;
            Some(GradientStop { pos: num_attr(Some(g), "pos").unwrap_or(0.0) / 100_000.0, color })
        })
        .collect();
    // One stop is a solid colour
    match stops.as_slice() {
        [] => None,
        [only] => Some(Fill::Solid(only.color.clone())),
        _ => Some(Fill::Gradient(Gradient {
            angle: num_attr(kid(Some(node), "lin"), "ang").unwrap_or(0.0) / 60_000.0,
            stops,
        })),
    }
}

/// The fill of a `spPr`-like node; the first fill element decides.
#[must_use]
pub fn fill_of(sp: Option<&XNode>, theme: &Theme, ph_color: Option<&str>) -> Option<Fill> {
    // Elements that are not fills are passed over
    for k in kids(sp, None) {
        match k.name.as_str() {
            "noFill" => return Some(Fill::None),
            "solidFill" => return color_of(Some(k), theme, ph_color).map(Fill::Solid),
            "gradFill" => return gradient_fill(k, theme, ph_color),
            // A picture without a relationship id is passed over
            "blipFill" => {
                if let Some(rid) = attr(kid(Some(k), "blip"), "embed").filter(|r| !r.is_empty()) {
                    let crop = kid(Some(k), "srcRect").map(FillCrop::read);
                    return Some(Fill::Picture { rid: rid.to_owned(), crop });
                }
            }
            // Patterns are approximated by their foreground colour
            "pattFill" => return color_of(kid(Some(k), "fgClr"), theme, ph_color).map(Fill::Solid),
            _ => {}
        }
    }
    None
}

/// Outline properties, including arrowheads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineSpec {
    pub color: Option<String>,
    pub width: f64,
    pub dash: bool,
    pub none: bool,
    pub head: Option<String>,
    pub tail: Option<String>,
}

/// The `a:ln` of a `spPr`; `None` when it has none.
#[must_use]
pub fn line_of(sp_pr: Option<&XNode>, theme: &Theme, style_color: Option<&str>) -> Option<LineSpec> {
    // No `a:ln` means the style decides
    let ln = kid(sp_pr, "ln")?;
    if kid(Some(ln), "noFill").is_some() {
        return Some(LineSpec { none: true, ..LineSpec::default() });
    }
    let fill = kid(Some(ln), "solidFill");
    let end =
        |name: &str| attr(kid(Some(ln), name), "type").filter(|t| !t.is_empty() && *t != "none").map(str::to_owned);
    let dash = kid(Some(ln), "prstDash");
    Some(LineSpec {
        color: match fill {
            Some(fill) => color_of(Some(fill), theme, style_color),
            None => style_color.map(str::to_owned),
        },
        // Width is in EMU
        width: num_attr(Some(ln), "w").unwrap_or(12_700.0) / EMU_PER_PT,
        // Any preset but solid is drawn dashed
        dash: dash.is_some() && attr(dash, "val") != Some("solid"),
        none: false,
        head: end("headEnd"),
        tail: end("tailEnd"),
    })
}
