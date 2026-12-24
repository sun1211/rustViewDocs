//! L3: the slide show, and what else slides have: notes, hidden slides, audio and video.
//!
//! The engine keeps the place in the show and draws its frames; this feature sends it the clicks one after the other,
//! moves on by the timings of the file, and asks for frames as long as something moves. The UI shows `Show` over the
//! whole window and says how large the stage is.
// Ported: $SRC packages/core/src/services/slide-show-service.ts, packages/ui-dom/src/viewers/slideshow-screen.tsx (frames)

mod frames;
mod moves;
mod slides;
#[cfg(feature = "ui")]
pub mod ui;

use vd_contracts::Origin;
use vd_kernel::{CommandMeta, Feature, InstallError, Installer, Origins};

pub use frames::{FRAME_PAUSE, MAX_FRAME_SIDE, Stage, StageParams};
pub use moves::{GoTo, GoToParams, Next, Previous, Running, Show, Start, StartParams, Stop};
pub use slides::{Media, MediaParams, Play, PlayParams, Presenter, SlideMedia, Slides, presenter};

/// For commands that only this feature's own jobs, timers and handlers may run.
fn internal(origins: &'static [Origin]) -> CommandMeta {
    CommandMeta { origins: Origins::Only(origins), ..CommandMeta::default() }
}

pub struct SlideShowFeature;

impl Feature for SlideShowFeature {
    fn id(&self) -> &'static str {
        "slide-show"
    }

    fn install(&self, installer: &mut Installer) -> Result<(), InstallError> {
        // The show itself, its pictures, and the slides outside a show
        moves::install(installer)?;
        frames::install(installer)?;
        slides::install(installer)
    }
}
