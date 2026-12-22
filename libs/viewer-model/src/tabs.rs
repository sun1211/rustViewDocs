//! Tab order rules (`$SRC` `tabs/tabs.ts`): which tab takes over after a close and where Ctrl+Tab goes.

/// The tab to show after `closed` is closed from `ids` (in tab order); `None` when no tab is left.
#[must_use]
pub fn pick_active_after_close<'a>(ids: &[&'a str], closed: &str) -> Option<&'a str> {
    let index = ids.iter().position(|id| *id == closed);
    let rest: Vec<&str> = ids.iter().copied().filter(|id| *id != closed).collect();
    // An unknown id changes nothing, so the first tab is as good as any
    let Some(index) = index else { return rest.first().copied() };
    // The right neighbour moves into the slot; the last tab falls back to its left one
    rest.get(index.min(rest.len().saturating_sub(1))).copied()
}

/// The tab `delta` steps from `active`, wrapping at both ends; `None` with fewer than two tabs.
#[must_use]
pub fn step_tab<'a>(ids: &[&'a str], active: Option<&str>, delta: i64) -> Option<&'a str> {
    if ids.len() < 2 {
        return None;
    }
    // Without an active tab, forward starts at the first and backward at the last
    let Some(index) = active.and_then(|a| ids.iter().position(|id| *id == a)) else {
        return if delta >= 0 { ids.first().copied() } else { ids.last().copied() };
    };
    // Euclidean remainder wraps a negative step
    let count = i64::try_from(ids.len()).ok()?;
    let target = i64::try_from(index).ok()?.saturating_add(delta.rem_euclid(count)).rem_euclid(count);
    ids.get(usize::try_from(target).ok()?).copied()
}
