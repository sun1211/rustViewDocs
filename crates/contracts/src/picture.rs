//! Which pictures of pages are wanted, and a bitmap on its way to the screen: one owner at a time, no copy left behind
//! (RS1).

use std::any::Any;
use std::fmt;
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::{Bitmap, RectPt};

/// Who wants pictures. Each has a list of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureList {
    Pages,
    /// Thumbnails of the sidebar: background work.
    Sidebar,
    /// Thumbnails of all slides: background work.
    Grid,
}

/// One picture of a page or slide.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureItem {
    pub index: u32,
    /// Device pixels per point. The picture has exactly this scale, so it can be shown pixel by pixel.
    pub scale: f64,
    /// Only this part of the page, in points (a tile).
    #[serde(default)]
    pub area: Option<RectPt>,
    /// Click steps applied to a slide; `None` = all of them.
    #[serde(default)]
    pub step: Option<u32>,
    /// On screen, not only near it: drawn first, and kept when memory is given back.
    #[serde(default)]
    pub is_visible: bool,
}

enum Stage {
    /// Pixels that nobody has shown yet.
    Drawn(Bitmap),
    /// The texture that was made of them. It is freed with the picture.
    Shown(Arc<dyn Any + Send + Sync>),
    /// The pixels could not be made a texture.
    Refused,
}

/// Pixels of the engine until the UI has made a texture of them, then that texture. Whoever drops a picture frees it,
/// so a cache with a budget of pictures is a budget of textures.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    stage: Mutex<Stage>,
}

impl Picture {
    #[must_use]
    pub fn new(bitmap: Bitmap) -> Self {
        Self { width: bitmap.width, height: bitmap.height, stage: Mutex::new(Stage::Drawn(bitmap)) }
    }

    /// Memory it takes, as pixels and as a texture.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        u64::from(self.width).saturating_mul(u64::from(self.height)).saturating_mul(4)
    }

    /// The texture. `upload` makes it on the first call and gets the pixels for good; it is not called again, also not
    /// when it gave nothing.
    pub fn show<T: Send + Sync + 'static>(&self, upload: impl FnOnce(Bitmap) -> Option<T>) -> Option<Arc<T>> {
        let mut stage = self.stage.lock().unwrap_or_else(PoisonError::into_inner);
        // The pixels leave the picture before the upload, so they are gone right after it
        *stage = match mem::replace(&mut *stage, Stage::Refused) {
            Stage::Drawn(bitmap) => upload(bitmap).map_or(Stage::Refused, |texture| Stage::Shown(Arc::new(texture))),
            other => other,
        };
        // Another type than the first call made is a mistake of the caller, and gives nothing
        if let Stage::Shown(texture) = &*stage { texture.clone().downcast().ok() } else { None }
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Pixels are document content
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}
