//! Dark or light (`$SRC` `nativeTheme`), read once at first launch, and whether the user wants no animations.

use vd_contracts::AppTheme;

use crate::Result;

pub trait SystemTheme: Send + Sync {
    fn theme(&self) -> Result<AppTheme>;

    /// Whether the user has switched animations off (CSS `prefers-reduced-motion`). Cheap: it is asked in every frame.
    fn is_motion_reduced(&self) -> Result<bool>;
}
