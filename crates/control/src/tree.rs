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

/// All nodes from top to bottom, and from left to right in one line. `egui` lists them in any order, and a test that asks for
/// the third thumbnail means the third that a reader sees.
fn in_reading_order(state: &State) -> Vec<&(accesskit::NodeId, accesskit::Node)> {
    let mut nodes: Vec<_> = state.nodes.iter().collect();
    // One without a place comes last
    let place = |node: &accesskit::Node| bounds(node).map_or((f32::MAX, f32::MAX), |rect| (rect.min.y, rect.min.x));
    // Stable, so elements in the same place keep the order of `egui`
    nodes.sort_by(|(_, a), (_, b)| {
        let (a, b) = (place(a), place(b));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    nodes
}

/// Letters of the whole text before one end of a selection. `egui` splits a line into runs, and each counts from 0.
fn letters_before(state: &State, field: &accesskit::Node, end: &accesskit::TextPosition) -> usize {
    let run = |id: &accesskit::NodeId| state.nodes.iter().find(|(node, _)| node == id).map(|(_, node)| node);
    // The runs of the lines before are whole
    let before = field.children().iter().take_while(|id| **id != end.node).filter_map(run);
    before.map(|run| run.character_lengths().len()).sum::<usize>() + end.character_index
}

/// All nodes in reading order.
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
            "description": node.description(),
            "number": node.numeric_value(),
            // Of a heading in a tree
            "level": node.level(),
            // How it is
            "disabled": node.is_disabled(), "selected": node.is_selected(), "expanded": node.is_expanded(),
            "busy": node.is_busy(),
            "toggled": node.toggled().map(|toggled| toggled == accesskit::Toggled::True),
            // How far it is scrolled, and how far it can go
            "sideways": node.scroll_x().zip(node.scroll_x_max()).map(|(at, last)| [at, last]),
            "scroll": node.scroll_y().zip(node.scroll_y_max()).map(|(at, last)| [at, last]),
            // The fixed and the moving end of the selected text
            "textSelection": node.text_selection().map(|at| [&at.anchor, &at.focus].map(|end| letters_before(state, node, end))),
            "focused": state.focus == Some(*id),
            "bounds": bounds(node).map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]),
            "children": children,
        })
    };
    Value::Array(in_reading_order(state).into_iter().map(one).collect())
}

/// The rectangle of the `nth` element with this test id.
pub(crate) fn find(state: &State, id: &str, nth: usize) -> Result<Rect, String> {
    let mut with_id = in_reading_order(state).into_iter().filter(|(_, node)| node.author_id() == Some(id));
    let (_, node) = with_id.nth(nth).ok_or_else(|| format!("no element {id}"))?;
    // An element without a place cannot be clicked
    bounds(node).ok_or_else(|| format!("{id} has no place"))
}
