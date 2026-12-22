//! Toolkit-free drawing primitives (`$SRC` `domain/draw.ts`): charts arrive as these and every painter draws them
//! the same way. Colours are "#rrggbb" or "#rrggbbaa".

use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawFont {
    pub family: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// Flip then rotation of one primitive about a centre (degrees, clockwise).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DrawXform {
    pub rot: f64,
    pub cx: f64,
    pub cy: f64,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// Fractions of the source removed from each edge; negative values add empty margin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawCrop {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAnchor {
    #[default]
    Start,
    Middle,
    End,
}

/// One drawing primitive; units are those of the owning drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DrawItem {
    #[serde(rename_all = "camelCase")]
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<String>,
        stroke: Option<String>,
        stroke_width: Option<f64>,
        radius: Option<f64>,
        #[serde(default)]
        dash: bool,
        xf: Option<DrawXform>,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        color: String,
        width: f64,
        #[serde(default)]
        dash: bool,
    },
    #[serde(rename_all = "camelCase")]
    Path {
        d: String,
        fill: Option<String>,
        stroke: Option<String>,
        stroke_width: Option<f64>,
        #[serde(default)]
        dash: bool,
        xf: Option<DrawXform>,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        font: DrawFont,
        color: String,
        width: f64,
        #[serde(default)]
        anchor: TextAnchor,
    },
    Image {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        mime: String,
        bytes: Arc<[u8]>,
        crop: Option<DrawCrop>,
        xf: Option<DrawXform>,
    },
}

/// A drawing with its own size (a chart at its anchor size).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub width: f64,
    pub height: f64,
    pub items: Vec<DrawItem>,
}
