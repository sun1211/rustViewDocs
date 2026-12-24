//! The links of a page as the page draws them, and what a click on one asks for.
// Ported: $SRC packages/ui-dom/src/viewers/page-frame.tsx (`renderLinks`, `describeLink`)

use vd_contracts::{DocId, LinkRegion, LinkTarget};
use vd_kernel::CommandRequest;
use vd_ui_kit::paged_list::PageLink;

use crate::{Activate, ActivateParams};

/// A URL is read out as it is written, a place in the document by its kind.
fn name_of(target: &LinkTarget) -> &str {
    match target {
        LinkTarget::Url { url } => url,
        // The words of `$SRC`, which its end-to-end scripts look for
        LinkTarget::Page { .. } => "page",
        LinkTarget::Slide { .. } => "slide",
        LinkTarget::Bookmark { .. } => "bookmark",
        // Of slides and sheets
        LinkTarget::Action { .. } => "action",
        LinkTarget::Cell { .. } => "cell",
    }
}

/// The areas to click, in the order of the links.
#[must_use]
pub fn page_links(links: &[LinkRegion]) -> Vec<PageLink> {
    links.iter().map(|link| PageLink { rect: link.rect, name: name_of(&link.target).to_owned() }).collect()
}

/// What a click on the link of this number asks for. Whether it is followed is for the policy to say.
#[must_use]
pub fn follow(doc: DocId, links: &[LinkRegion], index: usize) -> Option<CommandRequest> {
    let target = links.get(index)?.target.clone();
    Some(CommandRequest::of::<Activate>(ActivateParams { doc, target }))
}
