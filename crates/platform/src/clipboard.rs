//! Writing text to the clipboard (`$SRC` Electron `clipboard`).

use crate::Result;

pub trait Clipboard: Send + Sync {
    fn write_text(&self, text: &str) -> Result<()>;
}
