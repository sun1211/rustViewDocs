//! What the tool prints: the JSON of `$SRC`, key for key and space for space, so two runs can be compared as text.

use std::collections::BTreeMap;
use std::io::{Result as Written, Write};

use serde::Serialize;
use serde_json::ser::{Formatter, PrettyFormatter};
use vd_contracts::{DocumentInfo, EngineError, ErrorParam, FindHit, Warning};
use vd_engine_base::js::number_to_string;

use crate::document::Document;

/// Pages, slides or the names of the sheets.
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Counts<'a> {
    Pages(u32),
    Slides(u32),
    Sheets(Vec<&'a str>),
}

/// The order of the fields is the order of the output.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Info<'a> {
    #[serde(flatten)]
    info: &'a DocumentInfo,
    #[serde(flatten)]
    counts: Counts<'a>,
    warnings: Vec<Warning>,
    missing_fonts: Vec<String>,
}

#[derive(Serialize)]
struct Failure {
    key: String,
    params: BTreeMap<&'static str, serde_json::Value>,
}

/// Lines and indents as `serde_json` makes them, numbers as `JSON.stringify` writes them (84, not 84.0).
struct Numbers<'a>(PrettyFormatter<'a>);

impl Formatter for Numbers<'_> {
    fn write_f64<W: ?Sized + Write>(&mut self, out: &mut W, value: f64) -> Written<()> {
        out.write_all(number_to_string(value).as_bytes())
    }

    fn begin_array<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.begin_array(out)
    }

    fn end_array<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.end_array(out)
    }

    fn begin_array_value<W: ?Sized + Write>(&mut self, out: &mut W, first: bool) -> Written<()> {
        self.0.begin_array_value(out, first)
    }

    fn end_array_value<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.end_array_value(out)
    }

    fn begin_object<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.begin_object(out)
    }

    fn end_object<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.end_object(out)
    }

    fn begin_object_key<W: ?Sized + Write>(&mut self, out: &mut W, first: bool) -> Written<()> {
        self.0.begin_object_key(out, first)
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.begin_object_value(out)
    }

    fn end_object_value<W: ?Sized + Write>(&mut self, out: &mut W) -> Written<()> {
        self.0.end_object_value(out)
    }
}

/// JSON with `indent` spaces for each level.
fn json(value: &impl Serialize, indent: &str) -> Result<String, EngineError> {
    let mut out = Vec::new();
    let formatter = Numbers(PrettyFormatter::with_indent(indent.as_bytes()));
    // Only a bug could make this fail: nothing here has keys that are no text
    let failed = |message: String| EngineError::Engine { message };
    value
        .serialize(&mut serde_json::Serializer::with_formatter(&mut out, formatter))
        .map_err(|error| failed(error.to_string()))?;
    // Two steps, so nothing is printed when one of them fails
    String::from_utf8(out).map_err(|error| failed(error.to_string()))
}

/// Kind, format, title, counts, warnings and missing fonts.
pub fn info(document: &Document) -> Result<String, EngineError> {
    // What is counted depends on the kind
    let counts = match document {
        Document::Paged(handle) => Counts::Pages(handle.page_count()),
        Document::Slides(handle) => Counts::Slides(handle.slide_count()),
        Document::Sheet(handle) => Counts::Sheets(handle.sheets().iter().map(|sheet| sheet.name.as_str()).collect()),
    };
    // Read last: laying out the pages may have added to them
    let base = document.base();
    json(&Info { info: base.info(), counts, warnings: base.warnings(), missing_fonts: base.missing_fonts() }, "  ")
}

pub fn hits(found: &[FindHit]) -> Result<String, EngineError> {
    json(&found, " ")
}

/// The key of the message the app would show, with its parameters.
pub fn error(error: &EngineError) -> String {
    let told = error.describe();
    let value = |param| match param {
        ErrorParam::Text(text) => text.into(),
        ErrorParam::Number(number) => number.into(),
    };
    // "limit" comes before "max" in `$SRC` as well
    let params = told.params.into_iter().map(|(name, param)| (name, value(param))).collect();
    // On one line, as `$SRC` prints it
    serde_json::to_string(&Failure { key: told.key, params }).unwrap_or_default()
}
