//! Tab order rules (`$SRC` `tabs/tabs.ts`): which tab takes over after a close and where Ctrl+Tab goes.

/// The tab to show after `closed` is closed from `ids` (in tab order); `None` when no tab is left.
#[must_use]
pub fn pick_active_after_close<'a>(ids: &[&'a str], closed: &str) -> Option<&'a str> {
    todo!()
}

/// The tab `delta` steps from `active`, wrapping at both ends; `None` with fewer than two tabs.
#[must_use]
pub fn step_tab<'a>(ids: &[&'a str], active: Option<&str>, delta: i64) -> Option<&'a str> {
    todo!()
}
