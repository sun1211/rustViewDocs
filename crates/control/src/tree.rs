//! The accessibility tree as JSON. Its `id` is the `data-testid` of v1.0, its rectangles are in points.

use eframe::egui::{Rect, accesskit, pos2};
use serde_json::{Value, json};

use crate::plugin::State;

/// Where a node is, in points. The tree counts in points too: its root carries the scale of the screen.
fn bounds(node: &accesskit::Node) -> Option<Rect> {
    let rect = node.bounds()?;
    let at = |x: f64, y: f64| pos2(x as f32, y as f32);
    Some(Rect::from_min_max(at(rect.x0, rect.y0), at(rect.x1, rect.y1)))
}

/// All nodes, parents before children as `egui` lists them.
pub(crate) fn nodes(state: &State) -> Value {
    let one = |(id, node): &(accesskit::NodeId, accesskit::Node)| {
        // Only the numbers; the reader puts the tree together
        let children: Vec<u64> = node.children().iter().map(|child| child.0).collect();
        json!({
            "node": id.0,
            "id": node.author_id(),
            "role": format!("{:?}", node.role()),
            // What it says
            "label": node.label(), "value": node.value(), "placeholder": node.placeholder(),
            "number": node.numeric_value(),
            // How it is
            "disabled": node.is_disabled(), "selected": node.is_selected(), "expanded": node.is_expanded(),
            "toggled": node.toggled().map(|toggled| toggled == accesskit::Toggled::True),
            "focused": state.focus == Some(*id),
            "bounds": bounds(node).map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]),
            "children": children,
        })
    };
    Value::Array(state.nodes.iter().map(one).collect())
}

/// The rectangle of the `nth` element with this test id.
pub(crate) fn find(state: &State, id: &str, nth: usize) -> Result<Rect, String> {
    let mut with_id = state.nodes.iter().filter(|(_, node)| node.author_id() == Some(id));
    let (_, node) = with_id.nth(nth).ok_or_else(|| format!("no element {id}"))?;
    // An element without a place cannot be clicked
    bounds(node).ok_or_else(|| format!("{id} has no place"))
}
