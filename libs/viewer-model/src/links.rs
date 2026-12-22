//! Turning link targets into in-app navigation (`$SRC` `links/navigation.ts`). URL classification is in
//! `vd-formats`.

use vd_contracts::{LinkTarget, ShowAction};
use vd_doc_rules::a1::parse_a1;

/// Where the view goes for an internal link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationTarget {
    Page { page: u32 },
    Slide { slide: u32 },
    ShowAction { action: ShowAction },
    Cell { sheet: String, row: u32, col: u32 },
}

/// The sheet and cell parts of an Excel location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetLocation {
    pub sheet: String,
    pub reference: String,
}

/// Resolves an internal target; bookmarks are looked up through `bookmark_page`. External URLs give `None`.
#[must_use]
pub fn resolve_navigation(
    target: &LinkTarget,
    bookmark_page: impl Fn(&str) -> Option<u32>,
) -> Option<NavigationTarget> {
    match target {
        LinkTarget::Page { page } => Some(NavigationTarget::Page { page: *page }),
        LinkTarget::Slide { slide } => Some(NavigationTarget::Slide { slide: *slide }),
        LinkTarget::Action { action } => Some(NavigationTarget::ShowAction { action: *action }),
        // An unknown bookmark is a dead link
        LinkTarget::Bookmark { name } => bookmark_page(name).map(|page| NavigationTarget::Page { page }),
        // The cell part must be a valid A1 address
        LinkTarget::Cell { sheet, reference } => {
            parse_a1(reference).map(|(row, col)| NavigationTarget::Cell { sheet: sheet.clone(), row, col })
        }
        LinkTarget::Url { .. } => None,
    }
}

/// Removes the quotes around a sheet name; a name with a line break keeps them, as the `$SRC` pattern does.
fn unquote(name: &str) -> &str {
    let inner = name.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\''));
    inner.filter(|text| !text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])).unwrap_or(name)
}

/// Splits "Sheet 2!B3" or "'My Sheet'!B3" into sheet and cell; `None` without a "!".
#[must_use]
pub fn parse_sheet_location(location: &str) -> Option<SheetLocation> {
    // The last "!" separates: sheet names may hold one
    let (sheet, cell) = location.rsplit_once('!')?;
    // Quoted sheet names double their apostrophes
    let sheet = unquote(sheet).replace("''", "'");
    Some(SheetLocation { sheet, reference: cell.replace('$', "") })
}
