//! Audio and video of a slide in the player of the system (README D9): the app has no player of its own.

use crate::Result;

pub trait MediaPlayer: Send + Sync {
    /// Opens a temporary copy in the player. A type that is no audio or video is refused.
    fn play(&self, mime: &str, bytes: &[u8]) -> Result<()>;

    /// Deletes the copies. One that a player still holds stays until the next call.
    fn clear(&self) -> Result<()>;
}
