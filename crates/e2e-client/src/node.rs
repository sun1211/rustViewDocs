//! An element of the window, as a screen reader sees it.

use serde_json::Value;

/// One element. `id` is the `data-testid` of v1.0.
#[derive(Clone, Debug)]
pub struct Node(pub(crate) Value);

impl Node {
    #[must_use]
    pub fn id(&self) -> Option<&str> {
        self.0["id"].as_str()
    }

    #[must_use]
    pub fn role(&self) -> &str {
        self.0["role"].as_str().unwrap_or_default()
    }

    #[must_use]
    pub fn label(&self) -> &str {
        self.0["label"].as_str().unwrap_or_default()
    }

    #[must_use]
    pub fn value(&self) -> &str {
        self.0["value"].as_str().unwrap_or_default()
    }

    /// What an empty field says.
    #[must_use]
    pub fn placeholder(&self) -> &str {
        self.0["placeholder"].as_str().unwrap_or_default()
    }

    /// What a screen reader adds to the name.
    #[must_use]
    pub fn description(&self) -> &str {
        self.0["description"].as_str().unwrap_or_default()
    }

    /// How far it is scrolled down, and how far it can be, in points.
    pub fn scroll(&self) -> Option<(f64, f64)> {
        Some((self.0["scroll"][0].as_f64()?, self.0["scroll"][1].as_f64()?))
    }

    /// The fixed and the moving end of the selected text, in letters from its start. Both are equal at a caret.
    pub fn text_selection(&self) -> Option<(u64, u64)> {
        Some((self.0["textSelection"][0].as_u64()?, self.0["textSelection"][1].as_u64()?))
    }

    /// A state: `disabled`, `selected`, `expanded`, `toggled` or `focused`.
    #[must_use]
    pub fn is(&self, state: &str) -> bool {
        self.0[state].as_bool() == Some(true)
    }

    /// How deep a heading stands in its tree, from 1.
    pub fn level(&self) -> Option<u64> {
        self.0["level"].as_u64()
    }

    /// How far it can be moved sideways, in points.
    pub fn sideways(&self) -> Option<f64> {
        self.0["sideways"][1].as_f64()
    }

    /// Left, top, width and height in points.
    #[must_use]
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let at = |index: usize| self.0["bounds"][index].as_f64();
        let (left, top) = (at(0)?, at(1)?);
        Some([left, top, at(2)? - left, at(3)? - top])
    }

    pub(crate) fn number(&self) -> Option<u64> {
        self.0["node"].as_u64()
    }
}

/// The whole window at one moment.
#[derive(Clone, Debug)]
pub struct Tree(pub(crate) Vec<Node>);

impl Tree {
    pub(crate) fn read(inspected: &Value) -> Self {
        Self(inspected["nodes"].as_array().into_iter().flatten().cloned().map(Node).collect())
    }

    pub(crate) fn by_id<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Node> {
        self.0.iter().filter(move |node| node.id() == Some(id))
    }

    /// What an element says, with everything that lies inside it, in reading order: the `textContent` of v1.0.
    pub(crate) fn text_of(&self, node: &Node) -> String {
        // A drawn group does not list its parts, so they are found by their place
        let inside = self.0.iter().filter(|part| part.number() != node.number() && is_inside(part, node));
        let mut text = vec![node.label(), node.value()];
        let own = text.join(" ");
        // A button repeats what is drawn in it
        text.extend(inside.flat_map(|part| [part.label(), part.value()]).filter(|said| !own.contains(said)));
        text.retain(|said| !said.is_empty());
        text.join(" ")
    }
}

/// Whether an element lies within another one; both have rounded edges, so half a point does not count.
fn is_inside(part: &Node, whole: &Node) -> bool {
    let (Some(part), Some(whole)) = (part.bounds(), whole.bounds()) else { return false };
    // Side 0 is across, side 1 is down
    let is_in = |side: usize| {
        let (start, end) = (part[side], part[side] + part[side + 2]);
        start > whole[side] - 0.5 && end < whole[side] + whole[side + 2] + 0.5
    };
    is_in(0) && is_in(1)
}
