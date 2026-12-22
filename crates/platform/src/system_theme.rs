//! Dark or light (`$SRC` `nativeTheme`), read once at first launch.

use vd_contracts::AppTheme;

use crate::Result;

pub trait SystemTheme: Send + Sync {
    fn theme(&self) -> Result<AppTheme>;
}
