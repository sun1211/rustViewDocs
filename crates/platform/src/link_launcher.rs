//! Opening an external link (`$SRC` `shell.openExternal`).

use crate::Result;

pub trait LinkLauncher: Send + Sync {
    /// Opens `url` in the default browser. The caller passes only a URL that passed core's link policy
    /// (`vd_formats::classify_link`); this layer may not depend on `vd-formats`, so the type cannot say so.
    fn open(&self, url: &str) -> Result<()>;
}
