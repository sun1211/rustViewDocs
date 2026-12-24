//! Temporary copies for the player of the system. They are document content, so they live in a folder of their own and as
//! short as possible: until the slide changes or the show ends. Whoever builds the app clears at the start and at the end.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use vd_contracts::EngineError;

use crate::{MediaPlayer, Result};

/// The types that are played, with the ending of their copy. The ending decides which program opens it, so it never comes
/// from the file: a document must not be able to start a program.
const TYPES: [(&str, &str); 11] = [
    // Video
    ("video/mp4", "mp4"),
    ("video/webm", "webm"),
    ("video/mpeg", "mpg"),
    ("video/x-msvideo", "avi"),
    ("video/x-ms-wmv", "wmv"),
    // Audio
    ("audio/mpeg", "mp3"),
    ("audio/mp4", "m4a"),
    ("audio/wav", "wav"),
    ("audio/x-ms-wma", "wma"),
    ("audio/aac", "aac"),
    ("audio/ogg", "ogg"),
];

/// Opens a file in the program of its type.
pub type Launch = fn(&Path) -> Result<()>;

pub struct TempMediaPlayer {
    folder: PathBuf,
    launch: Launch,
    /// Numbers the copies; one that is still held keeps its name. Also keeps two calls apart.
    count: Mutex<u32>,
}

/// The kind only: a path would name the user (I15).
fn failed(error: &std::io::Error) -> EngineError {
    EngineError::Engine { message: format!("media: {:?}", error.kind()) }
}

impl TempMediaPlayer {
    /// `folder` belongs to this player alone: everything in it is deleted.
    #[must_use]
    pub fn new(folder: PathBuf, launch: Launch) -> Self {
        Self { folder, launch, count: Mutex::new(0) }
    }

    fn delete(&self) -> Result<()> {
        let entries = match fs::read_dir(&self.folder) {
            // Nothing was played
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            entries => entries.map_err(|error| failed(&error))?,
        };
        // One that a player still holds does not keep the others
        let mut held = None;
        for entry in entries.flatten() {
            held = fs::remove_file(entry.path()).err().or(held);
        }
        match held {
            Some(error) => Err(failed(&error)),
            None => fs::remove_dir(&self.folder).map_err(|error| failed(&error)),
        }
    }

    fn write(&self, ending: &str, count: u32, bytes: &[u8]) -> std::io::Result<PathBuf> {
        fs::create_dir_all(&self.folder)?;
        let path = self.folder.join(format!("slide-media-{}-{count}.{ending}", std::process::id()));
        // Never over a file that is there already
        fs::File::create_new(&path)?.write_all(bytes)?;
        Ok(path)
    }
}

impl MediaPlayer for TempMediaPlayer {
    fn play(&self, mime: &str, bytes: &[u8]) -> Result<()> {
        // "video/mp4; codecs=…" is an mp4 too
        let name = mime.split(';').next().unwrap_or_default().trim();
        let known = TYPES.iter().find(|(known, _)| name.eq_ignore_ascii_case(known));
        let (_, ending) = known.ok_or_else(|| EngineError::Validation { field: "mime".into() })?;
        let mut count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        // Counted also when it fails, so no name comes twice
        *count += 1;
        let path = self.write(ending, *count, bytes).map_err(|error| failed(&error))?;
        (self.launch)(&path)
    }

    fn clear(&self) -> Result<()> {
        // Not while a copy is being written
        let _count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        self.delete()
    }
}
