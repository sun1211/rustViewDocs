//! Outline trees: headings, slide sections, sheet tabs (`$SRC` `features/outline/tree.ts`).

use vd_contracts::{OutlineItem, OutlineTarget};

/// A heading before nesting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatHeading {
    pub title: String,
    pub level: u32,
    pub target: OutlineTarget,
}

/// Builds the tree; a jump of several levels nests under the nearest shallower item.
#[must_use]
pub fn build_outline_tree(flat: &[FlatHeading]) -> Vec<OutlineItem> {
    let mut root = Vec::new();
    // Open parents, shallowest first; each is moved into its own parent when it closes
    let mut open: Vec<OutlineItem> = Vec::new();
    // Closing hands an item to the parent below it, or to the root
    let close = |open: &mut Vec<OutlineItem>, root: &mut Vec<OutlineItem>, level: u32| {
        while open.last().is_some_and(|item| item.level >= level) {
            if let Some(item) = open.pop() {
                open.last_mut().map_or(&mut *root, |parent| &mut parent.children).push(item);
            }
        }
    };
    for heading in flat {
        // An item at the same or a deeper level ends here: the new heading is its sibling
        close(&mut open, &mut root, heading.level);
        open.push(OutlineItem {
            title: heading.title.clone(),
            level: heading.level,
            target: heading.target,
            children: Vec::new(),
        });
    }
    close(&mut open, &mut root, 0);
    root
}

/// Every item, depth first.
#[must_use]
pub fn flatten_outline(items: &[OutlineItem]) -> Vec<&OutlineItem> {
    items.iter().flat_map(|item| std::iter::once(item).chain(flatten_outline(&item.children))).collect()
}
