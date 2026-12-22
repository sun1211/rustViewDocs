//! Searches over a shape tree (`$SRC` `slides/deck.ts`): the drawing needs them before the Slides reader exists.

use vd_engine_base::package::xml::{XNode, attr, path};

/// The first descendant (or the node itself) that passes `test`, depth first.
pub fn find_desc(node: Option<&XNode>, test: impl Fn(&XNode) -> bool) -> Option<&XNode> {
    // An explicit stack: deep XML cannot overflow the call stack
    let mut stack: Vec<&XNode> = vec![node?];
    while let Some(current) = stack.pop() {
        if test(current) {
            return Some(current);
        }
        let from = stack.len();
        stack.extend(current.elements());
        // Reversed so that document order is kept
        stack.get_mut(from..).unwrap_or_default().reverse();
    }
    None
}

/// Every matching descendant in document order, at most `max`.
pub fn all_desc(node: Option<&XNode>, test: impl Fn(&XNode) -> bool, max: usize) -> Vec<&XNode> {
    // The same walk, collecting
    let mut out = Vec::new();
    let mut stack: Vec<&XNode> = node.into_iter().collect();
    while let Some(current) = stack.pop() {
        // The bound stops a hostile tree from filling memory
        if out.len() >= max {
            break;
        }
        if test(current) {
            out.push(current);
        }
        let from = stack.len();
        stack.extend(current.elements());
        stack.get_mut(from..).unwrap_or_default().reverse();
    }
    out
}

/// A placeholder's type and index.
#[derive(Clone, Copy, Debug, Default)]
pub struct Placeholder<'a> {
    pub kind: Option<&'a str>,
    pub idx: Option<&'a str>,
}

/// The placeholder a shape, picture or frame stands for.
#[must_use]
pub fn ph_of(shape: &XNode) -> Option<Placeholder<'_>> {
    let ph = ["nvSpPr", "nvPicPr", "nvGraphicFramePr"].iter().find_map(|nv| path(Some(shape), &[nv, "nvPr", "ph"]))?;
    Some(Placeholder { kind: attr(Some(ph), "type"), idx: attr(Some(ph), "idx") })
}
