//! Small readers over decoded Figma values: guids, matrices, sizes, colours and the "view" of a node through its
//! override rows. Everything is total: a missing or wrong-typed field takes its default.
// Ported: $SRC packages/engine-ts/src/design/figma/values.ts
// Engine: $FIGCRAFT format (fig/map: guid, matrix, size, View, num)

use std::sync::Arc;

use vd_engine_base::js;
use vd_engine_pdf::geometry::Matrix;

use super::kiwi::{Obj, Value};
use crate::model::DColor;

/// True for what JavaScript calls an object that is not an array.
pub(crate) fn is_rec(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Obj(_) | Value::Bytes(_)))
}

/// A finite number, else the default.
pub(crate) fn num(v: Option<&Value>, d: f64) -> f64 {
    // NaN and the infinities are not numbers here
    match v {
        Some(Value::Num(n)) if n.is_finite() => *n,
        _ => d,
    }
}

/// A finite number.
fn finite(v: Option<&Value>) -> Option<f64> {
    // As `num`, without a default
    match v {
        Some(Value::Num(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

/// A string, else the default.
pub(crate) fn str_of<'a>(v: Option<&'a Value>, d: &'a str) -> &'a str {
    // Only a string
    match v {
        Some(Value::Str(s)) => s,
        _ => d,
    }
}

/// The lower-case form of a word of the file, of its first 64 characters.
// Why: every word that is compared is short, and a long one would be copied for every node that carries it
pub(crate) fn short_lower(s: &str) -> String {
    s.chars().take(64).collect::<String>().to_lowercase()
}

/// A boolean, else the default.
pub(crate) fn flag(v: Option<&Value>, d: bool) -> bool {
    // Only a boolean
    match v {
        Some(Value::Bool(b)) => *b,
        _ => d,
    }
}

/// An array, else empty; a byte array is not one.
pub(crate) fn list(v: Option<&Value>) -> &[Value] {
    // Only an array of values
    match v {
        Some(Value::List(items)) => items,
        _ => &[],
    }
}

/// The key of a guid `{sessionID, localID}` (`"session:local"`); `None` when it is not one.
pub(crate) fn guid_key(v: Option<&Value>) -> Option<Arc<str>> {
    let v = v?;
    let (s, l) = (finite(v.get("sessionID"))?, finite(v.get("localID"))?);
    Some(format!("{}:{}", js::number_to_string(s), js::number_to_string(l)).into())
}

/// A transform `{m00, m01, m02, m10, m11, m12}` as the engine's matrix; `None` unless every term is finite.
pub(crate) fn matrix_of(v: Option<&Value>) -> Option<Matrix> {
    let v = v?;
    let term = |name| finite(v.get(name));
    Some([term("m00")?, term("m10")?, term("m01")?, term("m11")?, term("m02")?, term("m12")?])
}

/// A size `{x, y}`; `None` unless both are finite.
pub(crate) fn size_of(v: Option<&Value>) -> Option<(f64, f64)> {
    let v = v?;
    Some((finite(v.get("x"))?, finite(v.get("y"))?))
}

/// A colour `{r, g, b, a}` (components 0..1; a missing alpha is opaque).
pub(crate) fn color_of(v: Option<&Value>) -> DColor {
    let part = |name, d| num(v.and_then(|c| c.get(name)), d).clamp(0.0, 1.0);
    DColor { r: part("r", 0.0), g: part("g", 0.0), b: part("b", 0.0), a: part("a", 1.0) }
}

/// A node seen through its override rows: for each field the last layer that has it wins.
pub(crate) struct View(pub Vec<Arc<Obj>>);

impl View {
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        // Last layer first
        self.0.iter().rev().find_map(|layer| layer.get(name))
    }

    pub(crate) fn num(&self, name: &str, d: f64) -> f64 {
        num(self.get(name), d)
    }

    pub(crate) fn str<'a>(&'a self, name: &str, d: &'a str) -> &'a str {
        str_of(self.get(name), d)
    }

    pub(crate) fn flag(&self, name: &str, d: bool) -> bool {
        flag(self.get(name), d)
    }

    /// The field when it is a record.
    pub(crate) fn rec(&self, name: &str) -> Option<&Value> {
        self.get(name).filter(|v| is_rec(Some(v)))
    }

    /// The index of the topmost layer that has the field.
    pub(crate) fn top(&self, name: &str) -> Option<usize> {
        self.0.iter().rposition(|layer| layer.get(name).is_some())
    }
}
