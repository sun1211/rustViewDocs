//! Plain text to the Word model (`$SRC` `formats/text.ts`): one paragraph per line.

use std::sync::Arc;

use super::decode_text::decode_text;
use crate::word::model::{Inline, ParaProps, RunStyle, WordModel, para};

/// Reads a `.txt` file.
#[must_use]
pub fn read_text(bytes: &[u8]) -> WordModel {
    let style = Arc::new(RunStyle::default());
    // Line ends are normalised, then each line becomes a paragraph; tabs stay tab stops
    let text = decode_text(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let line = |l: &str| {
        let mut inlines = Vec::new();
        for (i, part) in l.split('\t').enumerate() {
            if i > 0 {
                inlines.push(Inline::Tab { style: style.clone() });
            }
            inlines.push(Inline::Text { text: part.to_owned(), style: style.clone(), link: None });
        }
        para(inlines, ParaProps { after: 0.0, ..ParaProps::default() })
    };
    // Each line is one paragraph, an empty line an empty one
    let blocks = text.split('\n').map(line).collect();
    WordModel { blocks, fonts: vec!["Calibri".to_owned()], source_format: "txt".to_owned(), ..WordModel::default() }
}
