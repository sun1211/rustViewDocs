//! What the page is told about its links, and what a click on one asks for.
#![allow(clippy::unwrap_used)]

use vd_contracts::{DocId, LinkRegion, LinkTarget, RectPt};
use vd_feature_links::ui::{follow, page_links};

fn links() -> Vec<LinkRegion> {
    let rect = RectPt { x: 1.0, y: 2.0, w: 3.0, h: 4.0 };
    // A script is a link like any other here: the policy judges it, not the page
    let targets = [LinkTarget::Url { url: "javascript:alert(1)".into() }, LinkTarget::Page { page: 7 }];
    targets.map(|target| LinkRegion { rect, target }).to_vec()
}

#[test]
fn a_link_is_named_after_its_address_or_its_kind() {
    let named = page_links(&links());
    // A place in the document has no address to read out
    assert_eq!(named.iter().map(|link| link.name.as_str()).collect::<Vec<_>>(), ["javascript:alert(1)", "page"]);
    assert_eq!(named[0].rect, links()[0].rect);
}

#[test]
fn a_click_is_a_question_for_the_policy_and_a_link_that_is_gone_is_none() {
    let request = follow(DocId(3), &links(), 1).unwrap();
    assert_eq!(request.id(), "links.activate");
    // The page was read again meanwhile, with fewer links
    assert!(follow(DocId(3), &links(), 2).is_none());
}
