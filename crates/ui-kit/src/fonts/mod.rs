//! The UI font (chrome only) in the order of ARCHITECTURE SD9.

/// Where the UI font comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiFontSource {
    InstalledInter,
    System,
    BundledInter,
}
