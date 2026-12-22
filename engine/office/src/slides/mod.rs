//! The Slides reader and renderer (`$SRC` `slides/*`): deck model, slide scenes, animations, transitions and the
//! show controller. Shape drawing is shared with Word and Sheet (`crate::drawing`).

pub mod anim;
pub mod deck;
pub mod handle;
pub mod morph;
pub mod motion;
pub mod render;
pub mod transition;
mod transition3d;
