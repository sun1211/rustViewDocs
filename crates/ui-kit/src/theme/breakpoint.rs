use super::{BP_DESKTOP, BP_TABLET};

/// The layout class of the window (`$SRC` `breakpointFor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    Desktop,
    /// The sidebar is a drawer.
    Tablet,
    Phone,
}

impl Breakpoint {
    /// Of a window that is `width` wide, in CSS pixels.
    #[must_use]
    pub fn of(width: f32) -> Self {
        // Each class starts at its own width
        if width >= BP_DESKTOP {
            Self::Desktop
        } else if width >= BP_TABLET {
            Self::Tablet
        } else {
            // Down to the smallest window the app allows
            Self::Phone
        }
    }
}
