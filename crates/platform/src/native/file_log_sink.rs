//! The rotating log file of ARCHITECTURE §7.4: `viewdocs.log` and two older files in the data folder.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use crate::{LogLevel, LogSink};

use super::TracingLogSink;

/// The largest size of one log file.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// The newest file first; the last one is lost at a rotation.
const FILE_NAMES: [&str; 3] = ["viewdocs.log", "viewdocs.log.1", "viewdocs.log.2"];

/// Writes each line to the file and hands it to `tracing` as well.
/// A line that cannot be written is dropped: a full or read-only disk must not disturb the viewer.
pub struct FileLogSink {
    dir: PathBuf,
    tracing: TracingLogSink,
    /// The open file and its size; `None` until the first line, so start-up touches no file.
    current: Mutex<Option<(File, u64)>>,
}

impl FileLogSink {
    /// A sink into `dir`, which is created with the first line.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, tracing: TracingLogSink::default(), current: Mutex::new(None) }
    }

    /// The current file, opened at its end.
    fn open(&self) -> std::io::Result<(File, u64)> {
        std::fs::create_dir_all(&self.dir)?;
        // Appending keeps the lines of earlier runs
        let file = OpenOptions::new().create(true).append(true).open(self.dir.join(FILE_NAMES[0]))?;
        let size = file.metadata()?.len();
        Ok((file, size))
    }

    /// Moves every file one name further. No file may be open: Windows does not rename an open one.
    fn rotate(&self) -> std::io::Result<()> {
        // From the oldest on, so that each target is free or may be replaced
        for pair in FILE_NAMES.windows(2).rev() {
            let (Some(from), Some(to)) = (pair.first(), pair.last()) else { continue };
            match std::fs::rename(self.dir.join(from), self.dir.join(to)) {
                // Fewer than three files exist at first
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }

    fn append(&self, line: &str) -> std::io::Result<()> {
        // A line longer than a file is cut, or the size limit would not hold
        let room = usize::try_from(MAX_FILE_BYTES).unwrap_or(usize::MAX).saturating_sub(1);
        let mut text = line.get(..line.floor_char_boundary(room)).unwrap_or_default().to_owned();
        text.push('\n');
        let added = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken out, so that any failure below makes the next line open the file again
        let (mut file, mut size) = match current.take() {
            Some(open) => open,
            None => self.open()?,
        };
        if size.saturating_add(added) > MAX_FILE_BYTES {
            drop(file);
            self.rotate()?;
            (file, size) = self.open()?;
        }
        // One write per line, so lines never mix
        file.write_all(text.as_bytes())?;
        *current = Some((file, size.saturating_add(added)));
        Ok(())
    }
}

impl LogSink for FileLogSink {
    fn write(&self, level: LogLevel, line: &str) {
        // The same levels as on the console
        if self.tracing.keeps(level) {
            self.append(line).ok();
        }
        self.tracing.write(level, line);
    }
}
