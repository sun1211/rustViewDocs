//! Small, hostile-input-safe XML parser for OOXML parts (`$SRC` `package/xml.ts`).
//! - Iterative, so depth cannot overflow the stack; depth and node counts are capped.
//! - DOCTYPE is skipped and custom entities are never expanded.
//! - Names are reduced to their local part. If two attributes share a local name the first wins; the qualified name
//!   ("r:id") is stored as well.
//!
//! `$SRC` has a fast path and a general reader that are tested to agree; only the general reader is ported.

use std::borrow::Cow;

use vd_contracts::EngineError;

use super::{corrupt, limit};
use crate::js;
use vd_doc_rules::find::is_js_space;

/// A child of an element.
#[derive(Clone, Debug, PartialEq)]
pub enum Child {
    Text(String),
    Element(XNode),
}

/// One element.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct XNode {
    pub name: String,
    /// In the order they were first stored.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Child>,
}

impl XNode {
    /// The attribute stored under `name`.
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&str> {
        // Elements have few attributes, so a walk beats a map
        self.attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }

    /// Child elements, all of them.
    pub fn elements(&self) -> impl Iterator<Item = &XNode> {
        // Text children are passed over
        self.children.iter().filter_map(|child| match child {
            Child::Element(node) => Some(node),
            Child::Text(_) => None,
        })
    }
}

/// Depth and node budgets.
#[derive(Clone, Copy, Debug)]
pub struct XmlLimits {
    pub max_depth: u32,
    pub max_nodes: u64,
}

impl Default for XmlLimits {
    fn default() -> Self {
        // The defaults of `$SRC`
        Self { max_depth: 256, max_nodes: 5_000_000 }
    }
}

/// Called for each element that has a parent, when it ends: `(node, ancestors, parent name)`. Returning `None` takes
/// the element over, so it is not added to its parent; returning it back keeps it. Counting, limits and errors do not
/// change. The parent is named, not passed: the hook never needs more.
pub type OnClose<'h> = dyn FnMut(XNode, usize, &str) -> Option<XNode> + 'h;

/// `&amp;` style names, `&#10;` and `&#xA;` references; anything else stays as written.
fn decode(text: &str) -> Cow<'_, str> {
    // Each "&" is tried once, left to right
    // Most text has no entities
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        match entity(after) {
            Some((replacement, used)) => {
                out.extend(replacement);
                rest = after.get(used..).unwrap_or("");
            }
            // Not a reference: the ampersand is ordinary text
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The entity at the start of `text` (after `&`): what it stands for and how many bytes it takes, `;` included.
/// `None` when it is not one; `Some((None, _))` when it is a number that names no character (it is dropped).
fn entity(text: &str) -> Option<(Option<char>, usize)> {
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))?;
    if !text.get(end..)?.starts_with(';') {
        return None;
    }
    let name = text.get(..end)?;
    let used = end.saturating_add(1);
    // Numeric references: the digits must all fit the base, or it is not a reference at all
    if let Some(number) = name.strip_prefix('#') {
        let (digits, radix) = number.strip_prefix('x').map_or((number, 10), |hex| (hex, 16));
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        // 0, surrogates and values past the last code point give nothing
        let code = u32::from_str_radix(digits, radix).ok().filter(|&code| code > 0);
        return Some((code.and_then(char::from_u32), used));
    }
    let named = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        // Unknown names are left untouched on purpose
        _ => return None,
    };
    Some((Some(named), used))
}

fn local(name: &str) -> &str {
    // The part after the first colon
    name.split_once(':').map_or(name, |(_, rest)| rest)
}

/// Names every JavaScript object already has: `$SRC` asks `name in attrs`, so it never stores these as a local name.
const INHERITED: [&str; 12] = [
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// Stores one attribute the way every reader expects it; namespace declarations are dropped.
fn add_attr(attrs: &mut Vec<(String, String)>, key: &str, value: &str) {
    if key == "xmlns" || key.starts_with("xmlns:") {
        return;
    }
    let short = local(key);
    // The first attribute with a local name wins
    if !INHERITED.contains(&short) && !attrs.iter().any(|(k, _)| k == short) {
        attrs.push((short.to_owned(), value.to_owned()));
    }
    // The qualified spelling stays addressable, and a later one of the same spelling replaces it
    if short != key {
        match attrs.iter_mut().find(|(k, _)| k == key) {
            Some((_, old)) => value.clone_into(old),
            None => attrs.push((key.to_owned(), value.to_owned())),
        }
    }
}

/// `name="value"` and `name='value'` pairs, as the `$SRC` expression `([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')` finds
/// them: text that is not a pair is stepped over.
fn read_attrs(body: &str, attrs: &mut Vec<(String, String)>) {
    // A stray "=" or white space never starts a name
    let mut rest = body;
    loop {
        rest = rest.trim_start_matches(|c: char| is_js_space(c) || c == '=');
        if rest.is_empty() {
            return;
        }
        // The name runs to white space or "="
        let name_end = rest.find(|c: char| is_js_space(c) || c == '=').unwrap_or(rest.len());
        let (name, after) = rest.split_at(name_end);
        match quoted_value(after) {
            Some((value, tail)) => {
                add_attr(attrs, name, &decode(value));
                rest = tail;
            }
            // No "=value" here: the next try starts after this name
            None => rest = after,
        }
    }
}

/// `\s*=\s*"value"` at the start of `text`: the value and what follows it.
fn quoted_value(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start_matches(is_js_space).strip_prefix('=')?.trim_start_matches(is_js_space);
    // Either quote, closed by the same one
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    text.get(1..)?.split_once(quote)
}

/// Where the tag that starts at the beginning of `text` ends: the first `>` outside quotes.
fn tag_end(text: &str) -> Option<usize> {
    // A ">" inside a quoted value does not end the tag
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match quote {
            // Inside quotes only the same quote matters
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None => {}
        }
    }
    None
}

/// The length of a DOCTYPE after `<!`, honouring one level of `[ … ]`.
fn doctype_end(text: &str) -> Option<usize> {
    // The internal subset has its own ">" characters
    // Its brackets are counted to step over them
    let mut depth = 0i64;
    for (i, c) in text.char_indices() {
        match c {
            '[' => depth = depth.saturating_add(1),
            ']' => depth = depth.saturating_sub(1),
            '>' if depth <= 0 => return Some(i),
            _ => {}
        }
    }
    None
}

/// The open elements and the root being built.
struct Tree<'h, 'f> {
    stack: Vec<XNode>,
    root: Option<XNode>,
    nodes: u64,
    on_close: Option<&'h mut OnClose<'f>>,
}

impl Tree<'_, '_> {
    /// An element has ended: the hook may take it, otherwise it joins its parent, or it is the root.
    fn close(&mut self, node: XNode) {
        // The stack no longer holds the element: its top is the parent
        // The stack length is the element depth
        let depth = self.stack.len();
        match self.stack.last_mut() {
            Some(parent) => {
                let kept = match self.on_close.as_mut() {
                    Some(hook) => hook(node, depth, &parent.name),
                    None => Some(node),
                };
                if let Some(node) = kept {
                    parent.children.push(Child::Element(node));
                }
            }
            None => self.root = Some(node),
        }
    }

    fn text(&mut self, text: &str) {
        // Text outside the root is ignored
        if let Some(parent) = self.stack.last_mut() {
            parent.children.push(Child::Text(text.to_owned()));
        }
    }
}

/// Parses an XML part into a tree.
///
/// # Errors
/// `CorruptDocument` for malformed markup; `Limit` past the depth or node budget.
pub fn parse_xml(source: &str, limits: XmlLimits) -> Result<XNode, EngineError> {
    parse_with(source, limits, None)
}

/// [`parse_xml`] with a hook that may take elements over, for parts too large to hold as a tree.
///
/// # Errors
/// As [`parse_xml`].
pub fn parse_xml_streamed(source: &str, limits: XmlLimits, on_close: &mut OnClose<'_>) -> Result<XNode, EngineError> {
    parse_with(source, limits, Some(on_close))
}

fn parse_with(source: &str, limits: XmlLimits, on_close: Option<&mut OnClose<'_>>) -> Result<XNode, EngineError> {
    let mut tree = Tree { stack: Vec::new(), root: None, nodes: 0, on_close };
    // Whether a root element has started: it reaches `tree.root` only when it ends
    let mut rooted = false;
    // Skip a byte-order mark
    let mut rest = source.strip_prefix('\u{feff}').unwrap_or(source);
    // Everything up to the next "<" is character data
    while let Some((before, markup)) = rest.split_once('<') {
        if !before.is_empty() {
            tree.text(&decode(before));
        }
        rest = if let Some(body) = markup.strip_prefix("!--") {
            // Comments are skipped entirely
            body.split_once("-->").ok_or_else(|| corrupt("unterminated XML comment"))?.1
        } else if let Some(body) = markup.strip_prefix("![CDATA[") {
            // CDATA is literal text: no entity decoding
            let (literal, tail) = body.split_once("]]>").ok_or_else(|| corrupt("unterminated CDATA"))?;
            tree.text(literal);
            tail
        } else if let Some(body) = markup.strip_prefix('?') {
            // The declaration and processing instructions carry nothing that is drawn
            body.split_once("?>").ok_or_else(|| corrupt("unterminated XML declaration"))?.1
        } else if let Some(body) = markup.strip_prefix('!') {
            // Entities declared here are never expanded, so there are no entity bombs
            let end = doctype_end(body).ok_or_else(|| corrupt("unterminated DOCTYPE"))?;
            body.get(end.saturating_add(1)..).unwrap_or("")
        } else if let Some(body) = markup.strip_prefix('/') {
            let (name, tail) = body.split_once('>').ok_or_else(|| corrupt("unterminated end tag"))?;
            let name = local(name.trim_matches(is_js_space));
            // Mismatched or extra end tags mean corrupt input: fail rather than guess
            let top = tree.stack.pop().filter(|top| top.name == name);
            tree.close(top.ok_or_else(|| corrupt("mismatched XML tags"))?);
            tail
        } else {
            let end = tag_end(markup).ok_or_else(|| corrupt("unterminated start tag"))?;
            let mut body = markup.get(..end).unwrap_or("");
            // "<a/>" has no children and is never pushed
            let self_close = body.ends_with('/');
            if self_close {
                body = body.strip_suffix('/').unwrap_or(body);
            }
            let split = body.find(is_js_space).unwrap_or(body.len());
            let (raw, attr_text) = body.split_at(split);
            if raw.is_empty() {
                return Err(corrupt("empty XML tag name"));
            }
            let mut node = XNode { name: local(raw).to_owned(), ..XNode::default() };
            read_attrs(attr_text, &mut node.attrs);
            // A file of millions of tiny elements cannot exhaust memory
            tree.nodes = tree.nodes.saturating_add(1);
            if tree.nodes > limits.max_nodes {
                return Err(limit("maxXmlNodes", None, None));
            }
            // A second top-level element is invalid
            if tree.stack.is_empty() {
                if rooted {
                    return Err(corrupt("multiple XML roots"));
                }
                rooted = true;
            }
            if self_close {
                tree.close(node);
            } else {
                // Deeply nested elements are refused, not crashed on
                if tree.stack.len() >= usize::try_from(limits.max_depth).unwrap_or(usize::MAX) {
                    return Err(limit("maxXmlDepth", None, None));
                }
                tree.stack.push(node);
            }
            markup.get(end.saturating_add(1)..).unwrap_or("")
        };
    }
    // Input ended while elements were still open
    if !tree.stack.is_empty() {
        return Err(corrupt("unclosed XML element"));
    }
    tree.root.ok_or_else(|| corrupt("empty XML document"))
}

// ---- query helpers; they accept `None` so callers can chain lookups ----

/// Child elements named `name`, or all of them.
#[must_use]
pub fn kids<'a>(node: Option<&'a XNode>, name: Option<&str>) -> Vec<&'a XNode> {
    // A missing node has no children
    node.map_or_else(Vec::new, |n| n.elements().filter(|c| name.is_none_or(|name| c.name == name)).collect())
}

/// The first child element named `name`.
#[must_use]
pub fn kid<'a>(node: Option<&'a XNode>, name: &str) -> Option<&'a XNode> {
    node?.elements().find(|c| c.name == name)
}

/// Follows a path of child names.
#[must_use]
pub fn path<'a>(node: Option<&'a XNode>, names: &[&str]) -> Option<&'a XNode> {
    // Stops at the first missing step
    names.iter().try_fold(node?, |current, name| kid(Some(current), name))
}

/// The attribute `name` of the node.
#[must_use]
pub fn attr<'a>(node: Option<&'a XNode>, name: &str) -> Option<&'a str> {
    node?.attr(name)
}

/// The attribute as a finite number; anything else is `None`, so callers use their defaults.
#[must_use]
pub fn num_attr(node: Option<&XNode>, name: &str) -> Option<f64> {
    // `Number("")` would be 0, which `$SRC` rules out first
    let value = attr(node, name).filter(|v| !v.is_empty())?;
    Some(js::to_number(value)).filter(|n| n.is_finite())
}

/// All descendant text, in document order.
#[must_use]
pub fn text_of(node: Option<&XNode>) -> String {
    // Depth costs no stack frames
    let mut out = String::new();
    // Iterative depth-first walk: the last pushed is read first
    let mut stack: Vec<&Child> = node.map_or_else(Vec::new, |n| n.children.iter().rev().collect());
    while let Some(child) = stack.pop() {
        match child {
            Child::Text(text) => out.push_str(text),
            Child::Element(element) => stack.extend(element.children.iter().rev()),
        }
    }
    out
}

/// OOXML toggles: `<w:b/>` with no `val` is on; 0, false, off and none are off.
#[must_use]
pub fn on_off(node: Option<&XNode>) -> Option<bool> {
    // No element: the property is not stated
    let value = node?.attr("val");
    Some(!matches!(value, Some("0" | "false" | "off" | "none")))
}
